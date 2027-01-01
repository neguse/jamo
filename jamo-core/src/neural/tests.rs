use super::format::{HEADER_LEN, Layout};
use super::kernel::*;
use super::*;

/// 決まった列を出す乱数 (テスト用のモデルと入力を作る)
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }

    /// [-1, 1) の値
    fn unit(&mut self) -> f32 {
        self.next() as f32 / 8_388_608.0 - 1.0
    }

    fn byte(&mut self, extreme: bool) -> i8 {
        let v = self.next();
        if extreme {
            if v & 2 == 0 { 127 } else { -127 }
        } else {
            ((v % 255) as i32 - 127) as i8
        }
    }
}

pub(crate) const SHAPE: Shape = Shape {
    vocab: 43,
    d: 32,
    layers: 2,
    heads: 4,
    ratio: 4,
    max_len: 128,
    ranks: 4,
    ng_rows: 64,
    ng_dim: 32,
    ctx_chars: 5,
};

/// `export.py` の形の重みファイル。全ての値は [-0.5, 0.5) の乱数
fn weights(s: &Shape, seed: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [
        0x4B4B_4333,
        s.vocab,
        s.d,
        s.layers,
        s.heads,
        s.ratio,
        s.max_len,
        s.ranks,
        s.ng_rows,
        s.ng_dim,
    ] {
        out.extend_from_slice(&(v as u32).to_le_bytes());
    }
    let (d, wide) = (s.d, s.ratio * s.d);
    let ngram = if s.ng_rows > 0 {
        s.ng_rows * s.ng_dim + d * s.ng_dim
    } else {
        0
    };
    let layer = 5 * d + wide + 4 * d * d + 2 * wide * d;
    let n =
        s.vocab * d + s.max_len * d + s.ranks * d * d + 3 * d + ngram + s.layers * layer + 2 * d;
    let mut rng = Lcg(seed);
    for _ in 0..n {
        out.extend_from_slice(&(rng.unit() * 0.5).to_le_bytes());
    }
    out
}

/// 特殊トークン 6 つと、あ から順のひらがな (43 字なら て まで)
fn vocab(n: usize) -> Vec<String> {
    let mut v: Vec<String> = ["<pad>", "<eos>", "<ctx>", "<in>", "<out>", "<unk>"]
        .map(String::from)
        .to_vec();
    v.extend((0..n - 6).map(|i| char::from_u32('あ' as u32 + i as u32).unwrap().to_string()));
    v
}

pub(crate) fn model_bytes(s: &Shape, seed: u32) -> Vec<u8> {
    build(BuildInput {
        weights: &weights(s, seed),
        vocab: &vocab(s.vocab),
        ctx_chars: s.ctx_chars,
    })
    .unwrap()
}

fn model(s: &Shape, seed: u32) -> Model {
    Model::from_vec(model_bytes(s, seed)).unwrap()
}

/// 乱数のプロンプト。先頭は `<ctx>`、最後は `<out>`、読みの位置には候補と文節の印が付く
fn random_prompt(s: &Shape, len: usize, seed: u32) -> Prompt {
    let mut rng = Lcg(seed);
    let token = |rng: &mut Lcg| (6 + rng.next() as usize % (s.vocab - 6)) as u16;
    let mut p = Prompt::default();
    for t in 0..len {
        let reading = t > len / 3 && t + 1 < len;
        p.ids.push(if t == 0 {
            CTX
        } else if t == len / 3 {
            IN
        } else if t + 1 == len {
            OUT
        } else {
            token(&mut rng)
        });
        for r in 0..s.ranks {
            p.cand.push(if reading && (t + r) % 5 != 0 {
                token(&mut rng)
            } else {
                0
            });
        }
        p.mark
            .push(if reading { 1 + (t % 3 != 0) as u16 } else { 0 });
    }
    p
}

/// 4 行を `BLOCK` 列ごとに交互に並べる
fn pack4(rows: &[Vec<u8>]) -> Vec<u8> {
    let n = rows[0].len();
    let mut g = vec![0u8; 4 * n];
    for b in (0..n).step_by(BLOCK) {
        for k in 0..4 {
            g[4 * b + BLOCK * k..4 * b + BLOCK * (k + 1)].copy_from_slice(&rows[k][b..b + BLOCK]);
        }
    }
    g
}

/// f32 の列を、モデルファイルと同じバイト列にする
fn le_bytes(v: &[f32]) -> Vec<[u8; 4]> {
    v.iter().map(|x| x.to_le_bytes()).collect()
}

#[test]
fn test_mul_packed_equals_plain_sum() {
    let mut rng = Lcg(12345);
    for round in 0..600 {
        let n = [32, 192, 768][round % 3];
        let extreme = round % 7 == 0;
        let rows: Vec<Vec<u8>> = (0..4)
            .map(|_| (0..n).map(|_| rng.byte(extreme) as u8).collect())
            .collect();
        let x: Vec<Act> = (0..n).map(|_| rng.byte(extreme) as Act).collect();
        let g = pack4(&rows);
        let packed = Packed {
            q: g.as_chunks().0,
            blocks: n / BLOCK,
            scales: &le_bytes(&[1.0; 4]),
            bias: None,
        };
        let expected: [i32; 4] = std::array::from_fn(|k| dot_plain(&rows[k], &x));
        let mut y = [0f32; 4];
        mul_packed(&packed, x.as_chunks().0, &[1.0], &mut y, 0);
        assert_eq!(y, expected.map(|v| v as f32), "round {round}");
        let slow: i32 = rows[0]
            .iter()
            .zip(&x)
            .map(|(&w, &v)| w as i8 as i32 * v as i32)
            .sum();
        assert_eq!(expected[0], slow);
    }
}

#[test]
fn test_mul_packed_scales_each_position_and_adds_bias() {
    const UNTOUCHED: f32 = 1234.5;
    let mut rng = Lcg(4242);
    for (round, (cols, groups, n, stride)) in [
        (32, 1, 1, 0),
        (32, 1, 3, 4),
        (64, 2, 5, 11),
        (192, 3, 9, 12),
        (768, 2, 2, 9),
        (192, 5, 1, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let rows: Vec<Vec<u8>> = (0..4 * groups)
            .map(|_| (0..cols).map(|_| rng.byte(false) as u8).collect())
            .collect();
        let q: Vec<u8> = rows.chunks(4).flat_map(pack4).collect();
        let xq: Vec<Act> = (0..n * cols).map(|_| rng.byte(false) as Act).collect();
        let xs: Vec<f32> = (0..n).map(|_| rng.unit() * 0.01).collect();
        let scale: Vec<f32> = (0..4 * groups).map(|_| rng.unit() * 0.003).collect();
        let bias: Vec<f32> = (0..4 * groups).map(|_| rng.unit()).collect();
        let with_bias = round % 2 == 0;
        let mut y = vec![UNTOUCHED; (n - 1) * stride + 4 * groups + 3];
        let mut expected = y.clone();
        for t in 0..n {
            for r in 0..4 * groups {
                let d = dot_plain(&rows[r], &xq[t * cols..(t + 1) * cols]);
                let b = if with_bias { bias[r] } else { 0.0 };
                expected[t * stride + r] = d as f32 * (scale[r] * xs[t]) + b;
            }
        }
        let packed = Packed {
            q: q.as_chunks().0,
            blocks: cols / BLOCK,
            scales: &le_bytes(&scale),
            bias: with_bias.then_some(&bias),
        };
        mul_packed(&packed, xq.as_chunks().0, &xs, &mut y, stride);
        for (i, (got, want)) in y.iter().zip(&expected).enumerate() {
            assert_eq!(got.to_bits(), want.to_bits(), "round {round}, i = {i}");
        }
        // 位置が無ければ何も書かない
        let mut y = [UNTOUCHED; 4];
        mul_packed(&packed, &[], &[], &mut y, 4);
        assert_eq!(y, [UNTOUCHED; 4]);
    }
}

#[test]
fn test_argmax_is_the_first_largest_value() {
    let mut rng = Lcg(5);
    for n in [1, 2, 3, 4, 5, 7, 8, 9, 43, 5557] {
        for round in 0..40 {
            // 値の種類を少なくして、同じ値が何度も出るようにする
            let mut v: Vec<f32> = (0..n).map(|_| (rng.next() % 64) as f32 - 40.0).collect();
            if round % 4 == 1 {
                for odd in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
                    let at = rng.next() as usize % n;
                    v[at] = odd;
                }
            }
            let mut want = 0;
            for i in 0..n {
                if v[i] > v[want] {
                    want = i;
                }
            }
            assert_eq!(argmax(&v), want, "n = {n}, round {round}");
        }
    }
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    assert_eq!(argmax(&[]), 0);
    assert_eq!(argmax(&[nan, 1.0, 2.0, 3.0, 4.0]), 0);
    assert_eq!(argmax(&[-inf; 9]), 0);
    assert_eq!(argmax(&[-inf, nan, nan, nan, nan, nan]), 0);
    assert_eq!(argmax(&[-1.0, nan, -1.0, 0.0, -0.0, inf, inf, 3.0]), 5);
    assert_eq!(argmax(&[-0.0, 0.0, -0.0, 0.0, 0.0]), 0);
}

/// [-1, 1) の f32
fn unit(rng: &mut Lcg) -> f32 {
    rng.byte(false) as f32 / 128.0
}

#[test]
fn test_dot_f_adds_four_running_sums() {
    let mut rng = Lcg(777);
    for n in [0, 1, 3, 4, 5, 47, 48, 50, 192] {
        let a: Vec<f32> = (0..n).map(|_| unit(&mut rng) * 3.0).collect();
        let b: Vec<f32> = (0..n).map(|_| unit(&mut rng) * 5.0).collect();
        let mut lanes = [0f32; 4];
        for i in 0..n / 4 * 4 {
            lanes[i % 4] += a[i] * b[i];
        }
        let mut expected = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
        for i in n / 4 * 4..n {
            expected += a[i] * b[i];
        }
        assert_eq!(dot_f(&a, &b).to_bits(), expected.to_bits(), "n = {n}");
    }
}

#[test]
fn test_add_scaled_adds_each_product() {
    let mut rng = Lcg(778);
    for n in [0, 1, 3, 4, 5, 47, 48, 50, 192] {
        let value: Vec<f32> = (0..n).map(|_| unit(&mut rng) * 3.0).collect();
        let start: Vec<f32> = (0..n).map(|_| unit(&mut rng) * 5.0).collect();
        let weight = unit(&mut rng);
        let mut out = start.clone();
        add_scaled(&mut out, &value, weight);
        for i in 0..n {
            let expected = start[i] + weight * value[i];
            assert_eq!(out[i].to_bits(), expected.to_bits(), "n = {n}, i = {i}");
        }
    }
}

#[test]
fn test_dots_and_mix_equal_one_position_at_a_time() {
    let mut rng = Lcg(606);
    for (len, stride, n) in [
        (4, 4, 1),
        (48, 192, 7),
        (8, 32, 30),
        (6, 9, 5),
        (48, 48, 3),
        (1, 2, 4),
        (16, 16, 2),
        (12, 20, 3),
    ] {
        // 和が丸まる値にする (丸めの無い値では、足す順を変えても同じ結果になる)
        let rows: Vec<f32> = (0..(n - 1) * stride + len + 3)
            .map(|_| rng.unit() * 3.0)
            .collect();
        let query: Vec<f32> = (0..len).map(|_| rng.unit() * 2.0).collect();
        let mut out = vec![0f32; n];
        dots(&query, &rows, stride, &mut out);
        for j in 0..n {
            let want = dot_f(&query, &rows[j * stride..j * stride + len]);
            assert_eq!(out[j].to_bits(), want.to_bits(), "len = {len}, j = {j}");
        }
        let weights: Vec<f32> = (0..n).map(|_| rng.unit()).collect();
        let start: Vec<f32> = (0..len).map(|_| rng.unit()).collect();
        let (mut got, mut want) = (start.clone(), start);
        mix(&mut got, &rows, stride, &weights);
        for j in 0..n {
            add_scaled(&mut want, &rows[j * stride..j * stride + len], weights[j]);
        }
        for i in 0..len {
            assert_eq!(got[i].to_bits(), want[i].to_bits(), "len = {len}, i = {i}");
        }
    }
    // 位置が無ければ何も書かない
    let mut out = [7.0f32; 4];
    dots(&[1.0; 4], &[], 4, &mut []);
    mix(&mut out, &[], 4, &[]);
    assert_eq!(out, [7.0; 4]);
}

#[test]
fn test_round_i8_rounds_half_to_even() {
    for (v, expected) in [
        (0.5, 0),
        (1.5, 2),
        (2.5, 2),
        (-0.5, 0),
        (-1.5, -2),
        (126.5, 126),
        (-126.5, -126),
    ] {
        assert_eq!(round_i8(v), expected, "{v}");
    }
    let mut v = -127.0f32;
    while v <= 127.0 {
        assert_eq!(round_i8(v), v.round_ties_even() as i8, "{v}");
        v += 0.003_7;
    }
    // 範囲の外と NaN は [-127, 127] に収める
    assert_eq!(round_i8(300.0), 127);
    assert_eq!(round_i8(-300.0), -127);
    assert!((-127..=127).contains(&round_i8(f32::NAN)));
}

#[test]
fn test_quantize_scales_to_the_largest_value() {
    let x = [0.5, -2.0, 1.0, 0.25, 0.007];
    let mut q: [Act; 5] = [0; 5];
    let scale = quantize(&x, &mut q);
    assert_eq!(scale, 2.0 / 127.0);
    assert_eq!(q, [32, -127, 64, 16, 0]);
    // 全て 0 でも割り算で壊れない
    assert_eq!(quantize(&[0.0; 4], &mut q[..4]), 1e-12 / 127.0);
    assert_eq!(&q[..4], &[0; 4]);
}

#[test]
fn test_quantize_rounds_each_value_at_every_length() {
    let mut rng = Lcg(99);
    for n in [1, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 33, 192, 768] {
        for round in 0..24 {
            let mut x: Vec<f32> = if round % 2 == 0 {
                (0..n).map(|_| rng.unit() * 6.0).collect()
            } else {
                // 最大値が 127 なら倍率は 1 で、0.5 刻みの値はちょうど半分の丸めになる
                (0..n)
                    .map(|_| (rng.next() % 509) as f32 * 0.5 - 127.0)
                    .collect()
            };
            let peak = rng.next() as usize % n;
            x[peak] = if round % 2 == 0 { -7.25 } else { 127.0 };
            if round % 3 == 0 {
                x[peak] = -x[peak];
            }
            let mx = x.iter().fold(1e-12f32, |m, v| m.max(v.abs()));
            let mut q = vec![0 as Act; n];
            let scale = quantize(&x, &mut q);
            assert_eq!(scale.to_bits(), (mx / 127.0).to_bits());
            for i in 0..n {
                let want = (x[i] * (127.0 / mx)).round_ties_even().clamp(-127.0, 127.0);
                assert_eq!(q[i], want as Act, "n = {n}, round {round}, i = {i}");
            }
        }
    }
}

#[test]
fn test_layernorm_centers_scales_and_shifts() {
    let mut rng = Lcg(2024);
    for n in [1, 3, 4, 5, 32, 33, 192] {
        let x: Vec<f32> = (0..n).map(|_| rng.unit() * 4.0 + 0.5).collect();
        let w: Vec<f32> = (0..n).map(|_| rng.unit() * 2.0).collect();
        let b: Vec<f32> = (0..n).map(|_| rng.unit()).collect();
        let mut y = vec![0f32; n];
        layernorm(&x, &w, &b, &mut y);
        let mean = x.iter().fold(0f32, |s, v| s + v) / n as f32;
        let var = x.iter().fold(0f32, |s, v| s + (v - mean) * (v - mean)) / n as f32;
        let inv = 1.0 / (var + 1e-5).sqrt();
        for i in 0..n {
            let want = (x[i] - mean) * inv * w[i] + b[i];
            assert_eq!(y[i].to_bits(), want.to_bits(), "n = {n}, i = {i}");
        }
        // 平均 0、分散 1 にしてから w を掛けて b を足す
        let plain: Vec<f32> = (0..n).map(|i| (y[i] - b[i]) / w[i]).collect();
        if n >= 32 {
            let m = plain.iter().sum::<f32>() / n as f32;
            let v = plain.iter().map(|p| (p - m) * (p - m)).sum::<f32>() / n as f32;
            assert!(m.abs() < 1e-3 && (v - 1.0).abs() < 1e-2, "n = {n}: {m} {v}");
        }
    }
}

#[test]
fn test_exp_shifted_matches_exp() {
    let mut worst = 0.0f64;
    let mut a = -87.0f32;
    while a <= 0.0 {
        let mut v = [a, a + 0.001, a + 0.002, a + 0.003, 0.0];
        let expected = v.map(|x| (x as f64).exp());
        let sum = exp_shifted(&mut v, 0.0);
        for (got, want) in v.iter().zip(expected) {
            worst = worst.max((*got as f64 - want).abs() / want);
        }
        assert!((sum as f64 - expected.iter().sum::<f64>()).abs() < 1e-4);
        a += 0.0137;
    }
    assert!(worst < 1e-5, "worst relative error {worst}");
    // 最大値を引いてから計算する
    let mut v = [1.0f32, 3.0];
    exp_shifted(&mut v, 3.0);
    assert!((v[0] - (-2.0f32).exp()).abs() < 1e-6 && v[1] == 1.0);
}

#[test]
fn test_exp_shifted_of_a_slice_equals_exp_of_each_value() {
    let special = [
        0.0,
        -0.0,
        -87.0,
        -87.5,
        -86.999,
        -1000.0,
        f32::NEG_INFINITY,
        f32::NAN,
        3.0,
        f32::INFINITY,
        -1e-40,
        -0.693,
        -0.693_147_2,
        -43.5,
    ];
    let mut rng = Lcg(808);
    for n in [1, 3, 4, 5, 8, 13, 64, 67] {
        let x: Vec<f32> = (0..n)
            .map(|i| {
                if i % 3 == 1 {
                    special[(i / 3) % special.len()]
                } else {
                    -((rng.next() % 9000) as f32) / 100.0
                }
            })
            .collect();
        for mx in [0.0f32, -1.5] {
            let mut v = x.clone();
            let sum = exp_shifted(&mut v, mx);
            let mut want_sum = 0.0f32;
            for i in 0..n {
                let want = exp_neg(x[i] - mx);
                assert_eq!(
                    v[i].to_bits(),
                    want.to_bits(),
                    "n = {n}, i = {i}, mx = {mx}"
                );
                want_sum += want;
            }
            assert_eq!(sum.to_bits(), want_sum.to_bits(), "n = {n}, mx = {mx}");
        }
    }
    // NaN と -87 以下は e^-87、0 は 1
    assert_eq!(exp_neg(f32::NAN), exp_neg(-87.0));
    assert_eq!(exp_neg(-1000.0), exp_neg(-87.0));
    assert_eq!(exp_neg(0.0), 1.0);
}

#[test]
fn test_gelu_matches_known_values() {
    // x Φ(x)。Φ は標準正規分布の累積分布関数
    for (x, expected) in [
        (0.0, 0.0),
        (1.0, 0.841_344_746_068_543),
        (-1.0, -0.158_655_253_931_457),
        (3.0, 2.995_950_305_905_11),
        (-3.0, -0.004_049_694_094_89),
        (0.5, 0.345_731_230_637_007),
    ] {
        assert!(
            (gelu_exact(x) - expected).abs() < 1e-12,
            "{x}: {}",
            gelu_exact(x)
        );
    }
    let table = gelu_table();
    let mut xs = Vec::new();
    let mut x = -9.0f32;
    while x <= 9.0 {
        xs.push(x);
        x += 0.001_37;
    }
    let mut v = xs.clone();
    gelu(&mut v, &table);
    let worst = xs.iter().zip(&v).fold(0.0f64, |worst, (&x, &y)| {
        worst.max((y as f64 - gelu_exact(x as f64)).abs())
    });
    assert!(worst < 1e-5, "worst absolute error {worst}");
    let mut v = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 100.0, -100.0];
    gelu(&mut v, &table);
    assert_eq!(v[1..4], [f32::INFINITY, table[0][0], 100.0]);
}

#[test]
fn test_gelu_of_a_slice_equals_gelu_of_each_value() {
    let table = gelu_table();
    let special = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        100.0,
        -100.0,
        8.0,
        -8.0,
        7.999_999,
        -7.999_999,
        7.996,
        0.0,
        -0.0,
        1e-40,
    ];
    let mut rng = Lcg(31);
    for n in [1, 3, 4, 5, 8, 13, 64, 67, 768] {
        let x: Vec<f32> = (0..n)
            .map(|i| {
                if i % 3 == 1 {
                    special[(i / 3) % special.len()]
                } else {
                    rng.unit() * 10.0
                }
            })
            .collect();
        let mut v = x.clone();
        gelu(&mut v, &table);
        for i in 0..n {
            assert_eq!(
                v[i].to_bits(),
                gelu_one(x[i], &table).to_bits(),
                "n = {n}, i = {i}"
            );
        }
    }
    // NaN と -8 以下は表の先頭、8 以上はそのまま
    assert_eq!(gelu_one(f32::NAN, &table), table[0][0]);
    assert_eq!(gelu_one(-8.0, &table), table[0][0]);
    assert_eq!(gelu_one(8.0, &table), 8.0);
}

#[test]
fn test_layout_fills_the_file_without_gaps() {
    for s in [
        SHAPE,
        Shape {
            ng_rows: 0,
            ng_dim: 0,
            ..SHAPE
        },
        Shape {
            vocab: 5557,
            d: 192,
            layers: 5,
            ratio: 4,
            max_len: 272,
            ng_rows: 262_144,
            ..SHAPE
        },
    ] {
        s.validate().unwrap();
        let l = Layout::of(&s);
        assert_eq!(l.len as u64, s.file_len());
        assert_eq!(l.vocab, HEADER_LEN);
        let last = l.layer_mats.last().unwrap().f2;
        assert_eq!(last.q + last.len(), l.len);
    }
}

#[test]
fn test_build_and_open_keep_shape_and_vocab() {
    let m = model(&SHAPE, 1);
    assert_eq!(*m.shape(), SHAPE);
    assert_eq!(m.file_len(), model_bytes(&SHAPE, 1).len());
    assert_eq!(m.text(&[CTX, 6, 7, EOS, 42, 9999]), "あぃて");
    assert_eq!(m.id('あ'), 6);
    assert_eq!(m.id('漢'), UNK);
}

#[test]
fn test_packed_rows_come_back_as_built() {
    // 行ごとに、最大の絶対値が 127 になる倍率で丸めた値が入っている
    let (s, w) = (SHAPE, weights(&SHAPE, 1));
    let m = model(&s, 1);
    let tok = &m.layout.tok;
    let mut row = vec![0u8; s.d];
    for r in [0, 1, 2, 3, 4, 39, 40, 42] {
        m.packed_row(tok, r, &mut row);
        let f: Vec<f32> = (0..s.d)
            .map(|c| read_f32(&w, 40 + 4 * (r * s.d + c)))
            .collect();
        let mx = f.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert_eq!(m.scale(tok, r), mx / 127.0);
        let expected: Vec<u8> = f
            .iter()
            .map(|v| (v / (mx / 127.0)).round_ties_even() as i8 as u8)
            .collect();
        assert_eq!(row, expected, "row {r}");
    }
}

#[test]
fn test_prompt_lays_candidates_over_the_reading() {
    let m = model(&SHAPE, 1);
    let id = |c: char| m.id(c);
    // 左文脈は最後の 5 文字。文節は「かき」(2 文字) と「くけこ」(3 文字)
    let p = m.prompt(
        "あいうえおかき",
        "かきくけこ",
        &[
            (2, &["さ", "しすせ"][..]),
            (3, &["たちつてて", "", "そ"][..]),
        ],
    );
    let ids: Vec<u16> = [CTX]
        .into_iter()
        .chain("うえおかき".chars().map(id))
        .chain([IN])
        .chain("かきくけこ".chars().map(id))
        .chain([OUT])
        .collect();
    assert_eq!(p.ids, ids);
    assert_eq!(p.mark, [0, 0, 0, 0, 0, 0, 0, 1, 2, 1, 2, 2, 0]);
    // 候補の文字は、文節の中の位置に比例した位置から取る
    let rank = |r: usize| -> Vec<u16> { (0..p.ids.len()).map(|t| p.cand[t * 4 + r]).collect() };
    let at = |text: &str| -> Vec<u16> {
        text.chars()
            .map(|c| if c == '・' { 0 } else { id(c) })
            .collect()
    };
    assert_eq!(rank(0), at("・・・・・・・ささたちて・"));
    assert_eq!(rank(1), at("・・・・・・・しす・・・・"));
    assert_eq!(rank(2), at("・・・・・・・・・そそそ・"));
    assert_eq!(rank(3), at("・・・・・・・・・・・・・"));
    // 文節の長さの合計が読みと合わなければ、候補なし
    let q = m.prompt("", "かきくけこ", &[(2, &["さ"][..])]);
    assert_eq!(q.ids.len(), 8);
    assert!(q.cand.iter().chain(&q.mark).all(|&v| v == 0));
    // 文字表に無い文字は <unk>
    assert_eq!(m.prompt("", "漢", &[(1, &["字"][..])]).cand[2 * 4], UNK);
}

/// プロンプトを 1 位置ずつ通す。各位置の出力 (最後の正規化の前) を返す
fn run_one_by_one(m: &Model, w: &mut Work, p: &Prompt) -> Vec<f32> {
    let (n, d, ranks) = (p.ids.len(), m.shape().d, m.shape().ranks);
    w.seq.clear();
    w.seq.extend_from_slice(&p.ids);
    let mut states = Vec::new();
    for t in 0..n {
        m.embed(
            w,
            0,
            t,
            Some((&p.cand[t * ranks..(t + 1) * ranks], p.mark[t])),
            n - 1,
        );
        m.forward(w, 1, t);
        states.extend_from_slice(&w.hs[..d]);
    }
    states
}

/// 生成を 1 つずつ進め、(トークン、各回の出力の全ビットのハッシュ) を返す。プロンプトは通してあること
fn generate_with_hash(m: &Model, w: &mut Work, max_new: usize) -> (Vec<u16>, u64) {
    let op = w.seq.len() - 1;
    let (mut out, mut hash) = (Vec::new(), 0xcbf2_9ce4_8422_2325u64);
    loop {
        let next = m.next_token(w, 0);
        for v in &w.logits {
            for b in v.to_bits().to_le_bytes() {
                hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        let t = w.seq.len();
        if out.len() == max_new || next == EOS || t >= m.shape().max_len - 1 {
            return (out, hash);
        }
        out.push(next);
        w.seq.push(next);
        m.embed(w, 0, t, None, op);
        m.forward(w, 1, t);
    }
}

const SHAPES: [Shape; 3] = [
    SHAPE,
    Shape {
        ng_rows: 0,
        ng_dim: 0,
        ..SHAPE
    },
    Shape {
        d: 64,
        heads: 2,
        ratio: 2,
        ..SHAPE
    },
];

#[test]
fn test_batched_prompt_equals_one_position_at_a_time() {
    for s in SHAPES {
        let m = model(&s, 7);
        let (mut w, mut v) = (Work::new(&m), Work::new(&m));
        for (len, seed) in [(4, 1), (9, 2), (27, 3)] {
            let p = random_prompt(&s, len, seed);
            let states = run_one_by_one(&m, &mut v, &p);
            // まとめて通しても、最後の位置の出力と、全ての位置の key / value が 1 ビットも違わない
            w.seq.clear();
            w.seq.extend_from_slice(&p.ids);
            for t in 0..len {
                m.embed(
                    &mut w,
                    t,
                    t,
                    Some((&p.cand[t * s.ranks..(t + 1) * s.ranks], p.mark[t])),
                    len - 1,
                );
            }
            m.forward(&mut w, len, 0);
            let bits = |x: &[f32]| x.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
            let last = (len - 1) * s.d..len * s.d;
            assert_eq!(
                bits(&w.hs[last.clone()]),
                bits(&states[last]),
                "{s:?} len {len}"
            );
            for l in 0..s.layers {
                assert_eq!(bits(&w.kc[l][..len * s.d]), bits(&v.kc[l][..len * s.d]));
                assert_eq!(bits(&w.vc[l][..len * s.d]), bits(&v.vc[l][..len * s.d]));
            }
            // 公開している入口の生成も同じ
            let (ids, _) = generate_with_hash(&m, &mut v, 100);
            assert_eq!(m.generate(&mut w, &p, 100).unwrap(), ids);
        }
    }
}

#[test]
fn test_outputs_are_the_same_on_every_platform() {
    // 浮動小数の計算の順序を変えると、この値は変わる。変えたら doc/neural.md の点数を測り直すこと
    let expected: [(usize, u64); 3] = [
        (20, 0xe076_d8e2_9133_c968),
        (20, 0x3a57_9585_eabe_11e6),
        (0, 0xa510_0401_5b3c_15ca),
    ];
    let mut got = Vec::new();
    for s in SHAPES {
        let m = model(&s, 7);
        let mut w = Work::new(&m);
        run_one_by_one(&m, &mut w, &random_prompt(&s, 27, 3));
        let (ids, hash) = generate_with_hash(&m, &mut w, 20);
        got.push((ids.len(), hash));
    }
    assert_eq!(got, expected, "{got:#x?}");
}

#[test]
fn test_generate_stops_at_the_limits() {
    let m = model(&SHAPE, 7);
    let mut w = Work::new(&m);
    let p = random_prompt(&SHAPE, 9, 2);
    let all = m.generate(&mut w, &p, 100).unwrap();
    // max_new で切っても、そこまでは同じ
    assert_eq!(m.generate(&mut w, &p, 3).unwrap(), all[..3]);
    assert_eq!(m.generate(&mut w, &p, 0).unwrap(), Vec::<u16>::new());
    // 作業領域を使い回しても、前の変換が残らない
    m.generate(&mut w, &random_prompt(&SHAPE, 20, 5), 100)
        .unwrap();
    assert_eq!(m.generate(&mut w, &p, 100).unwrap(), all);
    // 位置 (128) が尽きたら止まる。プロンプトは 9 なので、あと 118 個まで
    let most = m.generate(&mut w, &p, 118).unwrap();
    assert!(most.len() <= 118 && most.starts_with(&all));
    // 長すぎるプロンプトは先頭を落とす
    let long = random_prompt(&SHAPE, 60, 9);
    let tail = Prompt {
        ids: long.ids[33..].to_vec(),
        cand: long.cand[33 * 4..].to_vec(),
        mark: long.mark[33..].to_vec(),
    };
    assert_eq!(
        m.generate(&mut w, &long, 100).unwrap(),
        m.generate(&mut w, &tail, 100).unwrap()
    );
}

#[test]
fn test_begin_rejects_a_prompt_that_does_not_fit() {
    let m = model(&SHAPE, 7);
    let mut w = Work::new(&m);
    let good = random_prompt(&SHAPE, 9, 2);
    let bad = [
        Prompt::default(),
        Prompt {
            ids: vec![43; 9],
            ..good.clone()
        },
        Prompt {
            cand: vec![0; 9],
            ..good.clone()
        },
        Prompt {
            cand: vec![43; 36],
            ..good.clone()
        },
        Prompt {
            mark: vec![3; 9],
            ..good.clone()
        },
        Prompt {
            mark: vec![0; 8],
            ..good.clone()
        },
    ];
    for p in &bad {
        assert!(m.begin(&mut w, p, 10).is_err(), "{p:?}");
    }
    let other = model(&Shape { d: 64, ..SHAPE }, 7);
    assert!(other.begin(&mut w, &good, 10).is_err());
}

#[test]
fn test_open_rejects_broken_files() {
    let bytes = model_bytes(&SHAPE, 1);
    let open = |b: Vec<u8>| Model::from_vec(b).err().map(|e| e.to_string());
    assert_eq!(open(bytes.clone()), None);
    assert!(
        open(bytes[..bytes.len() - 1].to_vec())
            .unwrap()
            .contains("size")
    );
    assert!(
        open([bytes.clone(), vec![0]].concat())
            .unwrap()
            .contains("size")
    );
    assert!(open(bytes[..20].to_vec()).is_some());
    let patched = |at: usize, v: u32| {
        let mut b = bytes.clone();
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        open(b)
    };
    assert!(patched(0, 0).unwrap().contains("not a jamo model"));
    assert!(
        patched(4, VERSION + 1)
            .unwrap()
            .contains("jamo model build")
    );
    // d が 32 の倍数でない、head で割れない、n-gram 表が 1 行
    for (field, v) in [(1, 33), (3, 5), (7, 1)] {
        assert!(
            patched(8 + 4 * field, v).unwrap().contains("shape"),
            "field {field}"
        );
    }
    // 4 GiB を超える形は、大きさの計算が溢れる前に断る
    assert!(patched(8 + 4 * 7, 1 << 26).is_some());
    // 文字表: 特殊トークンの位置に文字、文字の位置に 0、同じ文字が 2 回、文字でない値
    for (entry, v) in [(0, 'あ' as u32), (6, 0), (7, 'あ' as u32), (8, 0xD800)] {
        assert!(
            patched(HEADER_LEN + 4 * entry, v).is_some(),
            "entry {entry}"
        );
    }
}

#[test]
fn test_build_rejects_inputs_that_do_not_match() {
    let (w, v) = (weights(&SHAPE, 1), vocab(SHAPE.vocab));
    let try_build = |weights: &[u8], vocab: &[String]| {
        build(BuildInput {
            weights,
            vocab,
            ctx_chars: 5,
        })
        .err()
        .map(|e| e.to_string())
    };
    assert_eq!(try_build(&w, &v), None);
    assert!(try_build(&w[..w.len() - 4], &v).unwrap().contains("size"));
    assert!(try_build(&w[4..], &v).unwrap().contains("export.py"));
    assert!(try_build(&w, &v[1..]).unwrap().contains("vocabulary"));
    let mut two = v.clone();
    two[10] = "ab".into();
    assert!(try_build(&w, &two).unwrap().contains("entry 10"));
    let mut twice = v.clone();
    twice[11] = twice[10].clone();
    assert!(try_build(&w, &twice).unwrap().contains("entry 11"));
}

#[test]
fn test_broken_weights_do_not_panic() {
    // 重みが全て -128 や NaN になっていても、答えが壊れるだけで止まらない
    let good = model_bytes(&SHAPE, 1);
    let l = Layout::of(&SHAPE);
    for fill in [0x80u8, 0xFF] {
        let mut b = good.clone();
        b[l.pos..].fill(fill);
        let m = Model::from_vec(b).unwrap();
        let mut w = Work::new(&m);
        let out = m
            .generate(&mut w, &random_prompt(&SHAPE, 12, 3), 5)
            .unwrap();
        assert!(out.len() <= 5);
    }
}

// --- 変換への組み込み (Converter) ---

/// 特殊トークンと `chars` だけを文字表に持つモデル
fn converter(chars: &str) -> Converter {
    let mut vocab: Vec<String> = ["<pad>", "<eos>", "<ctx>", "<in>", "<out>", "<unk>"]
        .map(String::from)
        .to_vec();
    vocab.extend(chars.chars().map(String::from));
    let s = Shape {
        vocab: vocab.len(),
        ..SHAPE
    };
    let bytes = build(BuildInput {
        weights: &weights(&s, 3),
        vocab: &vocab,
        ctx_chars: s.ctx_chars,
    })
    .unwrap();
    Converter::new(Model::from_vec(bytes).unwrap())
}

fn sentence_dict() -> crate::dict::HashMapDict {
    use crate::dict::{HashMapDict, POS_CONTENT, POS_FUNCTION};
    let mut dict = HashMapDict::new();
    dict.add("きょう", "今日", 0, 0, -3000, POS_CONTENT);
    dict.add("きょう", "京", 0, 0, -2000, POS_CONTENT);
    dict.add("は", "は", 1, 1, -3000, POS_FUNCTION);
    dict.add("てんき", "天気", 0, 0, -5000, POS_CONTENT);
    dict
}

#[test]
fn test_converter_prompt_has_the_form_used_in_training() {
    use crate::viterbi::SimpleConnectionCost;
    let c = converter("あいうえおかキョウハテン今日京は天気");
    let dict = sentence_dict();
    let (p, max_new) = c
        .prompt(
            "あいうえおか",
            "きょうはてんき",
            &dict,
            &SimpleConnectionCost,
        )
        .unwrap();
    let ids = |s: &str| -> Vec<u16> { s.chars().map(|ch| c.model().id(ch)).collect() };
    // 左文脈は末尾の 5 文字 (ctx_chars)、読みはカタカナ
    let mut expected = vec![CTX];
    expected.extend(ids("いうえおか"));
    expected.push(IN);
    expected.extend(ids("キョウハテンキ"));
    expected.push(OUT);
    assert_eq!(p.ids, expected);
    assert_eq!(max_new, 7 + 8);
    // 読みの位置に、変換の文節 (きょうは | てんき) と、その候補を重ねる
    assert_eq!(p.mark[7..14], [1, 2, 2, 2, 1, 2, 2]);
    let rank = |r: usize| -> Vec<u16> { (7..14).map(|t| p.cand[t * 4 + r]).collect() };
    assert_eq!(rank(0), ids("今今日は天天気"));
    assert_eq!(rank(1)[..4], ids("京京はは"));
    // 読みの外には何も重ねない
    assert!(p.cand[..7 * 4].iter().all(|&v| v == 0));
    assert!(p.mark[..7].iter().all(|&v| v == 0));
}

#[test]
fn test_converter_skips_one_clause_without_left_context() {
    use crate::viterbi::SimpleConnectionCost;
    let c = converter("キョウハテン今日京は天気");
    let dict = sentence_dict();
    assert!(
        c.prompt("", "きょうは", &dict, &SimpleConnectionCost)
            .is_none()
    );
    assert!(
        c.prompt("は", "きょうは", &dict, &SimpleConnectionCost)
            .is_some()
    );
    assert!(
        c.prompt("", "きょうはてんき", &dict, &SimpleConnectionCost)
            .is_some()
    );
}

#[test]
fn test_converter_keeps_room_for_the_output() {
    use crate::viterbi::SimpleConnectionCost;
    let c = converter("キョウハテン今日京は天気");
    let dict = sentence_dict();
    let prompt = |n: usize| {
        let kana: String = "きょうはてんき".chars().cycle().take(n).collect();
        c.prompt("はははははは", &kana, &dict, &SimpleConnectionCost)
    };
    // 位置は 128。読み 56 文字と出力 64 文字のほかに、左文脈は 4 文字しか入らない
    assert_eq!(prompt(56).unwrap().0.ids.len(), 1 + 4 + 1 + 56 + 1);
    // 読み 58 文字なら左文脈なし
    assert_eq!(prompt(58).unwrap().0.ids.len(), 1 + 1 + 58 + 1);
    // それより長い読みには使わない
    assert!(prompt(59).is_none());
}

#[test]
fn test_generation_tells_whether_it_ended() {
    // 上限より前に、1 個以上出して終わるモデルとプロンプトを探す
    let (m, p, len) = (0..8)
        .flat_map(|model_seed| (0..12).map(move |seed| (model_seed, seed)))
        .find_map(|(model_seed, seed)| {
            let m = model(&SHAPE, model_seed);
            let p = random_prompt(&SHAPE, 9, seed);
            let len = m.generate(&mut Work::new(&m), &p, 100).unwrap().len();
            (0 < len && len < 100).then_some((m, p, len))
        })
        .unwrap();
    let mut w = Work::new(&m);
    let mut g = m.begin(&mut w, &p, 100).unwrap();
    assert_eq!(g.by_ref().count(), len);
    assert!(g.finished());
    // 同じ個数で打ち切ると、終わったかどうかは分からない
    let mut g = m.begin(&mut w, &p, len).unwrap();
    assert_eq!(g.by_ref().count(), len);
    assert!(!g.finished());
}

#[test]
fn test_converter_output_covers_the_reading() {
    use crate::viterbi::SimpleConnectionCost;
    // 重みは乱数なので出力に意味は無い。使えない出力は None、使える出力は読み全体に当たる
    let mut c = converter("キョウハテン今日京は天気");
    let dict = sentence_dict();
    for kana in ["きょうはてんき", "てんきはきょう", "きょうはきょうはてんき"]
    {
        if let Some(a) = c.convert("は", kana, &dict, &SimpleConnectionCost) {
            assert_eq!(a.boundaries().last(), Some(&kana.len()));
            assert!(!a.text().is_empty());
        }
    }
}
