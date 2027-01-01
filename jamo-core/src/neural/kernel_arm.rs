//! NEON はあるが内積命令 (SDOT) の無い 32 bit ARM (Cortex-A7 など) 向けの、ベクトルの計算
//!
//! コンパイラは 32 bit ARM でこれらのループをベクトル命令にしない。
//! 8 bit の内積は 1 積和あたり 2 命令以上、f32 の計算は 1 要素あたり 5〜30 命令になる。
//! 手で書くと 8 bit の内積は 32 列 × 4 行を 31 命令 (1 積和あたり 0.24 命令)、f32 の計算は 4 要素を 5〜24 命令で進められる。
//!
//! NEON の命令を使うので、NEON を持つ CPU 向けのビルド (`-C target-cpu=cortex-a7` など) でしかコンパイルできない。
//! NEON の命令は `neon` feature を付けてビルドした人が CPU にあると約束している。
//!
//! NEON の f32 の演算は、絶対値が 2^-126 より小さい数 (非正規化数) を 0 として扱う。
//! それ以外の結果は `kernel_plain` の同じ名前の関数と 1 ビットも違わない。
//!
//! どの `asm!` も、書き換えるレジスタを全て出力か clobber に挙げ、スタックを使わない。
//! clobber は d の名前で挙げる (NEON を使う指定の無いビルドでは q の名前の clobber が捨てられ、d0-d7 に置かれた値が壊れる)。

use core::arch::asm;

use super::kernel::{
    BLOCK, EXP_LN2, EXP_LOW, EXP_POLY, GELU_TOP, GeluTable, MAGIC, Packed, exp_neg, gelu_one,
    round_i8,
};

/// 行列に入れるベクトルの 1 要素。値は [-127, 127]。手で書いた内積は 8 bit のまま読む
pub(crate) type Act = i8;

/// 4 行ずつ詰めた重みを各位置の入力に掛ける。
/// `y[t * stride + r] = (行 r · 入力 t) * (行 r の倍率 * xs[t]) + bias[r]`
///
/// 入力 t は `xq` の `t * m.blocks` 番目から `m.blocks` かたまりで、倍率は `xs[t]`。
///
/// 積 2 つを 16 bit の 1 レーンに足せるので (2 × 128 × 127 < 32768)、32 bit へ広げる加算は積 2 つにつき 1 回で済む。
pub(crate) fn mul_packed(
    m: &Packed,
    xq: &[[Act; BLOCK]],
    xs: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    let (blocks, n) = (m.blocks, xs.len());
    if blocks == 0 || n == 0 {
        return;
    }
    let groups = (m.q.len() / blocks).min(m.scales.len() / 4);
    if groups == 0 {
        return;
    }
    let q = &m.q[..groups * blocks];
    let scales = &m.scales[..4 * groups];
    let bias = m.bias.map(|b| &b[..4 * groups]);
    let xq = &xq[..n * blocks];
    let y = &mut y[..(n - 1) * stride + 4 * groups];
    // ループの中でメモリから読む値 (レジスタが足りないぶん)
    let mut args = [
        // +0: 位置の数
        n,
        // +4: 4 行を終えたときに xq を戻すバイト数
        n * blocks * BLOCK,
        // +8: 4 行を終えたときに y を戻すバイト数 (次の 4 行へ進む 16 バイトを引いてある)
        (4 * n * stride).wrapping_sub(16),
        // +12: 次の 4 行の bias (無ければ 0)
        bias.map_or(0, |b| b.as_ptr() as usize),
        // +16: 残りの 4 行の組の数
        groups,
    ];
    // SAFETY: 外のループは 4 行 1 組ごとに groups 周、中のループは位置ごとに n 周、内のループは 32 列ごとに blocks 周する。
    // 1 組で、scales から 16 バイト、bias があれば 16 バイトを読む。scales と bias は 4 * groups 要素ある。
    // 1 位置で、q のその組の blocks かたまり (128 バイトずつ) と xq の続きの blocks かたまり (32 バイトずつ) を読み、xs から 4 バイト読んで、y に 16 バイト書く。
    // q は groups * blocks かたまり、xq は n * blocks かたまり、xs は n 要素ある。
    // y に書く先は、位置 t、組 i で t * stride + 4 * i 番目からの 4 要素で、y は (n - 1) * stride + 4 * groups 要素ある。
    // args は 20 バイトの中を読み書きするだけ。
    // pld は q の終わりより先を指すことがあるが、メモリを読み書きする命令ではない。
    unsafe {
        asm!(
            "2:",
            "vld1.8 {{d8-d9}}, [{scales}]!",
            "ldr {c}, [{p}, #12]",
            "vmov.i32 q5, #0",
            "cmp {c}, #0",
            "beq 3f",
            "vld1.32 {{d10-d11}}, [{c}]!",
            "str {c}, [{p}, #12]",
            "3:",
            "ldr {n}, [{p}]",
            "4:",
            "vmov.i32 q8, #0",
            "vmov.i32 q9, #0",
            "vmov.i32 q10, #0",
            "vmov.i32 q11, #0",
            "mov {c}, {blocks}",
            "5:",
            // 3 かたまり先の重みを先に取り寄せる (読むだけの合図で、範囲の外を指しても何も起きない)
            "pld [{g}, #384]",
            "pld [{g}, #448]",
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
            "subs {c}, {c}, #1",
            "vpadal.s16 q11, q14",
            "vpadal.s16 q11, q15",
            "bgt 5b",
            // 次の位置も同じ 4 行を読む
            "sub {g}, {g}, {blocks}, lsl #7",
            "vadd.i32 d16, d16, d17",
            "vadd.i32 d18, d18, d19",
            "vadd.i32 d20, d20, d21",
            "vadd.i32 d22, d22, d23",
            "vld1.32 {{d2[], d3[]}}, [{xs}]!",
            "vpadd.i32 d16, d16, d18",
            "vpadd.i32 d17, d20, d22",
            "vmul.f32 q1, q4, q1",
            // 和が 2^24 を超えても、最も近い f32 (半分は偶数) になるのは同じ
            "vcvt.f32.s32 q0, q8",
            // 積を丸めてから足す (積和をまとめて丸める vfma ではない)
            "vmul.f32 q0, q0, q1",
            "vadd.f32 q0, q0, q5",
            "subs {n}, {n}, #1",
            "vst1.32 {{d0-d1}}, [{y}], {stride}",
            "bgt 4b",
            // 次の 4 行へ。入力と倍率は先頭の位置に戻す
            "ldr {c}, [{p}, #4]",
            "ldr {n}, [{p}, #8]",
            "add {g}, {g}, {blocks}, lsl #7",
            "sub {x}, {x}, {c}",
            "sub {y}, {y}, {n}",
            "ldr {c}, [{p}]",
            "ldr {n}, [{p}, #16]",
            "sub {xs}, {xs}, {c}, lsl #2",
            "subs {n}, {n}, #1",
            "str {n}, [{p}, #16]",
            "bgt 2b",
            p = in(reg) args.as_mut_ptr(),
            scales = inout(reg) scales.as_ptr() => _,
            g = inout(reg) q.as_ptr() => _,
            x = inout(reg) xq.as_ptr() => _,
            xs = inout(reg) xs.as_ptr() => _,
            y = inout(reg) y.as_mut_ptr() => _,
            blocks = in(reg) blocks,
            stride = in(reg) 4 * stride,
            c = out(reg) _,
            n = out(reg) _,
            out("d0") _, out("d1") _, out("d2") _, out("d3") _,
            out("d4") _, out("d5") _, out("d6") _, out("d7") _,
            out("d8") _, out("d9") _, out("d10") _, out("d11") _,
            out("d16") _, out("d17") _, out("d18") _, out("d19") _,
            out("d20") _, out("d21") _, out("d22") _, out("d23") _,
            out("d24") _, out("d25") _, out("d26") _, out("d27") _,
            out("d28") _, out("d29") _, out("d30") _, out("d31") _,
            options(nostack),
        );
    }
}

/// `q[c] = x[c] / s` を丸めたもの。`s = max|x| / 127` を返す
pub(crate) fn quantize(x: &[f32], q: &mut [Act]) -> f32 {
    let head = x.len() & !3;
    let mut lanes = [0f32; 4];
    if head > 0 {
        let (l0, l1, l2, l3): (f32, f32, f32, f32);
        // SAFETY: ループは 1 周で x から 16 バイト読み、head / 4 周する。
        // head は x.len() を超えない 4 の倍数なので、読む範囲はスライスの中に収まる。
        // メモリには書かない。
        unsafe {
            asm!(
                "vmov.i32 q8, #0",
                "2:",
                "vld1.32 {{d0-d1}}, [{x}]!",
                "vabs.f32 q0, q0",
                "subs {n}, {n}, #4",
                // 大きいときだけ入れ替える (NaN は入れない。vmax は NaN を残す)
                "vcgt.f32 q1, q0, q8",
                "vbit q8, q0, q1",
                "bgt 2b",
                "vorr q0, q8, q8",
                x = inout(reg) x.as_ptr() => _,
                n = inout(reg) head => _,
                lateout("s0") l0, lateout("s1") l1, lateout("s2") l2, lateout("s3") l3,
                out("d2") _, out("d3") _, out("d16") _, out("d17") _,
                options(nostack, readonly),
            );
        }
        lanes = [l0, l1, l2, l3];
    }
    let mut mx = 1e-12f32;
    for a in lanes.into_iter().chain(x[head..].iter().map(|v| v.abs())) {
        if a > mx {
            mx = a;
        }
    }
    let inv = 127.0 / mx;
    let n = x.len().min(q.len());
    let head = n & !7;
    if head > 0 {
        // SAFETY: ループは 1 周で x から 32 バイト読んで q に 8 バイト書き、head / 8 周する。
        // head は x.len() と q.len() を超えない 8 の倍数なので、触る範囲はどちらもスライスの中に収まる。
        // q は &mut なので x と重ならない。
        unsafe {
            asm!(
                "vdup.32 q8, {inv}",
                "vdup.32 q9, {magic}",
                "2:",
                "vld1.32 {{d0-d3}}, [{x}]!",
                "vmul.f32 q0, q0, q8",
                "vmul.f32 q1, q1, q8",
                // 足した結果のビットから MAGIC のビットを引くと、丸めた整数になる
                "vadd.f32 q0, q0, q9",
                "vadd.f32 q1, q1, q9",
                "vsub.i32 q0, q0, q9",
                "vsub.i32 q1, q1, q9",
                // x * inv の絶対値は 127 を僅かに超えるだけなので、丸めた整数は [-127, 127] に収まる。
                // NaN は NEON の演算で正の既定の NaN になり、8 bit へ狭めるときに 127 になる
                "vqmovn.s32 d0, q0",
                "vqmovn.s32 d1, q1",
                "vqmovn.s16 d0, q0",
                "subs {n}, {n}, #8",
                "vst1.8 {{d0}}, [{q}]!",
                "bgt 2b",
                inv = in(reg) inv.to_bits(),
                magic = in(reg) MAGIC.to_bits(),
                x = inout(reg) x.as_ptr() => _,
                q = inout(reg) q.as_mut_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d2") _, out("d3") _,
                out("d16") _, out("d17") _, out("d18") _, out("d19") _,
                options(nostack),
            );
        }
    }
    for (o, &v) in q[head..n].iter_mut().zip(&x[head..n]) {
        *o = round_i8(v * inv);
    }
    mx / 127.0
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

/// `out[j] = query · (rows の j * stride 番目からの query.len() 要素)`。内積は `dot_f` と同じ足し方
pub(crate) fn dots(query: &[f32], rows: &[f32], stride: usize, out: &mut [f32]) {
    let (len, n) = (query.len(), out.len());
    if n == 0 {
        return;
    }
    let rows = &rows[..(n - 1) * stride + len];
    if len == 0 || !len.is_multiple_of(8) {
        for (j, o) in out.iter_mut().enumerate() {
            *o = dot_f(query, &rows[j * stride..j * stride + len]);
        }
        return;
    }
    // SAFETY: 外のループは n 周する。
    // 1 周で、内のループが query の len 要素と、rows の j * stride 番目からの len 要素を 32 バイトずつ読み (len は 8 の倍数)、out に 4 バイト書く。
    // rows は (n - 1) * stride + len 要素、out は n 要素あるので、触る範囲は全てスライスの中に収まる。
    unsafe {
        asm!(
            "2:",
            "vmov.i32 q8, #0",
            "mov {a}, {q}",
            "mov {b}, {r}",
            "mov {c}, {len}",
            "3:",
            "vld1.32 {{d0-d3}}, [{a}]!",
            "vld1.32 {{d4-d7}}, [{b}]!",
            "subs {c}, {c}, #8",
            // 積を丸めてから足す (積和をまとめて丸める vfma ではない)。
            // 4 要素ずつ同じレジスタへ順に足すので、`dot_f` と同じ足し方になる
            "vmla.f32 q8, q0, q2",
            "vmla.f32 q8, q1, q3",
            "bgt 3b",
            "vpadd.f32 d16, d16, d17",
            "add {r}, {r}, {stride}",
            "vpadd.f32 d0, d16, d16",
            "subs {n}, {n}, #1",
            "vst1.32 {{d0[0]}}, [{o}]!",
            "bgt 2b",
            q = in(reg) query.as_ptr(),
            r = inout(reg) rows.as_ptr() => _,
            stride = in(reg) 4 * stride,
            len = in(reg) len,
            o = inout(reg) out.as_mut_ptr() => _,
            n = inout(reg) n => _,
            a = out(reg) _,
            b = out(reg) _,
            c = out(reg) _,
            out("d0") _, out("d1") _, out("d2") _, out("d3") _,
            out("d4") _, out("d5") _, out("d6") _, out("d7") _,
            out("d16") _, out("d17") _,
            options(nostack),
        );
    }
}

/// `out[i] += weights[j] * (rows の j * stride + i 番目)` を、j の小さい順に足す
pub(crate) fn mix(out: &mut [f32], rows: &[f32], stride: usize, weights: &[f32]) {
    let (len, n) = (out.len(), weights.len());
    if n == 0 {
        return;
    }
    let rows = &rows[..(n - 1) * stride + len];
    if len == 0 || !len.is_multiple_of(8) {
        for (j, &w) in weights.iter().enumerate() {
            add_scaled(out, &rows[j * stride..j * stride + len], w);
        }
        return;
    }
    // SAFETY: 外のループは n 周する。
    // 1 周で、weights から 4 バイト読み、内のループが rows の j * stride 番目からの len 要素を読んで、out の len 要素を読んで書く (32 バイトずつ、len は 8 の倍数)。
    // rows は (n - 1) * stride + len 要素、weights は n 要素あるので、触る範囲は全てスライスの中に収まる。
    // out は &mut なので他と重ならない。
    unsafe {
        asm!(
            "2:",
            "vld1.32 {{d4[], d5[]}}, [{w}]!",
            "mov {a}, {o}",
            "mov {b}, {r}",
            "mov {c}, {len}",
            "3:",
            "vld1.32 {{d0-d3}}, [{b}]!",
            "vld1.32 {{d16-d19}}, [{a}]",
            "subs {c}, {c}, #8",
            // 積を丸めてから足す (積和をまとめて丸める vfma ではない)
            "vmla.f32 q8, q0, q2",
            "vmla.f32 q9, q1, q2",
            "vst1.32 {{d16-d19}}, [{a}]!",
            "bgt 3b",
            "add {r}, {r}, {stride}",
            "subs {n}, {n}, #1",
            "bgt 2b",
            o = in(reg) out.as_mut_ptr(),
            r = inout(reg) rows.as_ptr() => _,
            stride = in(reg) 4 * stride,
            len = in(reg) len,
            w = inout(reg) weights.as_ptr() => _,
            n = inout(reg) n => _,
            a = out(reg) _,
            b = out(reg) _,
            c = out(reg) _,
            out("d0") _, out("d1") _, out("d2") _, out("d3") _, out("d4") _, out("d5") _,
            out("d16") _, out("d17") _, out("d18") _, out("d19") _,
            options(nostack),
        );
    }
}

/// `v[j] = exp(v[j] - mx)`。`kernel::exp_neg` と同じ式を 4 つずつ計算する
pub(crate) fn exp_sub(v: &mut [f32], mx: f32) {
    let head = v.len() & !3;
    if head > 0 {
        // ループの前にレジスタ (q4〜q15) へ読む定数 12 個と、ループの中で読む多項式の最後の係数
        let table = [
            mx,
            EXP_LOW,
            std::f32::consts::LOG2_E,
            MAGIC,
            EXP_POLY[4],
            EXP_LN2[0],
            EXP_LN2[1],
            EXP_POLY[0],
            EXP_POLY[1],
            EXP_POLY[2],
            1.0,
            EXP_POLY[3],
            EXP_POLY[5],
        ];
        // SAFETY: ループは 1 周で v の 16 バイトを読んで書き、head / 4 周する。
        // head は v.len() を超えない 4 の倍数なので、触る範囲はスライスの中に収まる。
        // table は 13 要素の中を読むだけ。
        unsafe {
            asm!(
                "vld1.32 {{d8[], d9[]}}, [{t}]!",
                "vld1.32 {{d10[], d11[]}}, [{t}]!",
                "vld1.32 {{d12[], d13[]}}, [{t}]!",
                "vld1.32 {{d14[], d15[]}}, [{t}]!",
                "vld1.32 {{d16[], d17[]}}, [{t}]!",
                "vld1.32 {{d18[], d19[]}}, [{t}]!",
                "vld1.32 {{d20[], d21[]}}, [{t}]!",
                "vld1.32 {{d22[], d23[]}}, [{t}]!",
                "vld1.32 {{d24[], d25[]}}, [{t}]!",
                "vld1.32 {{d26[], d27[]}}, [{t}]!",
                "vld1.32 {{d28[], d29[]}}, [{t}]!",
                "vld1.32 {{d30[], d31[]}}, [{t}]!",
                "2:",
                "vld1.32 {{d0-d1}}, [{v}]",
                "vsub.f32 q0, q0, q4",
                // 下限より大きいときだけ残す (NaN は下限になる)
                "vcgt.f32 q1, q0, q5",
                "vbsl q1, q0, q5",
                // n = x / ln 2 を丸めた整数。足した結果のビットから MAGIC のビットを引く。
                // x は下限以上なので n は -126 以上。上は 0 で止める
                "vmul.f32 q2, q1, q6",
                "vadd.f32 q2, q2, q7",
                "vsub.i32 q2, q2, q7",
                "vmov.i32 q3, #0",
                "vmin.s32 q2, q2, q3",
                "vcvt.f32.s32 q3, q2",
                // x から n ln 2 を引く。積を丸めてから引く (まとめて丸める vfms ではない)
                "vmls.f32 q1, q3, q9",
                "vmls.f32 q1, q3, q10",
                "vmul.f32 q0, q11, q1",
                "vadd.f32 q0, q0, q12",
                "vmul.f32 q0, q0, q1",
                "vadd.f32 q0, q0, q13",
                "vmul.f32 q0, q0, q1",
                "vadd.f32 q0, q0, q15",
                "vmul.f32 q0, q0, q1",
                "vadd.f32 q0, q0, q8",
                "vld1.32 {{d6[], d7[]}}, [{t}]",
                "vmul.f32 q0, q0, q1",
                "vadd.f32 q0, q0, q3",
                "vmul.f32 q3, q1, q1",
                "vadd.f32 q1, q1, q14",
                "vmul.f32 q0, q0, q3",
                // 2^n は、n を指数の位置へずらして 1.0 のビットに足したもの
                "vshl.i32 q2, q2, #23",
                "vadd.f32 q0, q1, q0",
                "vadd.i32 q2, q2, q14",
                "subs {n}, {n}, #4",
                "vmul.f32 q0, q0, q2",
                "vst1.32 {{d0-d1}}, [{v}]!",
                "bgt 2b",
                t = inout(reg) table.as_ptr() => _,
                v = inout(reg) v.as_mut_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d2") _, out("d3") _,
                out("d4") _, out("d5") _, out("d6") _, out("d7") _,
                out("d8") _, out("d9") _, out("d10") _, out("d11") _,
                out("d12") _, out("d13") _, out("d14") _, out("d15") _,
                out("d16") _, out("d17") _, out("d18") _, out("d19") _,
                out("d20") _, out("d21") _, out("d22") _, out("d23") _,
                out("d24") _, out("d25") _, out("d26") _, out("d27") _,
                out("d28") _, out("d29") _, out("d30") _, out("d31") _,
                options(nostack),
            );
        }
    }
    for x in v[head..].iter_mut() {
        *x = exp_neg(*x - mx);
    }
}

/// `y[i] = (x[i] - mean) * inv * w[i] + b[i]`
pub(crate) fn normalize(x: &[f32], mean: f32, inv: f32, w: &[f32], b: &[f32], y: &mut [f32]) {
    let n = x.len();
    let (w, b, y) = (&w[..n], &b[..n], &mut y[..n]);
    let head = n & !3;
    if head > 0 {
        // SAFETY: ループは 1 周で x、w、b から 16 バイトずつ読んで y に 16 バイト書き、head / 4 周する。
        // 4 つのスライスはどれも n 要素で、head は n を超えない 4 の倍数なので、触る範囲は全てスライスの中に収まる。
        // y は &mut なので他と重ならない。
        unsafe {
            asm!(
                "vdup.32 q2, {mean}",
                "vdup.32 q3, {inv}",
                "2:",
                "vld1.32 {{d0-d1}}, [{x}]!",
                "vld1.32 {{d2-d3}}, [{w}]!",
                "vld1.32 {{d16-d17}}, [{b}]!",
                "vsub.f32 q0, q0, q2",
                "vmul.f32 q0, q0, q3",
                "subs {n}, {n}, #4",
                // 積を丸めてから足す (積和をまとめて丸める vfma ではない)
                "vmla.f32 q8, q0, q1",
                "vst1.32 {{d16-d17}}, [{y}]!",
                "bgt 2b",
                mean = in(reg) mean.to_bits(),
                inv = in(reg) inv.to_bits(),
                x = inout(reg) x.as_ptr() => _,
                w = inout(reg) w.as_ptr() => _,
                b = inout(reg) b.as_ptr() => _,
                y = inout(reg) y.as_mut_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d2") _, out("d3") _,
                out("d4") _, out("d5") _, out("d6") _, out("d7") _,
                out("d16") _, out("d17") _,
                options(nostack),
            );
        }
    }
    for i in head..n {
        y[i] = (x[i] - mean) * inv * w[i] + b[i];
    }
}

/// `u[i] = gelu(u[i])`
pub(crate) fn gelu(u: &mut [f32], table: &GeluTable) {
    let head = u.len() & !3;
    if head > 0 {
        // SAFETY: ループは 1 周で u の 16 バイトを読んで書き、head / 4 周する。
        // head は u.len() を超えない 4 の倍数なので、触る範囲はスライスの中に収まる。
        // 表は 4 要素それぞれについて、表の先頭 + 8k から 8 バイト読む。
        // 位置は 0 と GELU_TOP の間に収めてから整数にするので (NaN は 0 になる)、k は 0 以上 GELU_N 未満で、表の GELU_N + 1 組の中に収まる。
        unsafe {
            asm!(
                "vmov.f32 q10, #8.0",
                "vdup.32 q11, {a}",
                "vdup.32 q12, {b}",
                "vdup.32 q13, {table}",
                "2:",
                "vld1.32 {{d0-d1}}, [{u}]",
                "vadd.f32 q1, q0, q10",
                "vmul.f32 q1, q1, q11",
                // 0 より大きいときだけ残す (NaN は 0 になる。vmax は NaN を残す)
                "vcgt.f32 q2, q1, #0",
                "vand q1, q1, q2",
                "vmin.f32 q1, q1, q12",
                // 0 の方向へ切り捨てる
                "vcvt.s32.f32 q2, q1",
                "vcvt.f32.s32 q3, q2",
                "vshl.i32 q2, q2, #3",
                "vsub.f32 q1, q1, q3",
                "vadd.i32 q2, q2, q13",
                "vmov {a}, {b}, d4",
                "vld1.32 {{d16}}, [{a}]",
                "vld1.32 {{d17}}, [{b}]",
                "vmov {a}, {b}, d5",
                "vld1.32 {{d18}}, [{a}]",
                "vld1.32 {{d19}}, [{b}]",
                // (値、差) の 4 組を、値 4 つと差 4 つに分ける
                "vuzp.32 q8, q9",
                "vcge.f32 q2, q0, q10",
                // 積を丸めてから足す (積和をまとめて丸める vfma ではない)
                "vmla.f32 q8, q1, q9",
                "vbsl q2, q0, q8",
                "subs {n}, {n}, #4",
                "vst1.32 {{d4-d5}}, [{u}]!",
                "bgt 2b",
                a = inout(reg) 128f32.to_bits() => _,
                b = inout(reg) GELU_TOP.to_bits() => _,
                table = in(reg) table.as_ptr(),
                u = inout(reg) u.as_mut_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d2") _, out("d3") _,
                out("d4") _, out("d5") _, out("d6") _, out("d7") _,
                out("d16") _, out("d17") _, out("d18") _, out("d19") _,
                out("d20") _, out("d21") _, out("d22") _, out("d23") _,
                out("d24") _, out("d25") _, out("d26") _, out("d27") _,
                options(nostack),
            );
        }
    }
    for v in u[head..].iter_mut() {
        *v = gelu_one(*v, table);
    }
}

/// 最も大きい値の位置。同じ値なら先のもの。先頭が NaN なら 0
pub(crate) fn argmax(v: &[f32]) -> usize {
    if v.first().is_none_or(|x| x.is_nan()) {
        return 0;
    }
    let head = v.len() & !3;
    let mut best = 0;
    if head > 0 {
        // 先頭の 4 つは各レーンの最初の位置。ループのあとは、各レーンの最大値 4 つと、その位置 4 つになる
        let mut lanes = [0u32, 1, 2, 3, 0, 0, 0, 0];
        // SAFETY: ループは 1 周で v から 16 バイト読み、head / 4 周する。
        // head は v.len() を超えない 4 の倍数なので、読む範囲はスライスの中に収まる。
        // lanes は最初に 16 バイト読み、最後に 32 バイト書く。
        unsafe {
            asm!(
                "vld1.32 {{d18-d19}}, [{lanes}]",
                "vdup.32 q8, {low}",
                "vmov.i32 q11, #4",
                "vorr q10, q9, q9",
                "2:",
                "vld1.32 {{d0-d1}}, [{v}]!",
                "subs {n}, {n}, #4",
                // 大きいときだけ、値と位置を入れ替える (同じ値と NaN では入れ替えない)
                "vcgt.f32 q1, q0, q8",
                "vbit q8, q0, q1",
                "vbit q9, q10, q1",
                "vadd.i32 q10, q10, q11",
                "bgt 2b",
                "vst1.32 {{d16-d19}}, [{lanes}]",
                lanes = in(reg) lanes.as_mut_ptr(),
                low = in(reg) f32::NEG_INFINITY.to_bits(),
                v = inout(reg) v.as_ptr() => _,
                n = inout(reg) head => _,
                out("d0") _, out("d1") _, out("d2") _, out("d3") _,
                out("d16") _, out("d17") _, out("d18") _, out("d19") _,
                out("d20") _, out("d21") _, out("d22") _, out("d23") _,
                options(nostack),
            );
        }
        // 1 度も入れ替わらなかったレーンは -∞ のままで、位置は最初の 0〜3
        let (values, at) = lanes.split_at(4);
        let mut k = 0;
        for i in 1..4 {
            let (a, b) = (f32::from_bits(values[i]), f32::from_bits(values[k]));
            if a > b || (a == b && at[i] < at[k]) {
                k = i;
            }
        }
        best = at[k] as usize;
    }
    for i in head..v.len() {
        if v[i] > v[best] {
            best = i;
        }
    }
    best
}
