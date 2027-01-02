//! どの CPU でも動く、ベクトルの計算
//!
//! 浮動小数の演算の順序は、ここに書いた式のとおりにする (`kernel_arm` は同じ順序で計算する)。

use super::kernel::{BLOCK, GeluTable, Packed, exp_neg, gelu_one, round_i8};

/// 行列に入れるベクトルの 1 要素。値は [-127, 127]。
///
/// 16 bit で持つと、コンパイラが内積を「16 bit の積 2 つの和」の命令 (x86 の pmaddwd など) にまとめる。
/// 8 bit のまま渡すと、積を 1 つずつ広げる遅い形になる。
pub(crate) type Act = i16;

/// 4 行ずつ詰めた重みを各位置の入力に掛ける。
/// `y[t * stride + r] = (行 r · 入力 t) * (行 r の倍率 * xs[t]) + bias[r]`
///
/// 入力 t は `xq` の `t * m.blocks` 番目から `m.blocks` かたまりで、倍率は `xs[t]`。
pub(crate) fn mul_packed(
    m: &Packed,
    xq: &[[Act; BLOCK]],
    xs: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    if m.blocks == 0 {
        return;
    }
    let groups = m.q.chunks_exact(m.blocks).zip(m.scales.as_chunks::<4>().0);
    for (g, (group, scale)) in groups.enumerate() {
        let r = 4 * g;
        let scale = scale.map(f32::from_le_bytes);
        let bias = m
            .bias
            .map_or([0.0; 4], |b| [b[r], b[r + 1], b[r + 2], b[r + 3]]);
        for (t, &s) in xs.iter().enumerate() {
            let x = &xq[t * m.blocks..(t + 1) * m.blocks];
            let mut acc = [0i32; 4];
            for (gb, xb) in group.iter().zip(x) {
                for (a, row) in acc.iter_mut().zip(gb.as_chunks::<BLOCK>().0) {
                    let mut sum = 0i32;
                    for (&w, &v) in row.iter().zip(xb) {
                        sum = sum.wrapping_add((w as i8 as i32).wrapping_mul(v as i32));
                    }
                    *a = a.wrapping_add(sum);
                }
            }
            let out = &mut y[t * stride + r..t * stride + r + 4];
            for k in 0..4 {
                out[k] = acc[k] as f32 * (scale[k] * s) + bias[k];
            }
        }
    }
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

/// `out[j] = query · (rows の j * stride 番目からの query.len() 要素)`。内積は `dot_f` と同じ足し方
pub(crate) fn dots(query: &[f32], rows: &[f32], stride: usize, out: &mut [f32]) {
    for (j, o) in out.iter_mut().enumerate() {
        *o = dot_f(query, &rows[j * stride..j * stride + query.len()]);
    }
}

/// `out[i] += weights[j] * (rows の j * stride + i 番目)` を、j の小さい順に足す
pub(crate) fn mix(out: &mut [f32], rows: &[f32], stride: usize, weights: &[f32]) {
    for (j, &w) in weights.iter().enumerate() {
        add_scaled(out, &rows[j * stride..j * stride + out.len()], w);
    }
}

/// `v[j] = exp(v[j] - mx)`
pub(crate) fn exp_sub(v: &mut [f32], mx: f32) {
    for x in v.iter_mut() {
        *x = exp_neg(*x - mx);
    }
}

/// `y[i] = (x[i] - mean) * inv * w[i] + b[i]`
pub(crate) fn normalize(x: &[f32], mean: f32, inv: f32, w: &[f32], b: &[f32], y: &mut [f32]) {
    for i in 0..x.len() {
        y[i] = (x[i] - mean) * inv * w[i] + b[i];
    }
}

/// `u[i] = gelu(u[i])`
pub(crate) fn gelu(u: &mut [f32], table: &GeluTable) {
    for v in u.iter_mut() {
        *v = gelu_one(*v, table);
    }
}

/// 最も大きい値の位置。同じ値なら先のもの。先頭が NaN なら 0
pub(crate) fn argmax(v: &[f32]) -> usize {
    let mut best = 0;
    for (i, &x) in v.iter().enumerate() {
        if x > v[best] {
            best = i;
        }
    }
    best
}
