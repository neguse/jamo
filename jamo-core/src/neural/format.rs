//! モデルファイルの配置
//!
//! 全て little-endian。
//! ヘッダ (u32 × 12) のあと、節が決まった順に並ぶ。
//! 節の大きさはヘッダの値だけで決まる。
//!
//! 1. 文字表: 文字ごとの Unicode スカラー値 (u32 × vocab)。先頭 6 つ (特殊トークン) は 0
//! 2. f32 の配列: 位置、文節の印 (3 行)、層ごとの n1.w n1.b n2.w n2.b f1.b f2.b、norm.w norm.b
//! 3. 行列: 文字表、候補の順位ごと、(n-gram 表、その射影、) 層ごとの qkv o f1 f2
//!
//! 行列は行ごとの倍率 (f32 × rows) と 8 bit の重み (i8 × rows × cols) の組。
//! n-gram 表だけは行をそのまま並べる。
//! ほかは 4 行ずつ、32 列ごとに (行 0 の 32 列、行 1、行 2、行 3) と交互に並べ、4 行に満たない残りの行はそのまま後ろに続ける。

use std::io;
use std::ops::Range;

pub(crate) const MAGIC: &[u8; 4] = b"JAMN";
pub const VERSION: u32 = 1;
pub(crate) const HEADER_LEN: usize = 48;
/// 特殊トークン (`<pad> <eos> <ctx> <in> <out> <unk>`) の数
pub(crate) const SPECIALS: usize = 6;
/// 文節の印の種類 (なし、文節の先頭、文節の内側)
pub(crate) const MARKS: usize = 3;

pub(crate) fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

pub(crate) fn read_u32(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

pub(crate) fn read_f32(data: &[u8], off: usize) -> f32 {
    f32::from_bits(read_u32(data, off))
}

/// モデルの形
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// 文字表の大きさ
    pub vocab: usize,
    /// 状態の次元
    pub d: usize,
    pub layers: usize,
    pub heads: usize,
    /// 中間層の幅 (d の何倍か)
    pub ratio: usize,
    /// 扱える位置の数
    pub max_len: usize,
    /// 文節ごとに見る候補の数
    pub ranks: usize,
    /// n-gram 表の行数 (0 なら表なし)
    pub ng_rows: usize,
    /// n-gram 表の 1 行の幅
    pub ng_dim: usize,
    /// プロンプトに入れる左文脈の文字数
    pub ctx_chars: usize,
}

impl Shape {
    /// 計算が破綻しない形かを確かめる
    pub(crate) fn validate(&self) -> io::Result<()> {
        let s = self;
        let ok = (super::kernel::BLOCK..=1024).contains(&s.d)
            && s.d.is_multiple_of(super::kernel::BLOCK)
            && (SPECIALS..=65535).contains(&s.vocab)
            && (1..=64).contains(&s.layers)
            && s.heads >= 1
            && s.d.is_multiple_of(s.heads)
            && (1..=8).contains(&s.ratio)
            && (2..=4096).contains(&s.max_len)
            && (1..=8).contains(&s.ranks)
            && s.ctx_chars <= 4096
            && if s.ng_rows == 0 {
                s.ng_dim == 0
            } else {
                (2..=1 << 26).contains(&s.ng_rows)
                    && (super::kernel::BLOCK..=1024).contains(&s.ng_dim)
                    && s.ng_dim.is_multiple_of(super::kernel::BLOCK)
            }
            && usize::try_from(s.file_len()).is_ok();
        if ok {
            Ok(())
        } else {
            Err(invalid(format!("unsupported model shape: {s:?}")))
        }
    }

    /// ファイル全体の長さ。形を確かめる前でも溢れないよう u64 で数える
    pub(crate) fn file_len(&self) -> u64 {
        let [v, d, l, r, t, k, n, w] = [
            self.vocab,
            self.d,
            self.layers,
            self.ratio,
            self.max_len,
            self.ranks,
            self.ng_rows,
            self.ng_dim,
        ]
        .map(|x| x as u64);
        let mat = |rows: u64, cols: u64| rows * (cols + 4);
        let floats = 4 * (v + t * d + MARKS as u64 * d + l * (5 * d + r * d) + 2 * d);
        let ngram = if n > 0 { mat(n, w) + mat(d, w) } else { 0 };
        let layer = mat(3 * d, d) + mat(d, d) + mat(r * d, d) + mat(d, r * d);
        HEADER_LEN as u64 + floats + mat(v, d) + k * mat(d, d) + ngram + l * layer
    }

    pub(crate) fn write_header(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(MAGIC);
        for v in [
            VERSION as usize,
            self.vocab,
            self.d,
            self.layers,
            self.heads,
            self.ratio,
            self.max_len,
            self.ranks,
            self.ng_rows,
            self.ng_dim,
            self.ctx_chars,
        ] {
            out.extend_from_slice(&(v as u32).to_le_bytes());
        }
    }

    pub(crate) fn read_header(data: &[u8]) -> io::Result<Self> {
        if data.len() < HEADER_LEN || &data[..4] != MAGIC {
            return Err(invalid("not a jamo model file"));
        }
        let version = read_u32(data, 4);
        if version != VERSION {
            return Err(invalid(format!(
                "model format version {version} is not supported (this build reads version {VERSION}); rebuild the model with `jamo model build`"
            )));
        }
        let field = |i: usize| read_u32(data, 8 + 4 * i) as usize;
        let shape = Shape {
            vocab: field(0),
            d: field(1),
            layers: field(2),
            heads: field(3),
            ratio: field(4),
            max_len: field(5),
            ranks: field(6),
            ng_rows: field(7),
            ng_dim: field(8),
            ctx_chars: field(9),
        };
        shape.validate()?;
        Ok(shape)
    }
}

/// 1 つの行列の置き場所
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mat {
    pub rows: usize,
    pub cols: usize,
    /// 行ごとの倍率 (f32 × rows) の先頭
    pub scale: usize,
    /// 重み (i8 × rows × cols) の先頭
    pub q: usize,
}

impl Mat {
    pub(crate) fn len(&self) -> usize {
        self.rows * self.cols
    }

    /// 行 `rows` だけの行列。
    ///
    /// 重みは 4 行ずつ詰めてあるので、始まりと終わりは 4 の倍数 (終わりは行列の最後でもよい)。
    pub(crate) fn rows(&self, rows: Range<usize>) -> Mat {
        debug_assert!(rows.start.is_multiple_of(4));
        debug_assert!(rows.end.is_multiple_of(4) || rows.end == self.rows);
        Mat {
            rows: rows.end - rows.start,
            cols: self.cols,
            scale: self.scale + 4 * rows.start,
            q: self.q + rows.start * self.cols,
        }
    }
}

/// 1 層ぶんの f32 配列の置き場所 (ファイル先頭からのバイト位置)
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayerFloats {
    pub n1w: usize,
    pub n1b: usize,
    pub n2w: usize,
    pub n2b: usize,
    pub f1b: usize,
    pub f2b: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LayerMats {
    pub qkv: Mat,
    pub o: Mat,
    pub f1: Mat,
    pub f2: Mat,
}

/// 全ての節の置き場所
#[derive(Debug, Clone)]
pub(crate) struct Layout {
    pub vocab: usize,
    pub pos: usize,
    pub seg: usize,
    pub layer_floats: Vec<LayerFloats>,
    pub normw: usize,
    pub normb: usize,
    pub tok: Mat,
    pub cand: Vec<Mat>,
    /// n-gram 表とその射影
    pub ngram: Option<(Mat, Mat)>,
    pub layer_mats: Vec<LayerMats>,
    /// ファイル全体の長さ
    pub len: usize,
}

impl Layout {
    /// 形から配置を決める。形は `validate` 済みであること (大きさは usize に収まる)
    pub(crate) fn of(s: &Shape) -> Layout {
        let mut at = HEADER_LEN;
        let mut take = |bytes: usize| {
            let start = at;
            at += bytes;
            start
        };
        let (d, wide) = (s.d, s.ratio * s.d);
        let vocab = take(4 * s.vocab);
        let pos = take(4 * s.max_len * d);
        let seg = take(4 * MARKS * d);
        let layer_floats = (0..s.layers)
            .map(|_| LayerFloats {
                n1w: take(4 * d),
                n1b: take(4 * d),
                n2w: take(4 * d),
                n2b: take(4 * d),
                f1b: take(4 * wide),
                f2b: take(4 * d),
            })
            .collect();
        let normw = take(4 * d);
        let normb = take(4 * d);
        let mut mat = |rows: usize, cols: usize| Mat {
            rows,
            cols,
            scale: take(4 * rows),
            q: take(rows * cols),
        };
        let tok = mat(s.vocab, d);
        let cand = (0..s.ranks).map(|_| mat(d, d)).collect();
        let ngram = (s.ng_rows > 0).then(|| (mat(s.ng_rows, s.ng_dim), mat(d, s.ng_dim)));
        let layer_mats = (0..s.layers)
            .map(|_| LayerMats {
                qkv: mat(3 * d, d),
                o: mat(d, d),
                f1: mat(wide, d),
                f2: mat(d, wide),
            })
            .collect();
        Layout {
            vocab,
            pos,
            seg,
            layer_floats,
            normw,
            normb,
            tok,
            cand,
            ngram,
            layer_mats,
            len: at,
        }
    }
}
