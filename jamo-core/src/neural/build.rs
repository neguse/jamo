//! 学習スクリプトが書き出した f32 の重みから、モデルファイルを作る

use std::io;

use super::format::{Layout, Mat, SPECIALS, Shape, invalid, read_f32, read_u32};
use super::kernel::{BLOCK, round_i8};

/// `scripts/neural/export.py` が書く重みファイルの印
const WEIGHTS_MAGIC: u32 = 0x4B4B_4333;
const WEIGHTS_HEADER: usize = 40;

/// モデルファイルの材料
pub struct BuildInput<'a> {
    /// `export.py` の `model.bin` の中身: i32 × 10 のヘッダ (印、文字表の大きさ、d、層数、head 数、
    /// 中間層の倍率、位置の数、候補の順位数、n-gram 表の行数と幅) と、f32 のテンソル
    pub weights: &'a [u8],
    /// 文字表。先頭 6 つは特殊トークンの名前、あとは 1 文字ずつ
    pub vocab: &'a [String],
    /// プロンプトに入れる左文脈の文字数
    pub ctx_chars: usize,
}

/// f32 の行列 (行優先) を、行ごとに最大の絶対値が 127 になる 8 bit にして書く
fn write_matrix(out: &mut Vec<u8>, w: &[u8], m: &Mat, packed: bool) {
    let mut q = vec![0u8; m.len()];
    for r in 0..m.rows {
        let row = |c: usize| read_f32(w, 4 * (r * m.cols + c));
        let mut mx = 1e-12f32;
        for c in 0..m.cols {
            if row(c).abs() > mx {
                mx = row(c).abs();
            }
        }
        let scale = mx / 127.0;
        out.extend_from_slice(&scale.to_le_bytes());
        for c in 0..m.cols {
            q[r * m.cols + c] = round_i8(row(c) / scale) as u8;
        }
    }
    if packed {
        let plain = q.clone();
        for r in (0..m.rows & !3).step_by(4) {
            let group = &mut q[r * m.cols..(r + 4) * m.cols];
            for b in (0..m.cols).step_by(BLOCK) {
                for k in 0..4 {
                    let from = (r + k) * m.cols + b;
                    group[4 * b + BLOCK * k..4 * b + BLOCK * (k + 1)]
                        .copy_from_slice(&plain[from..from + BLOCK]);
                }
            }
        }
    }
    out.extend_from_slice(&q);
}

/// 重みファイルが持つ f32 の数
fn weight_floats(s: &Shape) -> u64 {
    let [v, d, l, r, t, k, n, w] = [
        s.vocab, s.d, s.layers, s.ratio, s.max_len, s.ranks, s.ng_rows, s.ng_dim,
    ]
    .map(|x| x as u64);
    let ngram = if n > 0 { n * w + d * w } else { 0 };
    let layer = 5 * d + r * d + 4 * d * d + 2 * r * d * d;
    v * d + t * d + k * d * d + 3 * d + ngram + l * layer + 2 * d
}

/// モデルファイルを作る
pub fn build(input: BuildInput) -> io::Result<Vec<u8>> {
    let w = input.weights;
    if w.len() < WEIGHTS_HEADER || read_u32(w, 0) != WEIGHTS_MAGIC {
        return Err(invalid("not a weights file written by export.py"));
    }
    let field = |i: usize| read_u32(w, 4 * i) as usize;
    let shape = Shape {
        vocab: field(1),
        d: field(2),
        layers: field(3),
        heads: field(4),
        ratio: field(5),
        max_len: field(6),
        ranks: field(7),
        ng_rows: field(8),
        ng_dim: field(9),
        ctx_chars: input.ctx_chars,
    };
    shape.validate()?;
    let layout = Layout::of(&shape);
    if w.len() as u64 != WEIGHTS_HEADER as u64 + 4 * weight_floats(&shape) {
        return Err(invalid("weights file size does not match its header"));
    }
    if input.vocab.len() != shape.vocab {
        return Err(invalid(format!(
            "vocabulary has {} entries, the weights expect {}",
            input.vocab.len(),
            shape.vocab
        )));
    }

    let mut out = Vec::with_capacity(layout.len);
    shape.write_header(&mut out);
    let mut seen = std::collections::HashSet::new();
    for (i, entry) in input.vocab.iter().enumerate() {
        let mut chars = entry.chars();
        let code = match (i < SPECIALS, chars.next(), chars.next()) {
            (true, _, _) => 0,
            (false, Some(c), None) if c != '\0' && seen.insert(c) => c as u32,
            _ => {
                return Err(invalid(format!(
                    "vocabulary entry {i} ({entry:?}) is not one new character"
                )));
            }
        };
        out.extend_from_slice(&code.to_le_bytes());
    }

    // 重みファイルのテンソルの順に読み進める
    let mut at = WEIGHTS_HEADER;
    let mut take = |floats: usize| {
        let bytes = &w[at..at + 4 * floats];
        at += 4 * floats;
        bytes
    };
    let (d, wide) = (shape.d, shape.ratio * shape.d);
    let tok = take(shape.vocab * d);
    let pos = take(shape.max_len * d);
    let cand: Vec<&[u8]> = (0..shape.ranks).map(|_| take(d * d)).collect();
    let seg = take(3 * d);
    let ngram =
        (shape.ng_rows > 0).then(|| (take(shape.ng_rows * shape.ng_dim), take(d * shape.ng_dim)));
    struct LayerIn<'a> {
        floats: [&'a [u8]; 6],
        mats: [&'a [u8]; 4],
    }
    let layers: Vec<LayerIn> = (0..shape.layers)
        .map(|_| {
            let (n1w, n1b) = (take(d), take(d));
            let (qkv, o) = (take(3 * d * d), take(d * d));
            let (n2w, n2b) = (take(d), take(d));
            let (f1, f1b) = (take(wide * d), take(wide));
            let (f2, f2b) = (take(d * wide), take(d));
            LayerIn {
                floats: [n1w, n1b, n2w, n2b, f1b, f2b],
                mats: [qkv, o, f1, f2],
            }
        })
        .collect();
    let (normw, normb) = (take(d), take(d));

    out.extend_from_slice(pos);
    out.extend_from_slice(seg);
    for l in &layers {
        for f in l.floats {
            out.extend_from_slice(f);
        }
    }
    out.extend_from_slice(normw);
    out.extend_from_slice(normb);
    write_matrix(&mut out, tok, &layout.tok, true);
    for (w, m) in cand.iter().zip(&layout.cand) {
        write_matrix(&mut out, w, m, true);
    }
    if let (Some((table, proj)), Some((mt, mp))) = (ngram, layout.ngram) {
        write_matrix(&mut out, table, &mt, false);
        write_matrix(&mut out, proj, &mp, true);
    }
    for (l, m) in layers.iter().zip(&layout.layer_mats) {
        for (w, m) in l.mats.iter().zip([m.qkv, m.o, m.f1, m.f2]) {
            write_matrix(&mut out, w, &m, true);
        }
    }
    debug_assert_eq!(out.len(), layout.len);
    Ok(out)
}
