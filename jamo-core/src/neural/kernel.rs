//! 8 bit 推論の数値計算
//!
//! どの CPU でも同じ結果になるように、浮動小数の演算の順序をここで決め、数学関数は
//! 四則演算だけで計算する (C ライブラリの exp や erf は実装ごとに最後の桁が違う)。
//! NaN だけは別で、ビットの並びが CPU ごとに違う (丸めはビットを読むので、結果も変わる)。

/// 詰めた重みの 1 かたまりの列数
pub(crate) const BLOCK: usize = 32;
/// GELU の表の刻み数 ([-8, 8] を 1 あたり 128 刻み)
pub(crate) const GELU_N: usize = 2048;

/// 1.5 × 2^23。足すと、小数部が丸められた整数が float の下位ビットに残る
const MAGIC: f32 = 12_582_912.0;

/// 行列に入れるベクトルの 1 要素。値は [-127, 127]。
///
/// 16 bit で持つと、コンパイラが内積を「16 bit の積 2 つの和」の命令 (x86 の pmaddwd など) に
/// まとめる。8 bit のまま渡すと、積を 1 つずつ広げる遅い形になる。
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
pub(crate) type Act = i16;

/// 行列に入れるベクトルの 1 要素。値は [-127, 127]。手で書いた内積は 8 bit のまま読む
#[cfg(all(target_arch = "arm", feature = "neon"))]
pub(crate) type Act = i8;

#[cfg(all(target_arch = "arm", feature = "neon"))]
pub(crate) use super::kernel_arm::{add_scaled, dot_f, dot4};

/// 4 行を詰めた重み `g` と入力 `x` の内積 4 つ (整数の和を f32 にしたもの)。
///
/// `g` は 32 列ごとに (行 0 の 32 列、行 1 の 32 列、行 2、行 3) が並ぶ。`x.len()` は 32 の倍数で、
/// `g.len() == 4 * x.len()`。
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
#[inline]
pub(crate) fn dot4(g: &[u8], x: &[Act]) -> [f32; 4] {
    let mut acc = [0i32; 4];
    let (groups, inputs) = (g.as_chunks::<{ 4 * BLOCK }>().0, x.as_chunks::<BLOCK>().0);
    for (gb, xb) in groups.iter().zip(inputs) {
        for (a, row) in acc.iter_mut().zip(gb.as_chunks::<BLOCK>().0) {
            let mut s = 0i32;
            for (&w, &v) in row.iter().zip(xb) {
                s = s.wrapping_add((w as i8 as i32).wrapping_mul(v as i32));
            }
            *a = a.wrapping_add(s);
        }
    }
    acc.map(|v| v as f32)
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

/// `q[c] = x[c] / s` を丸めたもの。`s = max|x| / 127` を返す
pub(crate) fn quantize(x: &[f32], q: &mut [Act]) -> f32 {
    let mut lanes = [0f32; 4];
    let (chunks, rest) = x.as_chunks::<4>();
    for c in chunks {
        for i in 0..4 {
            let a = c[i].abs();
            if a > lanes[i] {
                lanes[i] = a;
            }
        }
    }
    let mut mx = 1e-12f32;
    for a in lanes.into_iter().chain(rest.iter().map(|v| v.abs())) {
        if a > mx {
            mx = a;
        }
    }
    let inv = 127.0 / mx;
    for (o, &v) in q.iter_mut().zip(x) {
        *o = round_i8(v * inv) as Act;
    }
    mx / 127.0
}

/// f32 の内積。4 つの和を並べて進め、最後に (0 + 1) + (2 + 3) で足す
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
#[inline]
pub(crate) fn dot_f(a: &[f32], b: &[f32]) -> f32 {
    let mut l = [0f32; 4];
    let ((ac, ar), (bc, br)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    for (x, y) in ac.iter().zip(bc) {
        for i in 0..4 {
            l[i] += x[i] * y[i];
        }
    }
    let mut s = (l[0] + l[1]) + (l[2] + l[3]);
    for (x, y) in ar.iter().zip(br) {
        s += x * y;
    }
    s
}

/// `out[i] += weight * value[i]`
#[cfg(not(all(target_arch = "arm", feature = "neon")))]
#[inline]
pub(crate) fn add_scaled(out: &mut [f32], value: &[f32], weight: f32) {
    let ((oc, or), (vc, vr)) = (out.as_chunks_mut::<4>(), value.as_chunks::<4>());
    for (o, v) in oc.iter_mut().zip(vc) {
        for i in 0..4 {
            o[i] += weight * v[i];
        }
    }
    for (o, &v) in or.iter_mut().zip(vr) {
        *o += weight * v;
    }
}

/// `x <= 0` の exp。2^n × 多項式 (単精度の Cephes の形)
#[inline]
#[allow(clippy::excessive_precision)]
fn exp_neg(x: f32) -> f32 {
    let x = if x > -87.0 { x } else { -87.0 };
    let n = ((x * std::f32::consts::LOG2_E + MAGIC).to_bits() as i32)
        .wrapping_sub(MAGIC.to_bits() as i32)
        .clamp(-126, 0);
    let f = n as f32;
    let x = x - f * 0.693359375;
    let x = x - f * -2.12194440e-4;
    let mut y = 1.9875691500e-4f32;
    y = 1.3981999507e-3 + y * x;
    y = 8.3334519073e-3 + y * x;
    y = 4.1665795894e-2 + y * x;
    y = 1.6666665459e-1 + y * x;
    y = 5.0000001201e-1 + y * x;
    y = (x + 1.0) + y * (x * x);
    y * f32::from_bits(((n + 127) as u32) << 23)
}

/// `v[j] = exp(v[j] - mx)` にして、その和を返す (`mx` は `v` の最大値)
pub(crate) fn exp_shifted(v: &mut [f32], mx: f32) -> f32 {
    for x in v.iter_mut() {
        *x = exp_neg(*x - mx);
    }
    let mut sum = 0.0;
    for &x in v.iter() {
        sum += x;
    }
    sum
}

/// `y = (x - 平均) / sqrt(分散 + 1e-5) * w + b`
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
    for i in 0..x.len() {
        y[i] = (x[i] - mean) * inv * w[i] + b[i];
    }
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

/// `u[i] = gelu(u[i])`。[-8, 8] は表の線形補間、8 以上はそのまま
pub(crate) fn gelu(u: &mut [f32], table: &GeluTable) {
    const TOP: f32 = GELU_N as f32 - 0.01;
    for v in u.iter_mut() {
        let x = *v;
        // NaN は表の先頭になる
        let t = (x + 8.0) * 128.0;
        let t = if t > 0.0 { t } else { 0.0 };
        let t = if t < TOP { t } else { TOP };
        let k = t as usize;
        let [y, step] = table[k.min(GELU_N)];
        let y = y + (t - k as f32) * step;
        *v = if x >= 8.0 { x } else { y };
    }
}
