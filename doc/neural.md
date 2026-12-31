# 候補を入力に取る小型変換モデル (試作)

jamo の文節候補を入力に足した、文字単位の小さな変換モデルを学習して測った結果と、その作り方。

- jamo の変換は、まだこのモデルを使わない。推論は jamo-core の `neural` モジュール (8 bit の実行。`jamo model` コマンドで動かす) と、評価用の C プログラム (`scripts/neural/infer.c` と、8 bit の実行を ARM 向けに速くした `infer_neon.c`) にある。
- 学習済みの重みは配らない。理由は「[学習データのライセンス](#学習データのライセンス)」にある。`scripts/neural/` のスクリプトで同じものを作れる。

## 結果

| | パラメータ数 | AJIMEE-Bench (200 問) | IME-bench v1 (1000 問) |
|---|---:|---:|---:|
| jamo 単体 (各文節の第 1 候補) | - | 101 | 670 |
| 候補入力 | 3,488,064 | 129 | 778 |
| 候補入力 + n-gram 表 | 11,882,816 | **136** | **802** |

モデルの行は `infer.c` の f32 実行 (1 スレッド、貪欲に 1 文字ずつ生成) の正解数。PyTorch の出力とは 1200 問のうち 1199 問 (n-gram 表あり) と 1198 問 (なし) で一致する。

全部の行列と表を 8 bit にした実行 (`infer.c` の `i8`) では次のとおり (AJIMEE / IME-bench)。8 bit の正解数は浮動小数の丸め順で数問動くので、ビルドごとに書く。f32 はどのビルドでも上の表と同じ。大きさは 1 パラメータを 1 バイトとした値。

| | clang、gcc の `-O3` | clang `-O3 -ffast-math` | gcc `-O3 -ffast-math` | 大きさ |
|---|---:|---:|---:|---:|
| 候補入力 | 129 / 778 | 129 / 780 | 129 / 779 | 約 3.5 MB |
| 候補入力 + n-gram 表 | 135 / 798 | 136 / 796 | 135 / 798 | 約 12 MB |

`infer_neon.c` は同じ 8 bit の計算を、内積命令 (SDOT) の無い ARM (Cortex-A7 など) 向けに速くしたもの。重みを 4 行ずつ 32 列ごとに交互に並べ、プロンプトを層ごとにまとめて通し、丸めと exp と GELU を C ライブラリを呼ばずに計算する。丸めと exp と GELU の計算のしかたが `infer.c` と違うので、出力が数問変わる。n-gram 表ありのモデルで 134〜135 / 797〜799 (x86-64 の上の表と同じ 3 通りのビルド、Cortex-A7 向けのビルド、Apple M4)。`-DREF_MATH` を付けて丸めと exp と GELU を `infer.c` と同じ計算にすると、出力は 1200 問すべて `infer.c` の `i8` と一致する (どちらも `-O2`、x86-64 と Apple M4)。

IME-bench v1 の層ごとの正解数 (f32):

| 層 (問題数) | jamo 単体 | 候補入力 + n-gram 表 |
|---|---:|---:|
| business (100) | 68 | 78 |
| long_context (200) | 107 | 149 |
| numeric_units (100) | 49 | 85 |
| orthography (100) | 72 | 83 |
| proper_noun (100) | 77 | 78 |
| smartphone_short (200) | 149 | 155 |
| spoken (100) | 83 | 95 |
| tech_web (100) | 65 | 79 |

n-gram 表の効果は、表の有無だけを変えた 2 本の学習で比べた。150M トークンの時点で 112 / 732 (なし) と 111 / 756 (あり)、続けて 450M トークン学習した時点で 129 / 778 と 127 / 803。表があると IME-bench が 24〜25 問多く、AJIMEE は 1〜2 問少ない。

### 計算量と速さ

1 変換あたりの積和は平均 142.5M 回 (プロンプト 34.7 トークン、生成 17.6 トークン、2 つのベンチマーク 1200 問の平均)。1 トークンあたりでは本体が約 2.2M 回、生成する 1 文字ごとの出力表が約 1.07M 回。

大きさは、DM250 (Cortex-A7、408 MHz、1 スレッド) で 1 変換を 0.5 秒に収めることを目標に決めた。実機では測っていない。代わりに、Cortex-A7 向けにビルドした 8 bit の実行を `qemu-arm` で動かし、1200 問で実行した命令を QEMU のプラグインで数えた (モデルの読み込みの分は引いた)。時間は Apple M4 の 1 スレッドで測った。

| | Cortex-A7 向けビルドの命令数 (1 変換の平均) | Apple M4 での 1 変換の時間 (中央値 / 90% 点 / 最大) |
|---|---:|---:|
| `infer.c` の `i8` | 180.0M | 4.6 / 10.2 / 20.8 ms |
| `infer_neon.c` (SDOT を使わない) | 53.2M | 1.9 / 4.4 / 9.6 ms |
| `infer_neon.c` (SDOT を使う) | - | 1.5 / 3.6 / 8.0 ms |
| jamo-core (`neon` feature) | 73.8M | - |

408 MHz の 0.5 秒は 204M サイクル。平均の命令数がこれに収まるのは、1 命令あたりのサイクル数が `infer_neon.c` で 3.8 以下、jamo-core で 2.7 以下、`infer.c` で 1.1 以下のとき。Cortex-A7 で 1 命令に実際に何サイクルかかるか (キャッシュミスの待ちを含む) は、実機で測らないと分からない。長い入力は平均の数倍かかる (M4 の 90% 点と最大)。

Cortex-A7 向けのビルドは `zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -O3 -ffast-math -static` (zig 0.17.1)、M4 は `cc -O3 -ffast-math` (Apple clang 21.0.0)。M4 で SDOT を使わない行は `-DNO_SDOT` を付けた。

### jamo-core の推論

`jamo-core/src/neural/` は、`infer_neon.c` と同じ 8 bit の計算を Rust で持つ。`jamo model build` が `export.py` の重みからモデルファイルを作り、`jamo model run` がプロンプトを通す。モデルファイルは 8 bit の重みを推論で読む並びのまま持ち (配置は `jamo-core/src/neural/format.rs`)、n-gram 表ありで 13.2 MB、なしで 3.8 MB。

| | AJIMEE-Bench (200 問) | IME-bench v1 (1000 問) |
|---|---:|---:|
| 候補入力 | 129 | 781 |
| 候補入力 + n-gram 表 | 135 | 797 |

- 出力は CPU やコンパイラによらない。浮動小数の演算の順序をコードで決め、exp と GELU を四則演算だけで計算する (C ライブラリの exp と erf は実装ごとに最後の桁が違う)。壊れた重みで計算の途中に NaN が出たときは別で、NaN のビットの並びが CPU ごとに違うので出力も変わりうる。
- C ランナーの既定のビルドとは、exp と GELU と f32 の内積の足し順が違うので数問ずれる。n-gram 表ありのモデルで、`infer_neon.c` (gcc `-O3`、x86-64) と 1200 問のうち 1197 問が同じ出力。
- `infer_neon.c` を `-DJAMO_MATH` でビルドすると、この 3 つを jamo-core と同じ式で計算する。その出力は `jamo model run` と 1200 問すべて一致する (gcc と clang の `-O2 -ffp-contract=off`、x86-64。n-gram 表なしのモデルも同じ)。
- x86-64 で 1200 問に実行した命令は 196.6G (1 変換の平均 164M)。同じ機械の `infer_neon.c` (gcc `-O3`) は 207.6G。
- 32 bit ARM (NEON) では、8 bit の内積と、注意の f32 の内積と重みつきの和に、手で書いた命令列を使う (`jamo-core/src/neural/kernel_arm.rs`)。コンパイラは 32 bit ARM でこれらをベクトル命令にしない。cargo の `neon` feature で選び、NEON を持つ CPU 向けにビルドする。

  ```bash
  RUSTFLAGS="-C target-cpu=cortex-a7" cargo build --release -p jamo-cli --features jamo-core/neon --target armv7-unknown-linux-musleabihf
  ```

- Cortex-A7 向けのビルドを `qemu-arm` で動かして数えた命令は、1200 問の 1 変換の平均で 73.8M (`infer_neon.c` は 53.2M)。IME-bench の同じ 100 問では、`neon` なしが 1 変換 407M、`neon` ありが 50M、`infer_neon.c` が 40M。出力は x86-64 のビルドと 1200 問すべて一致する。
- `infer_neon.c` との差は f32 のまま 1 要素ずつ計算している部分 (8 bit への丸め、GELU、正規化、行列積の後の倍率と bias)。`infer_neon.c` はここも NEON で計算する。
- NEON の f32 の演算は、絶対値が 2^-126 (約 1.2e-38) より小さい数を 0 として扱う。そういう数が結果を左右する重みでは、`neon` のビルドの出力がほかのビルドと変わりうる。

### 確かめていないこと

- 実機での速さ。上の命令数は QEMU の上で数えたもので、時間ではない。
- 学習は条件ごとに 1 回だけで、seed を変えた繰り返しは無い。数問の差が再現するかは分からない。
- 同じ大きさで候補を入力しないモデルとの比較。
- 2 つのベンチマークは学習中の採点に繰り返し使った。どちらにも無い文での確認はしていない。
- モデルが学習文をそのまま出すことがあるか。

## モデル

decoder だけの transformer (d=192、5 層、4 head、pre-norm、出力表は文字表と共有、位置は絶対位置で 272 まで)。文字表は 5,557 字。

入力は `<ctx> 左文脈 <in> 読み <out>` で、左文脈は直前の 40 文字まで。`<out>` の後ろに変換結果を 1 文字ずつ書き、`<eos>` で終わる。学習で損失を取るのは `<out>` より後ろだけ。

読みの各文字には、次の 2 つを足す。

- **jamo の候補**: その文字が属する文節の上位 4 候補から、文節の中の位置に比例した位置の 1 文字ずつ。候補の文字は入力と同じ文字表から引き、順位ごとの d×d 行列を通して足す。文節の先頭か内側かの印も足す。増える計算は読み 1 文字あたり 4·d² 回の積和。
- **ハッシュ n-gram 表** (262,144 行 × 32 次元): その位置で終わる 2 文字組と 3 文字組、プロンプトの中ではその位置から始まる 2 文字組と 3 文字組の行を足し合わせ、32→d の行列を通して足す。

定義は `scripts/neural/model.py` にある。

## 作り方

学習は Apple M4 (MPS、PyTorch 2.16.0) で合計約 4.8 時間かかった。

### 用意するもの

- `jamo-cli` と mozc 辞書 ([README の「辞書」](../README.md#辞書-mozc-dictionary_oss-推奨) の手順で `target/release/jamo-cli` と `data/mozc.dict` を作る)。候補は辞書の版で変わる。上の結果は 2026-08-18 に取得した mozc master の辞書で測った。
- Python 3 と `numpy`、`torch`。
- [AJIMEE-Bench](https://github.com/ensan-hcl/AJIMEE-Bench) の `JWTD_v2/v1/evaluation_items.json` (下では `$AJ`)。上の結果は commit `401666c` のもの。
- [IME-bench v1](https://github.com/so-5699/japanese-kanakanji-benchmark) の `data/ime-bench-v1-1000.jsonl` (下では `$IB`)。上の結果は commit `cf90727` のもの。

以下はリポジトリのルートで実行する。作業フォルダはどこでもよく、ここでは `work/` とする。

```bash
N=scripts/neural
AJ=<evaluation_items.json のパス>
IB=<ime-bench-v1-1000.jsonl のパス>
```

### 1. 学習文を取る

[zenz-v2.5-dataset](https://huggingface.co/datasets/Miwa-Keita/zenz-v2.5-dataset) の 2 つのファイルから、128 MiB の範囲を 8 つずつ取る (計 2 GiB)。

```bash
$N/fetch_corpus.sh work/corpus
```

### 2. ベンチマークと重なる文を除く準備

```bash
python3 $N/bench_guard.py $AJ $IB work/guard.json
```

学習文のうち、ベンチマークの答えと同じ行と、答えや左文脈と 12 文字続けて重なる行を落とすための一覧ができる。上の結果では、[Capitata](https://github.com/Capitata-dev/ime-benchmark-system) の c3 の 5 セットの文も追加の引数で渡して除いた。

### 3. 学習用の配列にする

文字表は Wikipedia の 8 片で 10 回以上出た文字にする。学習は先頭 4 片の `sub` で始め、全 16 片の `full` で続ける。

```bash
C=work/corpus
python3 $N/prep_data.py work/guard.json work/vocab 10 $C/wiki?.jsonl
python3 $N/prep_data.py work/guard.json work/sub vocab=work/vocab/vocab.json $C/wiki[01].jsonl $C/web[01].jsonl
python3 $N/prep_data.py work/guard.json work/full vocab=work/vocab/vocab.json $C/wiki[01].jsonl $C/web[01].jsonl $C/wiki[2-7].jsonl $C/web[2-7].jsonl
```

`sub` は 2,465,331 例、`full` は 9,863,696 例になった。

### 4. jamo の候補を付ける

```bash
for d in work/sub work/full; do
    python3 $N/jamo_candidates.py target/release/jamo-cli data/mozc.dict 5 < $d/readings.txt | gzip > $d/candidates.jsonl.gz
    python3 $N/pack_candidates.py $d
done
python3 $N/bench_candidates.py target/release/jamo-cli data/mozc.dict $AJ $IB work/bench-candidates.json
python3 $N/score.py jamo work/bench-candidates.json $AJ $IB
```

`5` は同時に動かす `jamo-cli` の数。`full` では 89.7% の行に候補が付いた。残りは読みに ASCII の記号があるなどで jamo の文節が読みに戻らない行で、候補なしで学習する。最後の行は jamo 単体の正解数 (101 と 670) を出す。

### 5. 学習する

3 回に分け、前の回の重みから続ける。

```bash
train() {
    python3 $N/train.py --d 192 --layers 5 --ngram 262144 --ajimee $AJ --imebench $IB --bench-candidates work/bench-candidates.json "$@"
}
train --data work/sub  --out work/run1 --lr 1e-3 --total-tokens 150e6 --evals 6 --seed 1
train --data work/full --out work/run2 --lr 6e-4 --total-tokens 450e6 --evals 9 --seed 3 --init work/run1/model.pt
train --data work/full --out work/run3 --lr 3e-4 --total-tokens 450e6 --evals 9 --seed 4 --init work/run2/model.pt
```

各回は `--evals` 回、2 つのベンチマークを解いて `log.jsonl` に 1 行足し、`model.pt` を保存する。n-gram 表なしのモデルは `--ngram 262144` を外し、最初の 2 回だけ学習したもの。

手順を小さく試すには、`train` の各行の後ろに `--d 64 --layers 2 --ngram 4096 --total-tokens 1e6 --batch-tokens 4000 --evals 1 --device cpu` を足す (後ろの指定が勝つ)。`export.py` にも同じ `--d`、`--layers`、`--ngram` を渡し、`--outputs` を `work/run3/outputs-1M.json` にする。

### 6. C で動かして確かめる

```bash
python3 $N/export.py --d 192 --layers 5 --ngram 262144 --ajimee $AJ --imebench $IB --bench-candidates work/bench-candidates.json \
    --model work/run3/model.pt --data work/full --outputs work/run3/outputs-450M.json \
    --out-model work/model.bin --out-bench work/bench.bin
cc -O3 -o work/infer $N/infer.c -lm
for mode in f32 i8; do
    work/infer work/model.bin work/bench.bin work/ids.bin $mode
    python3 $N/score.py ids work/full/vocab.json work/ids.bin $AJ $IB
done
cc -O3 -o work/infer_neon $N/infer_neon.c -lm
work/infer_neon selftest
work/infer_neon work/model.bin work/bench.bin work/ids.bin
python3 $N/score.py ids work/full/vocab.json work/ids.bin $AJ $IB
```

`infer` は、PyTorch の出力と一致した問題数 (`same_as_reference`)、積和の総数 (`gmac`、単位は 10 億回)、プロンプト部分と生成部分の時間を JSON で出す。`infer_neon` は 8 bit だけを実行し、同じ形の JSON を出す。`selftest` は、整数の内積を 1 つずつ足した和と、丸めと exp と GELU を C ライブラリの値と比べる。NEON の無い CPU では同じ並べ方のまま NEON を使わない計算で動く。

### 7. jamo で動かす

```bash
target/release/jamo-cli model build work/model.bin work/full -o work/neural.model
target/release/jamo-cli model info work/neural.model
target/release/jamo-cli model run work/neural.model work/bench.bin work/ids.bin
python3 $N/score.py ids work/full/vocab.json work/ids.bin $AJ $IB
```

`model build` の 2 つ目の引数は、`vocab.json` と `meta.json` のあるフォルダ。`model run` は `infer_neon` と同じ形の JSON を出す (積和の数は出さない)。C ランナーと出力を突き合わせるには、次のビルドの出力と比べる。

```bash
cc -O2 -ffp-contract=off -DJAMO_MATH -o work/infer_jamo $N/infer_neon.c -lm
work/infer_jamo work/model.bin work/bench.bin work/ids-c.bin
cmp work/ids.bin work/ids-c.bin
```

## 学習データのライセンス

| もの | ライセンス |
|---|---|
| zenz-v2.5-dataset の `train_wikipedia.jsonl` (Wikipedia 日本語版) | CC BY-SA 4.0 |
| zenz-v2.5-dataset の `train_llm-jp-corpus-v3.jsonl` (llm-jp-corpus-v3 の Common Crawl 部分) | ODC-BY 1.0、Common Crawl 利用規約 |
| mozc 辞書 (候補の元) | [辞書](../README.md#辞書-mozc-dictionary_oss-推奨) を参照 |
| AJIMEE-Bench (評価だけ) | CC BY-SA 3.0 |
| IME-bench v1 (評価だけ) | CC BY 4.0 |

Web 部分の元のページは誰もライセンスしていない。ODC-BY が覆うのはデータベースとしての権利だけ。

学習データの条件 (CC BY-SA の継承、ODC-BY の表示) が学習済みの重みの配布に及ぶかどうかは決着していない。そのため重みは配らず、作り方だけを置く。作った重みを配る人は、これらの条件を自分で確かめること。
