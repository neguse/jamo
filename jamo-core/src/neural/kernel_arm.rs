//! NEON はあるが内積命令 (SDOT) の無い 32 bit ARM (Cortex-A7 など) 向けの内積
//!
//! コンパイラは 32 bit ARM でこれらのループをベクトル命令にしない。
//! 8 bit の内積は 1 積和あたり 2 命令以上、f32 の内積と重みつきの和は 1 要素あたり 5 命令以上になる。
//! 手で書くと 8 bit の内積は 32 列 × 4 行を 31 命令 (1 積和あたり 0.24 命令)、f32 は 4 要素を 5〜6 命令で進められる。
//!
//! NEON の命令を使うので、NEON を持つ CPU 向けのビルド (`-C target-cpu=cortex-a7` など) でしかコンパイルできない。
//!
//! NEON の f32 の演算は、絶対値が 2^-126 より小さい数 (非正規化数) を 0 として扱う。
//! それ以外の結果は `kernel` の同じ名前の関数と 1 ビットも違わない。

use core::arch::asm;

use super::kernel::BLOCK;

/// 4 行を詰めた重み `g` と入力 `x` の内積 4 つ (整数の和を f32 にしたもの)。
///
/// 積 2 つを 16 bit の 1 レーンに足せるので (2 × 127 × 127 < 32768)、32 bit へ広げる加算は積 2 つにつき 1 回で済む。
#[inline]
pub(crate) fn dot4(g: &[u8], x: &[i8]) -> [f32; 4] {
    let n = x.len().min(g.len() / 4) / BLOCK * BLOCK;
    if n == 0 {
        return [0.0; 4];
    }
    let (d0, d1, d2, d3): (f32, f32, f32, f32);
    // SAFETY: ループは 1 周で x から 32 バイト、g から 128 バイトを読み、n / 32 周する。
    // n は x.len() と g.len() / 4 を超えない 32 の倍数なので、読む範囲はどちらもスライスの中に収まる。
    // メモリには書かない。
    // 書き換えるレジスタは全て出力か clobber に挙げてあり、スタックは使わない。
    // NEON の命令は `neon` feature を付けてビルドした人が CPU にあると約束している。
    unsafe {
        asm!(
            "vmov.i32 q8, #0",
            "vmov.i32 q9, #0",
            "vmov.i32 q10, #0",
            "vmov.i32 q11, #0",
            "2:",
            "vld1.8 {{d0-d3}}, [{x}]!",
            "vld1.8 {{d4-d7}}, [{g}]!",
            "vmull.s8 q12, d4, d0",
            "vmull.s8 q13, d5, d1",
            "vmlal.s8 q12, d6, d2",
            "vmlal.s8 q13, d7, d3",
            "vld1.8 {{d4-d7}}, [{g}]!",
            "vpadal.s16 q8, q12",
            "vpadal.s16 q8, q13",
            "vmull.s8 q14, d4, d0",
            "vmull.s8 q15, d5, d1",
            "vmlal.s8 q14, d6, d2",
            "vmlal.s8 q15, d7, d3",
            "vld1.8 {{d4-d7}}, [{g}]!",
            "vpadal.s16 q9, q14",
            "vpadal.s16 q9, q15",
            "vmull.s8 q12, d4, d0",
            "vmull.s8 q13, d5, d1",
            "vmlal.s8 q12, d6, d2",
            "vmlal.s8 q13, d7, d3",
            "vld1.8 {{d4-d7}}, [{g}]!",
            "vpadal.s16 q10, q12",
            "vpadal.s16 q10, q13",
            "vmull.s8 q14, d4, d0",
            "vmull.s8 q15, d5, d1",
            "vmlal.s8 q14, d6, d2",
            "vmlal.s8 q15, d7, d3",
            "subs {n}, {n}, #32",
            "vpadal.s16 q11, q14",
            "vpadal.s16 q11, q15",
            "bgt 2b",
            "vadd.i32 d16, d16, d17",
            "vadd.i32 d18, d18, d19",
            "vadd.i32 d20, d20, d21",
            "vadd.i32 d22, d22, d23",
            "vpadd.i32 d16, d16, d18",
            "vpadd.i32 d17, d20, d22",
            // 和は 2^24 より小さいので、f32 への変換で値は変わらない
            "vcvt.f32.s32 q0, q8",
            x = inout(reg) x.as_ptr() => _,
            g = inout(reg) g.as_ptr() => _,
            n = inout(reg) n => _,
            lateout("s0") d0, lateout("s1") d1, lateout("s2") d2, lateout("s3") d3,
            // 残りの q0-q3 と q8-q15。
            // d の名前で挙げる (NEON を使う指定の無いビルドでは q の名前の clobber が捨てられ、d0-d7 に置かれた値が壊れる)
            out("d2") _, out("d3") _,
            out("d4") _, out("d5") _, out("d6") _, out("d7") _,
            out("d16") _, out("d17") _, out("d18") _, out("d19") _,
            out("d20") _, out("d21") _, out("d22") _, out("d23") _,
            out("d24") _, out("d25") _, out("d26") _, out("d27") _,
            out("d28") _, out("d29") _, out("d30") _, out("d31") _,
            options(nostack),
        );
    }
    [d0, d1, d2, d3]
}

/// f32 の内積。4 つの和を並べて進め、最後に (0 + 1) + (2 + 3) で足す
#[inline]
pub(crate) fn dot_f(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let head = n & !3;
    let mut s = 0.0f32;
    if head > 0 {
        // SAFETY: ループは 1 周で a と b から 16 バイトずつ読み、head / 4 周する。
        // head は a.len() と b.len() を超えない 4 の倍数なので、読む範囲はどちらもスライスの中に収まる。
        // メモリには書かない。
        // 書き換えるレジスタは全て出力か clobber に挙げてあり、スタックは使わない。
        unsafe {
            asm!(
                "vmov.i32 q8, #0",
                "2:",
                "vld1.32 {{d0-d1}}, [{a}]!",
                "vld1.32 {{d2-d3}}, [{b}]!",
                "subs {n}, {n}, #4",
                // 積を丸めてから足す (積和をまとめて丸める vfma ではない)
                "vmla.f32 q8, q0, q1",
                "bgt 2b",
                "vpadd.f32 d16, d16, d17",
                "vpadd.f32 d0, d16, d16",
                a = inout(reg) a.as_ptr() => _,
                b = inout(reg) b.as_ptr() => _,
                n = inout(reg) head => _,
                lateout("s0") s, out("s1") _,
                out("d1") _, out("d2") _, out("d3") _, out("d16") _, out("d17") _,
                options(nostack, readonly),
            );
        }
    }
    for (x, y) in a[head..n].iter().zip(&b[head..n]) {
        s += x * y;
    }
    s
}

/// `out[i] += weight * value[i]`
#[inline]
pub(crate) fn add_scaled(out: &mut [f32], value: &[f32], weight: f32) {
    let n = out.len().min(value.len());
    let head = n & !3;
    if head > 0 {
        // SAFETY: ループは 1 周で value から 16 バイト読み、out の 16 バイトを読んで書き、head / 4 周する。
        // head は out.len() と value.len() を超えない 4 の倍数なので、触る範囲はどちらもスライスの中に収まる。
        // out は &mut なので value と重ならない。
        // 書き換えるレジスタは全て出力か clobber に挙げてあり、スタックは使わない。
        unsafe {
            asm!(
                "vdup.32 q2, {w}",
                "2:",
                "vld1.32 {{d0-d1}}, [{v}]!",
                "vld1.32 {{d16-d17}}, [{o}]",
                "subs {n}, {n}, #4",
                "vmla.f32 q8, q0, q2",
                "vst1.32 {{d16-d17}}, [{o}]!",
                "bgt 2b",
                w = in(reg) weight.to_bits(),
                v = inout(reg) value.as_ptr() => _,
                o = inout(reg) out.as_mut_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d4") _, out("d5") _, out("d16") _, out("d17") _,
                options(nostack),
            );
        }
    }
    for (o, &v) in out[head..n].iter_mut().zip(&value[head..n]) {
        *o += weight * v;
    }
}
