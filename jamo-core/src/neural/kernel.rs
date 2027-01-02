//! 8 bit 推論の数値計算
//!
//! どの CPU でも同じ結果になるように、浮動小数の演算の順序をここで決め、数学関数は四則演算だけで計算する (C ライブラリの exp や erf は実装ごとに最後の桁が違う)。
//! NaN だけは別で、ビットの並びが CPU ごとに違う (丸めはビットを読むので、結果も変わる)。

/// 詰めた重みの 1 かたまりの列数
pub(crate) const BLOCK: usize = 32;
/// GELU の表の刻み数 ([-8, 8] を 1 あたり 128 刻み)
pub(crate) const GELU_N: usize = 2048;

/// 1.5 × 2^23。足すと、小数部が丸められた整数が float の下位ビットに残る
pub(crate) const MAGIC: f32 = 12_582_912.0;

#[cfg(all(target_arch = "arm", feature = "neon"))]
pub(crate) use super::kernel_arm::{
    Act, add_scaled, argmax, dots, exp_sub, gelu, mix, mul_packed, normalize, quantize,
};
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
pub(crate) use super::kernel_plain::{
    Act, add_scaled, argmax, dots, exp_sub, gelu, mix, mul_packed, normalize, quantize,
};

// 1 組の内積。推論は `dots` を通して使い、名前で呼ぶのはテストだけ
#[cfg(all(test, target_arch = "arm", feature = "neon"))]
pub(crate) use super::kernel_arm::dot_f;
#[cfg(all(test, not(all(target_arch = "arm", feature = "neon"))))]
pub(crate) use super::kernel_plain::dot_f;

/// 行列のうち、4 行ずつ詰めた部分。
///
/// 重みの 1 かたまりは (行 0 の 32 列、行 1 の 32 列、行 2、行 3) で、4 行は `blocks` かたまりで 1 組になる。
pub(crate) struct Packed<'a> {
    pub q: &'a [[u8; 4 * BLOCK]],
    /// 4 行 1 組のかたまりの数 (列数 / 32)
    pub blocks: usize,
    /// 行ごとの倍率 (f32 のバイト列)
    pub scales: &'a [[u8; 4]],
    pub bias: Option<&'a [f32]>,
}

/// 詰めていない 1 行と入力の内積
pub(crate) fn dot_plain(row: &[u8], x: &[Act]) -> i32 {
    row.iter().zip(x).fold(0i32, |s, (&w, &v)| {
        s.wrapping_add((w as i8 as i32).wrapping_mul(v as i32))
    })
}

/// 最も近い整数へ丸める (ちょうど半分は偶数へ)。結果は [-127, 127] に収める
#[inline]
pub(crate) fn round_i8(v: f32) -> i8 {
    let n = ((v + MAGIC).to_bits() as i32).wrapping_sub(MAGIC.to_bits() as i32);
    n.clamp(-127, 127) as i8
}

/// exp に入れる値の下限。これより小さい値と NaN は、ここに丸める
pub(crate) const EXP_LOW: f32 = -87.0;
/// ln 2 を 2 つに分けたもの (上の桁、残り)
#[allow(clippy::excessive_precision)]
pub(crate) const EXP_LN2: [f32; 2] = [0.693359375, -2.12194440e-4];
/// exp の多項式の係数 (次数の高い順)
#[allow(clippy::excessive_precision)]
pub(crate) const EXP_POLY: [f32; 6] = [
    1.9875691500e-4,
    1.3981999507e-3,
    8.3334519073e-3,
    4.1665795894e-2,
    1.6666665459e-1,
    5.0000001201e-1,
];

/// `x <= 0` の exp。2^n × 多項式 (単精度の Cephes の形)
#[inline]
pub(crate) fn exp_neg(x: f32) -> f32 {
    let x = if x > EXP_LOW { x } else { EXP_LOW };
    let n = ((x * std::f32::consts::LOG2_E + MAGIC).to_bits() as i32)
        .wrapping_sub(MAGIC.to_bits() as i32)
        .clamp(-126, 0);
    let f = n as f32;
    let x = x - f * EXP_LN2[0];
    let x = x - f * EXP_LN2[1];
    let mut y = EXP_POLY[0];
    for c in &EXP_POLY[1..] {
        y = c + y * x;
    }
    y = (x + 1.0) + y * (x * x);
    y * f32::from_bits(((n + 127) as u32) << 23)
}

/// `v[j] = exp(v[j] - mx)` にして、その和を返す (`mx` は `v` の最大値)。和は先頭から順に足す
pub(crate) fn exp_shifted(v: &mut [f32], mx: f32) -> f32 {
    exp_sub(v, mx);
    let mut sum = 0.0;
    for &x in v.iter() {
        sum += x;
    }
    sum
}

/// `y = (x - 平均) / sqrt(分散 + 1e-5) * w + b`。平均と分散の和は先頭から順に足す
pub(crate) fn layernorm(x: &[f32], w: &[f32], b: &[f32], y: &mut [f32]) {
    let n = x.len() as f32;
    let mut mean = 0.0;
    for &v in x {
        mean += v;
    }
    mean /= n;
    let mut var = 0.0;
    for &v in x {
        var += (v - mean) * (v - mean);
    }
    let inv = 1.0 / (var / n + 1e-5).sqrt();
    normalize(x, mean, inv, w, b, y);
}

/// e^(-y)。0 <= y <= 36
fn exp_neg64(y: f64) -> f64 {
    let r = y / 64.0;
    let (mut term, mut sum) = (1.0f64, 1.0f64);
    for n in 1..=24 {
        term *= -r / n as f64;
        sum += term;
    }
    for _ in 0..6 {
        sum *= sum;
    }
    sum
}

/// erf(z)。級数 2/√π · e^(-z²) · Σ 2^n z^(2n+1) / (2n+1)!!
fn erf(z: f64) -> f64 {
    let a = z.abs();
    if a >= 6.0 {
        return z.signum();
    }
    let (mut term, mut sum, mut n) = (a, a, 0.0f64);
    while term > sum * 1e-17 {
        n += 1.0;
        term *= 2.0 * a * a / (2.0 * n + 1.0);
        sum += term;
    }
    let r = std::f64::consts::FRAC_2_SQRT_PI * exp_neg64(a * a) * sum;
    if z < 0.0 { -r } else { r }
}

/// GELU の厳密な値 (表を作るときだけ使う)
pub(crate) fn gelu_exact(x: f64) -> f64 {
    0.5 * x * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// GELU の表。i 番目は (x = (i - 1024) / 128 での値、次の刻みまでの差)
pub(crate) type GeluTable = [[f32; 2]; GELU_N + 1];

pub(crate) fn gelu_table() -> Box<GeluTable> {
    let at = |i: usize| gelu_exact((i as f64 - (GELU_N / 2) as f64) / 128.0) as f32;
    let mut table = Box::new([[0f32; 2]; GELU_N + 1]);
    for (i, pair) in table.iter_mut().enumerate() {
        *pair = [at(i), at(i + 1) - at(i)];
    }
    table
}

/// 表の最後の刻みのすぐ手前。これより上の位置は、ここに丸める
pub(crate) const GELU_TOP: f32 = GELU_N as f32 - 0.01;

/// GELU。[-8, 8] は表の線形補間、8 以上はそのまま
#[inline]
pub(crate) fn gelu_one(x: f32, table: &GeluTable) -> f32 {
    // NaN は表の先頭になる
    let t = (x + 8.0) * 128.0;
    let t = if t > 0.0 { t } else { 0.0 };
    let t = if t < GELU_TOP { t } else { GELU_TOP };
    let k = t as usize;
    let [y, step] = table[k.min(GELU_N)];
    let y = y + (t - k as f32) * step;
    if x >= 8.0 { x } else { y }
}
