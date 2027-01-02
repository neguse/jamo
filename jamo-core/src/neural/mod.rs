//! 候補を入力に取る小型変換モデルの 8 bit 推論
//!
//! 読み (と左文脈) を受け取り、変換結果を 1 文字ずつ書く decoder だけの transformer。
//! 読みの各文字には、その文字が属する文節の候補の文字を重ねて入力する。
//! モデルの作り方と測った結果は `doc/neural.md` にある。
//!
//! 重みは行ごとの倍率つきの 8 bit、行列に入れるベクトルもそのつど 8 bit にする。
//! 行列の積は整数の内積で、4 行ずつ 32 列ごとに交互に並べた重みを順に読む。
//! プロンプトは層ごとにまとめて通し、生成は 1 文字ずつ進める。

mod align;
mod build;
#[cfg(all(target_arch = "arm", feature = "neon"))]
mod kernel_arm;
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
mod kernel_plain;
// ファイルフォーマットの内部定数は C API のヘッダに出さない
/// cbindgen:ignore
mod format;
/// cbindgen:ignore
mod kernel;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::HashMap;
use std::io;
use std::path::Path;

pub use align::{Aligned, align};
pub use build::{BuildInput, build};
use format::{Layout, MARKS, Mat, SPECIALS, invalid, read_f32, read_u32};
pub use format::{Shape, VERSION};
use kernel::{
    Act, BLOCK, GeluTable, Packed, add_scaled, argmax, dot_f, dot_plain, exp_shifted, gelu,
    gelu_table, layernorm, mul_packed, quantize,
};

use crate::dict::Dictionary;
use crate::kana;
use crate::storage::Storage;
use crate::viterbi::ConnectionCost;

/// 生成の終わりを表すトークン
const EOS: u16 = 1;
/// 左文脈の始まり
const CTX: u16 = 2;
/// 読みの始まり
const IN: u16 = 3;
/// 変換結果の始まり
const OUT: u16 = 4;
/// 文字表に無い文字
const UNK: u16 = 5;

/// 行列に入れる前の位置を、1 度にいくつ通すか。入力と 4 行ぶんの重みが 32 KiB のキャッシュに一緒に載る数
const CACHE_BYTES: usize = 12288;

/// モデルへの入力。`<ctx> 左文脈 <in> 読み <out>` と、各位置に重ねる候補
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Prompt {
    /// 各位置のトークン
    pub ids: Vec<u16>,
    /// 各位置の候補の文字 (位置ごとに候補の順位の数だけ並ぶ。0 は無し)
    pub cand: Vec<u16>,
    /// 各位置の文節の印 (0: 無し、1: 文節の先頭、2: 文節の内側)
    pub mark: Vec<u16>,
}

/// 1 層ぶんの f32 配列
struct LayerFloats {
    n1w: Vec<f32>,
    n1b: Vec<f32>,
    n2w: Vec<f32>,
    n2b: Vec<f32>,
    f1b: Vec<f32>,
    f2b: Vec<f32>,
}

/// 変換モデル
pub struct Model {
    data: Storage,
    shape: Shape,
    layout: Layout,
    /// トークン → 文字 (特殊トークンは '\0')
    chars: Vec<char>,
    index: HashMap<char, u16>,
    pos: Vec<f32>,
    seg: Vec<f32>,
    layers: Vec<LayerFloats>,
    normw: Vec<f32>,
    normb: Vec<f32>,
    gelu: Box<GeluTable>,
}

/// 推論の作業領域。モデルごとに 1 つ作って使い回す
pub struct Work {
    /// 層ごとの key と value (位置 × d)
    kc: Vec<Vec<f32>>,
    vc: Vec<Vec<f32>>,
    /// まとめて通す位置ごとの状態、qkv、行列の出力、中間層
    hs: Vec<f32>,
    qkv: Vec<f32>,
    ys: Vec<f32>,
    us: Vec<f32>,
    /// 行列に入れる 8 bit のベクトルと、その倍率
    xq: Vec<Act>,
    xs: Vec<f32>,
    xq1: Vec<Act>,
    row: Vec<u8>,
    tv: Vec<f32>,
    tmp: Vec<f32>,
    h: Vec<f32>,
    att: Vec<f32>,
    sc: Vec<f32>,
    logits: Vec<f32>,
    ngsum: Vec<f32>,
    /// プロンプトと、生成したトークン
    seq: Vec<u16>,
}

impl Work {
    pub fn new(model: &Model) -> Self {
        let s = &model.shape;
        let (d, wide, n) = (s.d, s.ratio * s.d, s.max_len);
        Work {
            kc: vec![vec![0.0; n * d]; s.layers],
            vc: vec![vec![0.0; n * d]; s.layers],
            hs: vec![0.0; n * d],
            qkv: vec![0.0; n * 3 * d],
            ys: vec![0.0; n * d],
            us: vec![0.0; n * wide],
            xq: vec![0; n * wide],
            xs: vec![0.0; n],
            xq1: vec![0; wide.max(s.ng_dim)],
            row: vec![0; d],
            tv: vec![0.0; d],
            tmp: vec![0.0; wide.max(s.ng_dim)],
            h: vec![0.0; d],
            att: vec![0.0; d],
            sc: vec![0.0; n],
            logits: vec![0.0; s.vocab],
            ngsum: vec![0.0; s.ng_dim],
            seq: Vec::with_capacity(n),
        }
    }
}

fn floats(data: &[u8], at: usize, n: usize) -> Vec<f32> {
    (0..n).map(|i| read_f32(data, at + 4 * i)).collect()
}

impl Model {
    /// バイト列から開く
    pub fn from_vec(data: Vec<u8>) -> io::Result<Self> {
        Self::new(Storage::Owned(data))
    }

    /// ファイルを mmap して開く。n-gram 表は引いた行のページだけが物理メモリに載る
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::new(Storage::map(path)?)
    }

    fn new(data: Storage) -> io::Result<Self> {
        let bytes = data.bytes();
        let shape = Shape::read_header(bytes)?;
        let layout = Layout::of(&shape);
        if bytes.len() != layout.len {
            return Err(invalid("model file size does not match its header"));
        }
        let mut chars = Vec::with_capacity(shape.vocab);
        let mut index = HashMap::with_capacity(shape.vocab);
        for i in 0..shape.vocab {
            let code = read_u32(bytes, layout.vocab + 4 * i);
            let c = match char::from_u32(code) {
                Some(c) if (i < SPECIALS) == (c == '\0') => c,
                _ => {
                    return Err(invalid(format!(
                        "bad character {code:#x} at vocabulary entry {i}"
                    )));
                }
            };
            if i >= SPECIALS && index.insert(c, i as u16).is_some() {
                return Err(invalid(format!(
                    "character {c:?} appears twice in the vocabulary"
                )));
            }
            chars.push(c);
        }
        let (d, wide) = (shape.d, shape.ratio * shape.d);
        let layers = layout
            .layer_floats
            .iter()
            .map(|l| LayerFloats {
                n1w: floats(bytes, l.n1w, d),
                n1b: floats(bytes, l.n1b, d),
                n2w: floats(bytes, l.n2w, d),
                n2b: floats(bytes, l.n2b, d),
                f1b: floats(bytes, l.f1b, wide),
                f2b: floats(bytes, l.f2b, d),
            })
            .collect();
        Ok(Model {
            pos: floats(bytes, layout.pos, shape.max_len * d),
            seg: floats(bytes, layout.seg, MARKS * d),
            normw: floats(bytes, layout.normw, d),
            normb: floats(bytes, layout.normb, d),
            layers,
            gelu: gelu_table(),
            chars,
            index,
            shape,
            layout,
            data,
        })
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// ファイルの大きさ (バイト)
    pub fn file_len(&self) -> usize {
        self.layout.len
    }

    /// トークン列を文字列にする (特殊トークンは飛ばす)
    pub fn text(&self, ids: &[u16]) -> String {
        ids.iter()
            .filter_map(|&t| self.chars.get(t as usize).copied())
            .filter(|&c| c != '\0')
            .collect()
    }

    fn id(&self, c: char) -> u16 {
        self.index.get(&c).copied().unwrap_or(UNK)
    }

    /// 左文脈と読みと文節の候補からプロンプトを作る。
    ///
    /// `clauses` は文節ごとの (読みの文字数、候補。先頭が第 1 候補)。
    /// 読みの各文字に、その文字の文節の各候補から、文節の中の位置に比例した位置の 1 文字を重ねる。
    /// 文節の読みの文字数の合計が読みと合わないときは、候補なしのプロンプトにする。
    pub fn prompt<S: AsRef<str>>(
        &self,
        ctx: &str,
        reading: &str,
        clauses: &[(usize, &[S])],
    ) -> Prompt {
        let ranks = self.shape.ranks;
        let ctx: Vec<char> = ctx.chars().collect();
        let ctx = &ctx[ctx.len().saturating_sub(self.shape.ctx_chars)..];
        let reading: Vec<char> = reading.chars().collect();
        let mut ids = Vec::with_capacity(ctx.len() + reading.len() + 3);
        ids.push(CTX);
        ids.extend(ctx.iter().map(|&c| self.id(c)));
        ids.push(IN);
        let before = ids.len();
        ids.extend(reading.iter().map(|&c| self.id(c)));
        ids.push(OUT);
        let mut cand = vec![0u16; ids.len() * ranks];
        let mut mark = vec![0u16; ids.len()];
        if clauses.iter().map(|(m, _)| m).sum::<usize>() == reading.len() {
            let mut at = before;
            for &(m, candidates) in clauses {
                for k in 0..m {
                    mark[at + k] = if k == 0 { 1 } else { 2 };
                }
                for (r, c) in candidates.iter().take(ranks).enumerate() {
                    let c: Vec<char> = c.as_ref().chars().collect();
                    if c.is_empty() {
                        continue;
                    }
                    for k in 0..m {
                        cand[(at + k) * ranks + r] = self.id(c[k * c.len() / m]);
                    }
                }
                at += m;
            }
        }
        Prompt { ids, cand, mark }
    }

    fn q(&self, m: &Mat) -> &[u8] {
        &self.data.bytes()[m.q..m.q + m.len()]
    }

    fn scale(&self, m: &Mat, r: usize) -> f32 {
        read_f32(self.data.bytes(), m.scale + 4 * r)
    }

    /// 4 行ずつ詰めた行列の行 `r` を `dst` に取り出す
    fn packed_row(&self, m: &Mat, r: usize, dst: &mut [u8]) {
        let q = self.q(m);
        if r >= m.rows & !3 {
            dst.copy_from_slice(&q[r * m.cols..(r + 1) * m.cols]);
            return;
        }
        let group = &q[(r & !3) * m.cols..];
        let k = r & 3;
        for b in (0..m.cols).step_by(BLOCK) {
            dst[b..b + BLOCK].copy_from_slice(&group[4 * b + BLOCK * k..4 * b + BLOCK * (k + 1)]);
        }
    }

    /// 行ごとの倍率 (f32 のバイト列)
    fn scales(&self, m: &Mat) -> &[[u8; 4]] {
        self.data.bytes()[m.scale..m.scale + 4 * m.rows]
            .as_chunks()
            .0
    }

    /// `y[t * stride + r] = (行 r) · (入力 t) (+ bias[r])`。
    /// 入力 t は 8 bit のベクトル `xq[t * cols..]` と倍率 `xs[t]`。
    /// 位置は、その入力と 4 行ぶんの重みがキャッシュに一緒に載る数ずつ進める。
    fn matmul(
        &self,
        m: &Mat,
        xq: &[Act],
        xs: &[f32],
        bias: Option<&[f32]>,
        y: &mut [f32],
        stride: usize,
    ) {
        let cols = m.cols;
        let full = m.rows & !3;
        let (packed, plain) = self.q(m).split_at(full * cols);
        let (scales, plain_scales) = self.scales(m).split_at(full);
        let packed = Packed {
            q: packed.as_chunks().0,
            blocks: cols / BLOCK,
            scales,
            bias,
        };
        let chunk = (CACHE_BYTES / cols).max(1);
        for t0 in (0..xs.len()).step_by(chunk) {
            let t1 = (t0 + chunk).min(xs.len());
            let inputs = &xq[t0 * cols..t1 * cols];
            let out = &mut y[t0 * stride..];
            mul_packed(&packed, inputs.as_chunks().0, &xs[t0..t1], out, stride);
            for (i, (row, scale)) in plain.chunks_exact(cols).zip(plain_scales).enumerate() {
                let r = full + i;
                let (scale, b) = (f32::from_le_bytes(*scale), bias.map_or(0.0, |b| b[r]));
                for (x, t) in inputs.chunks_exact(cols).zip(t0..) {
                    y[t * stride + r] = dot_plain(row, x) as f32 * (scale * xs[t]) + b;
                }
            }
        }
    }

    /// `y = m x`
    fn matvec(&self, m: &Mat, x: &[f32], xq: &mut [Act], y: &mut [f32]) {
        let xs = quantize(&x[..m.cols], &mut xq[..m.cols]);
        self.matmul(m, &xq[..m.cols], &[xs], None, y, 0);
    }

    /// トークンのベクトル (8 bit の行 × 倍率)
    fn token_vector(&self, id: u16, row: &mut [u8], tv: &mut [f32]) {
        let m = &self.layout.tok;
        self.packed_row(m, id as usize, row);
        let s = self.scale(m, id as usize);
        for (o, &q) in tv.iter_mut().zip(row.iter()) {
            *o = s * (q as i8) as f32;
        }
    }

    /// n-gram 表の行。`ids` をつなげたもののハッシュ (0 行目は「無し」なので使わない)
    fn ngram_row(&self, salt: u64, ids: &[u16]) -> usize {
        let mut v = salt;
        for &x in ids {
            v = (v * 1_000_003 + x as u64) % 2_147_483_647;
        }
        (v % (self.shape.ng_rows as u64 - 1)) as usize + 1
    }

    /// 位置 `t` の入力ベクトルを `w.hs` の `slot` 番目に書く。
    /// `overlay` はプロンプトの中での (候補、文節の印)。
    /// `op` は `<out>` の位置
    fn embed(
        &self,
        w: &mut Work,
        slot: usize,
        t: usize,
        overlay: Option<(&[u16], u16)>,
        op: usize,
    ) {
        let d = self.shape.d;
        let e = &mut w.hs[slot * d..(slot + 1) * d];
        self.token_vector(w.seq[t], &mut w.row, &mut w.tv);
        for i in 0..d {
            e[i] = w.tv[i] + self.pos[t * d + i];
        }
        if let Some((cand, mark)) = overlay {
            for (r, &c) in cand.iter().enumerate() {
                if c == 0 {
                    continue;
                }
                self.token_vector(c, &mut w.row, &mut w.tv);
                self.matvec(&self.layout.cand[r], &w.tv, &mut w.xq1, &mut w.tmp);
                for i in 0..d {
                    e[i] += w.tmp[i];
                }
            }
            if mark != 0 {
                let seg = &self.seg[mark as usize * d..];
                for i in 0..d {
                    e[i] += seg[i];
                }
            }
        }
        let Some((table, proj)) = &self.layout.ngram else {
            return;
        };
        // この位置で終わる 2 文字組と 3 文字組、プロンプトの中ではこの位置から始まる 2 文字組と 3 文字組
        let seq = &w.seq;
        let rows = [
            (t >= 1).then(|| self.ngram_row(1, &seq[t - 1..=t])),
            (t >= 2).then(|| self.ngram_row(2, &seq[t - 2..=t])),
            (t + 1 < op).then(|| self.ngram_row(3, &seq[t..t + 2])),
            (t + 2 < op).then(|| self.ngram_row(4, &seq[t..t + 3])),
        ];
        w.ngsum.fill(0.0);
        let q = self.q(table);
        for row in rows.into_iter().flatten() {
            let s = self.scale(table, row);
            for (o, &v) in w.ngsum.iter_mut().zip(&q[row * table.cols..]) {
                *o += s * (v as i8) as f32;
            }
        }
        self.matvec(proj, &w.ngsum, &mut w.xq1, &mut w.tmp);
        for i in 0..d {
            e[i] += w.tmp[i];
        }
    }

    /// `w.hs` の先頭 `n` 個の入力ベクトル (位置 `t0` から) を層に通す。
    /// key と value をキャッシュに足し、`w.hs` の最後の位置 (`n - 1` 番目) に、最後の正規化の前の出力を残す。
    ///
    /// 最後の層の出力を使うのは最後の位置だけなので、ほかの位置は最後の層で key と value だけ計算する (後の位置の注意が読む)。
    fn forward(&self, w: &mut Work, n: usize, t0: usize) {
        let s = &self.shape;
        let (d, wide, dh) = (s.d, s.ratio * s.d, s.d / s.heads);
        let inv = 1.0 / (dh as f32).sqrt();
        for (l, (f, m)) in self.layers.iter().zip(&self.layout.layer_mats).enumerate() {
            // この層で出力まで計算する最初の位置
            let first = if l + 1 == s.layers { n - 1 } else { 0 };
            for t in 0..n {
                layernorm(&w.hs[t * d..(t + 1) * d], &f.n1w, &f.n1b, &mut w.tmp[..d]);
                w.xs[t] = quantize(&w.tmp[..d], &mut w.xq[t * d..(t + 1) * d]);
            }
            // 行列の行は query、key、value の順
            let (query, key_value) = (m.qkv.rows(0..d), m.qkv.rows(d..3 * d));
            self.matmul(&key_value, &w.xq, &w.xs[..n], None, &mut w.qkv[d..], 3 * d);
            self.matmul(
                &query,
                &w.xq[first * d..],
                &w.xs[first..n],
                None,
                &mut w.qkv[first * 3 * d..],
                3 * d,
            );
            let (kc, vc) = (&mut w.kc[l], &mut w.vc[l]);
            for t in 0..n {
                let (p, row) = (t0 + t, &w.qkv[t * 3 * d..(t + 1) * 3 * d]);
                kc[p * d..(p + 1) * d].copy_from_slice(&row[d..2 * d]);
                vc[p * d..(p + 1) * d].copy_from_slice(&row[2 * d..]);
            }
            for t in first..n {
                let p = t0 + t;
                for k in 0..s.heads {
                    let query = &w.qkv[t * 3 * d + k * dh..t * 3 * d + (k + 1) * dh];
                    let sc = &mut w.sc[..=p];
                    let mut mx = -1e30f32;
                    for (j, o) in sc.iter_mut().enumerate() {
                        *o = dot_f(query, &kc[j * d + k * dh..j * d + (k + 1) * dh]) * inv;
                        if *o > mx {
                            mx = *o;
                        }
                    }
                    let sum = exp_shifted(sc, mx);
                    let out = &mut w.att[k * dh..(k + 1) * dh];
                    out.fill(0.0);
                    for (j, &e) in sc.iter().enumerate() {
                        let weight = e / sum;
                        add_scaled(out, &vc[j * d + k * dh..j * d + (k + 1) * dh], weight);
                    }
                }
                w.xs[t] = quantize(&w.att, &mut w.xq[t * d..(t + 1) * d]);
            }
            let (xq, xs) = (&w.xq[first * d..], &w.xs[first..n]);
            self.matmul(&m.o, xq, xs, None, &mut w.ys[first * d..], d);
            add_scaled(&mut w.hs[first * d..n * d], &w.ys[first * d..n * d], 1.0);
            for t in first..n {
                layernorm(&w.hs[t * d..(t + 1) * d], &f.n2w, &f.n2b, &mut w.tmp[..d]);
                w.xs[t] = quantize(&w.tmp[..d], &mut w.xq[t * d..(t + 1) * d]);
            }
            let (xq, xs) = (&w.xq[first * d..], &w.xs[first..n]);
            self.matmul(&m.f1, xq, xs, Some(&f.f1b), &mut w.us[first * wide..], wide);
            for t in first..n {
                let u = &mut w.us[t * wide..(t + 1) * wide];
                gelu(u, &self.gelu);
                w.xs[t] = quantize(u, &mut w.xq[t * wide..(t + 1) * wide]);
            }
            let (xq, xs) = (&w.xq[first * wide..], &w.xs[first..n]);
            self.matmul(&m.f2, xq, xs, Some(&f.f2b), &mut w.ys[first * d..], d);
            add_scaled(&mut w.hs[first * d..n * d], &w.ys[first * d..n * d], 1.0);
        }
    }

    /// `w.hs` の `slot` 番目の位置の次に来る、最も確からしいトークン
    fn next_token(&self, w: &mut Work, slot: usize) -> u16 {
        let d = self.shape.d;
        layernorm(
            &w.hs[slot * d..(slot + 1) * d],
            &self.normw,
            &self.normb,
            &mut w.h,
        );
        self.matvec(&self.layout.tok, &w.h, &mut w.xq1, &mut w.logits);
        argmax(&w.logits) as u16
    }

    /// プロンプトをモデルに通し、生成を始める。返す値は生成するトークンを 1 つずつ出す。
    ///
    /// 生成は `<eos>` が出るか、`max_new` 個出すか、位置が尽きるまで続く。
    /// プロンプトが長すぎるときは、先頭を落とす。
    pub fn begin<'a>(
        &'a self,
        work: &'a mut Work,
        prompt: &Prompt,
        max_new: usize,
    ) -> io::Result<Generation<'a>> {
        let s = &self.shape;
        let n = prompt.ids.len();
        let vocab = s.vocab as u16;
        if n == 0
            || prompt.cand.len() != n * s.ranks
            || prompt.mark.len() != n
            || prompt.ids.iter().chain(&prompt.cand).any(|&t| t >= vocab)
            || prompt.mark.iter().any(|&m| m as usize >= MARKS)
        {
            return Err(invalid("prompt does not fit the model"));
        }
        if work.logits.len() != s.vocab
            || work.hs.len() != s.max_len * s.d
            || work.kc.len() != s.layers
        {
            return Err(invalid("work space belongs to another model"));
        }
        let max_new = max_new.min(s.max_len - 2);
        let skip = n.saturating_sub(s.max_len - 1 - max_new);
        let (n, op) = (n - skip, n - skip - 1);
        work.seq.clear();
        work.seq.extend_from_slice(&prompt.ids[skip..]);
        for t in 0..n {
            let at = skip + t;
            let overlay = (
                &prompt.cand[at * s.ranks..(at + 1) * s.ranks],
                prompt.mark[at],
            );
            self.embed(work, t, t, Some(overlay), op);
        }
        self.forward(work, n, 0);
        let next = self.next_token(work, n - 1);
        Ok(Generation {
            model: self,
            work,
            op,
            next,
            left: max_new,
        })
    }

    /// プロンプトから変換結果を最後まで生成する
    pub fn generate(
        &self,
        work: &mut Work,
        prompt: &Prompt,
        max_new: usize,
    ) -> io::Result<Vec<u16>> {
        Ok(self.begin(work, prompt, max_new)?.collect())
    }
}

/// 変換結果が読みより何文字まで長くなりうるとみるか (生成を止める位置)
const MARGIN: usize = 8;

/// モデルと作業領域。かなを受け取り、モデルの出力を読みに位置合わせして返す
pub struct Converter {
    model: Model,
    work: Work,
}

impl Converter {
    pub fn new(model: Model) -> Self {
        let work = Work::new(&model);
        Converter { model, work }
    }

    /// モデルファイルを開く
    pub fn open(path: &Path) -> io::Result<Self> {
        Model::open(path).map(Self::new)
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// かな `kana` を左文脈 `left` の続きとして変換し、読みに位置合わせして返す。
    ///
    /// モデルを使わないときは None。
    /// 左文脈が無く文節が 1 つだけの読み (手がかりの無い 1 語は、辞書の順のほうが当たる。モデルは文で学習している) と、モデルの出力を使えないとき (読みが長くて位置に収まらない、出力が終わらない、文字表に無い文字を書いた、読みの一部を書き落とした)。
    pub fn convert(
        &mut self,
        left: &str,
        kana: &str,
        dict: &dyn Dictionary,
        conn: &dyn ConnectionCost,
    ) -> Option<Aligned> {
        let (prompt, max_new) = self.prompt(left, kana, dict, conn)?;
        let mut generation = self.model.begin(&mut self.work, &prompt, max_new).ok()?;
        let ids: Vec<u16> = generation.by_ref().collect();
        if !generation.finished() || ids.iter().any(|&t| (t as usize) < SPECIALS) {
            return None;
        }
        align(kana, &self.model.text(&ids), dict, conn)
    }

    /// モデルに渡すプロンプトと、出力の個数の上限。モデルを使わない読みには None。
    ///
    /// プロンプトは学習のときと同じ形にする (読みはカタカナ、候補は変換の文節ごとの上位を重複なしで)
    fn prompt(
        &self,
        left: &str,
        kana: &str,
        dict: &dyn Dictionary,
        conn: &dyn ConnectionCost,
    ) -> Option<(Prompt, usize)> {
        let s = self.model.shape();
        let reading = kana::to_katakana(kana);
        let m = reading.chars().count();
        let max_new = m + MARGIN;
        // `<ctx> 左文脈 <in> 読み <out>` と出力が位置に収まるだけの左文脈を渡す
        let room = s.max_len.checked_sub(m + max_new + 4)?.min(s.ctx_chars);
        let skip = left.chars().count().saturating_sub(room);
        let left = left
            .char_indices()
            .nth(skip)
            .map_or("", |(at, _)| &left[at..]);

        let base = crate::convert_nbest(kana, dict, conn, s.ranks);
        if left.is_empty() && base.clauses.len() < 2 {
            return None;
        }
        let candidates: Vec<Vec<&str>> = base
            .clauses
            .iter()
            .map(|c| {
                let mut top: Vec<&str> = Vec::with_capacity(s.ranks);
                for candidate in &c.candidates {
                    if top.len() < s.ranks && !top.contains(&candidate.as_str()) {
                        top.push(candidate);
                    }
                }
                top
            })
            .collect();
        let clauses: Vec<(usize, &[&str])> = base
            .clauses
            .iter()
            .zip(&candidates)
            .map(|(c, top)| (c.yomi.chars().count(), top.as_slice()))
            .collect();
        Some((self.model.prompt(left, &reading, &clauses), max_new))
    }
}

/// 進行中の生成。トークンを 1 つずつ出す
pub struct Generation<'a> {
    model: &'a Model,
    work: &'a mut Work,
    /// `<out>` の位置
    op: usize,
    /// 次に出すトークン
    next: u16,
    /// あと何個まで出すか
    left: usize,
}

impl Generation<'_> {
    /// `<eos>` まで出し終えたか (個数や位置の上限で止まったときは false)
    pub fn finished(&self) -> bool {
        self.next == EOS
    }
}

impl Iterator for Generation<'_> {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        let t = self.work.seq.len();
        if self.left == 0 || self.next == EOS || t >= self.model.shape.max_len - 1 {
            return None;
        }
        let token = self.next;
        self.left -= 1;
        self.work.seq.push(token);
        if self.left > 0 {
            self.model.embed(self.work, 0, t, None, self.op);
            self.model.forward(self.work, 1, t);
            self.next = self.model.next_token(self.work, 0);
        }
        Some(token)
    }
}
