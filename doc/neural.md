# 候補を入力に取る小型変換モデル (試作)

jamo の文節候補を入力に足した、文字単位の小さな変換モデルを学習して測った結果と、その作り方。

- モデルファイルを渡すと、jamo の変換はモデルの出力を各文節の第 1 候補にする (「[変換への組み込み](#変換への組み込み)」)。モデルファイルが無ければ、変換は今までどおり動く。fcitx5 のアドオンは、まだモデルを読まない。
- 推論は jamo-core の `neural` モジュール (8 bit の実行。`jamo model` コマンドで動かす) と、評価用の C プログラム (`scripts/neural/infer.c` と、8 bit の実行を ARM 向けに速くした `infer_neon.c`) にある。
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

1 変換あたりの積和は平均 142.5M 回 (プロンプト 34.7 トークン、生成 17.6 トークン、2 つのベンチマーク 1200 問の平均)。1 トークンあたりでは本体が約 2.2M 回、生成する 1 文字ごとの出力表が約 1.07M 回。jamo-core は、最後の層でプロンプトの最後以外の位置を key と value だけにするので、平均 130.1M 回 (C ランナーは全ての位置を最後の層の終わりまで計算する)。

大きさは、DM250 (Cortex-A7、408 MHz、1 スレッド) で 1 変換を 0.5 秒に収めることを目標に決めた。決めるときは実機で測らず、Cortex-A7 向けにビルドした 8 bit の実行を `qemu-arm` で動かし、1200 問で実行した命令を QEMU のプラグインで数えた (モデルの読み込みの分は引いた)。時間は Apple M4 の 1 スレッドで測った。

| | Cortex-A7 向けビルドの命令数 (1 変換の平均) | Apple M4 での 1 変換の時間 (中央値 / 90% 点 / 最大) |
|---|---:|---:|
| `infer.c` の `i8` | 180.0M | 4.6 / 10.2 / 20.8 ms |
| `infer_neon.c` (SDOT を使わない) | 53.2M | 1.9 / 4.4 / 9.6 ms |
| `infer_neon.c` (SDOT を使う) | - | 1.5 / 3.6 / 8.0 ms |
| jamo-core (`neon` feature) | 45.8M | - |

408 MHz の 0.5 秒は 204M サイクル。平均の命令数がこれに収まるのは、1 命令あたりのサイクル数が jamo-core で 4.4 以下、`infer_neon.c` で 3.8 以下、`infer.c` で 1.1 以下のとき。実機で測ると、jamo-core は 1 命令あたり約 3 サイクルで、平均は収まり、長い入力は収まらない (下の「実機での時間」)。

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
- 最後の層の出力を使うのは、プロンプトの最後の位置と、生成する位置だけ。プロンプトのほかの位置は、最後の層では key と value (後の位置の注意が読む) だけを計算する。出力は変わらない。
- x86-64 で 1200 問に実行した命令は 176.5G (1 変換の平均 147M)。同じ機械の `infer_neon.c` (gcc `-O3`) は 207.6G。
- 32 bit ARM (NEON) では、ベクトルの計算に手で書いた命令列を使う (`jamo-core/src/neural/kernel_arm.rs`)。行列の積 (8 bit の内積、倍率、bias)、8 bit への丸め、正規化の掛け算と足し算、GELU、出力の最大値探し、注意の内積と exp と重みつきの和がそれにあたる。注意の内積と重みつきの和は、1 つの head が見る全ての位置を 1 回の呼び出しで通す。コンパイラは 32 bit ARM でこれらをベクトル命令にしない。cargo の `neon` feature で選び、NEON を持つ CPU 向けにビルドする。ほかの CPU は同じ名前の関数を `kernel_plain.rs` から使う。

  ```bash
  RUSTFLAGS="-C target-cpu=cortex-a7" cargo build --release -p jamo-cli --features jamo-core/neon --target armv7-unknown-linux-musleabihf
  ```

- Cortex-A7 向けのビルドを `qemu-arm` で動かして数えた命令は、1200 問の 1 変換の平均で 45.8M (`infer_neon.c` は 53.2M)。IME-bench の同じ 100 問では、`neon` なしが 1 変換 368M、`neon` ありが 32M、`infer_neon.c` が 40M。出力は x86-64 のビルドと 1200 問すべて一致する。
- 行列の積の命令列は、3 かたまり (384 バイト) 先の重みを先読みする (`pld`)。生成は 1 トークンごとに全ての重み (約 3.3 MB) を端から端まで読むので、読む重みはキャッシュに載っていない。先読みの命令のぶん命令数は増えるが、Cortex-A7 の実機では時間が減る。
- 1 要素ずつの計算で残っているのは、正規化の平均と分散の和と注意の重みの和 (先頭から順に足すと決めてあるので、並べて足せない)、注意の重みの倍率と最大値探しと割り算。
- NEON の f32 の演算は、絶対値が 2^-126 (約 1.2e-38) より小さい数を 0 として扱う。そういう数が結果を左右する重みでは、`neon` のビルドの出力がほかのビルドと変わりうる。

### 変換への組み込み

`Session::convert` に「読み全体の変換結果を出す関数」を渡すと、その出力を各文節の第 1 候補にする。C API では、`jamo_engine_load_model` でモデルファイルを読んだエンジンの `jamo_session_convert` がモデルを使う。CLI は `jamo convert` と `jamo candidates` に `--model FILE` と `--context TEXT` (左文脈) を付ける。

- プロンプトは学習のときと同じ形にする。読みはカタカナ、候補は jamo の変換の文節ごとの上位 4 件、左文脈はセッションが確定してきた文字列の末尾で、入力を捨てても (`reset`) 残る。カーソルの前の文字列を知っているホストは、それで左文脈を置き換える。知らないホストは、カーソルの前が変わったときに空にする (`Session::set_left_context`、`jamo_session_set_left_context`)。
- モデルは読み全体を 1 本の文字列で返すので、辞書を使って読みに位置合わせする (`jamo-core/src/neural/align.rs`)。読みと出力を同時に端まで読む道のうち、辞書の語とかなのままの文字で説明できない部分が最も少ないものを選び、その道の上の語だけのラティスを変換と同じコストで解く。説明できない部分 (数字、英字、辞書に無い語) は、それぞれ 1 語として扱う。出力の数字の並びと英字の並びの途中では切らない。
- 文節の分け方は、位置合わせで決まった語の並びから、変換と同じ規則で決める。各文節の候補は、その文節分けでの jamo の候補の先頭に、モデルの出力の該当部分を置いたもの。学習済みの表層があれば、さらにその前に置く。
- 文節を伸縮したあとや、前の文節だけを確定したあとも、両端がモデルの出力の語の切れ目に合う文節には、モデルの出力が先頭に来る。
- 次のときはモデルを使わず、今までどおりの変換になる。
    - 左文脈が無く、読みが 1 文節だけのとき。単語だけを打つと、モデルは「とみ」をかなのままに、「きょう」を「京」にする。
    - 読みが長く、プロンプトと出力がモデルの位置の数 (272) に収まらないとき。
    - 出力が終わらない、文字表に無い文字を含む、読みの一部を書き落としている (1 語の読みが出力 1 文字あたり 8 文字を超える) とき。

2 つのベンチマークを IME と同じ経路で変換して採点した (`scripts/neural/bench_session.py`。問題ごとに左文脈を渡して `jamo candidates --model` を呼び、各文節の第 1 候補をつなぐ)。n-gram 表ありのモデルで、AJIMEE-Bench が 135、IME-bench v1 が 796 (モデルの出力をそのまま採点すると 135 と 797)。

| 1200 問の内訳 | 問題数 |
|---|---:|
| 第 1 候補をつなぐとモデルの出力と同じ | 1196 |
| 読みの一部を書き落とした出力を使わなかった | 2 |
| 文字表に無い文字を含む出力を使わなかった | 1 |
| 左文脈の無い 1 文節で、jamo の変換がモデルの出力と違った | 1 |

- 位置合わせまで進んだのは 1193 問 (残りは、左文脈の無い 1 文節の 6 問と、文字表に無い文字の 1 問)。辞書の語とかなだけで説明できたのが 1029 問、説明できない語があったのが 164 問 (「10」「API」「Google」など 180 語)。語をつないだ結果が出力と合わず、全体を 1 文節にしたのが 1 問。
- 文節の切れ目が jamo 単体の変換と同じだったのは 1075 問。
- Cortex-A7 向けのビルドで、1200 問を 1 問ずつ別のプロセスで `jamo candidates --model` に通して `qemu-arm` で数えた命令は、1 問の平均で 62.4M (中央値 51.4M、90% 点 109.8M、最大 237.4M)。モデルなしの同じコマンドは平均 5.2M。平均の内訳は、モデルの推論 (モデルファイルを開く分を含む) が 50.3M、位置合わせが 0.7M、残り (起動、辞書引き、変換、文字表の索引作り) が 11.4M。
- fcitx5 のアドオンは、辞書と同じ場所にある、辞書と同じ名前で拡張子が `.model` のファイルを読む (`mozc.dict` なら `mozc.model`)。モデルは、学習のときに候補を出した辞書と組で使う。左文脈は、アプリがカーソルの前の文字列を教えるとき (周辺テキスト) はその文字列。教えないアプリでは確定してきた文字列で、キーをアプリへ渡したとき (カーソル移動、削除、改行、合成を始めない文字)、アプリが入力のやり直しを求めたとき、入力メソッドを切り替えたとき、フォーカスが移ったときに空にする。
- 学習は、利用者が候補を選び直して確定した文節だけを記録する。モデルの出力をそのまま確定しても学習には入らず、次に同じ読みを変換するときもモデルが左文脈を見て決める。選び直した読みは、次から学習済みの表層がモデルの出力より前に出る (左文脈が違っても同じ)。

IME では、文をまるごと打ってから変換するとは限らない。数文節ずつ打って、変換して、確定する打ち方でも 2 つのベンチマークを解いた (`scripts/neural/bench_chunked.py`)。読みを、上の変換でできた文節の切れ目で n 文節ごとに切り、順に変換する。左文脈は、問題の左文脈に、それまでの変換の第 1 候補をつないだもの (変換結果を全てそのまま確定したときの画面)。最後に全体をつないで採点する。

| 何文節ずつ変換するか | AJIMEE-Bench (モデルあり) | IME-bench v1 (モデルあり) | AJIMEE-Bench (モデルなし) | IME-bench v1 (モデルなし) |
|---|---:|---:|---:|---:|
| 1 | 106 | 728 | 75 | 612 |
| 2 | 121 | 771 | 92 | 654 |
| 3 | 122 | 788 | 95 | 659 |
| 全部 (上の結果と同じ) | 135 | 796 | 101 | 670 |

- 短く切るほど、モデルありもモデルなしも下がる。どの切り方でも、モデルありがモデルなしより上。
- 切る位置は、モデルを使った変換の文節の切れ目で、モデルなしの測定でも同じ位置で切る。人が実際に切る位置とは違う。
- 前の変換が間違っていても、直さずに次へ進む。間違った変換結果も、次の変換の左文脈に入る。

### 実機での時間

DM250 (Cortex-A7 が 4 コア、408 MHz) の実機で、Cortex-A7 向けの `neon` ビルドの `jamo-cli` を動かして測った。使うのは 1 スレッド。辞書は mozc 辞書、モデルは n-gram 表ありの 13.2 MB。出力は x86-64 のビルドと 1200 問すべて一致した。

1 問を 1 プロセスで `jamo candidates --model` に通した時間 (秒)。プロセスの前後で `/proc/uptime` (10 ms 刻み) を読み、辞書とモデルを開いて 1 文字を変換するだけの実行 (0.08 秒) を引いた。

| 読みの長さ | 問題数 | 平均 | 中央値 | 90% 点 | 最大 | 0.5 秒を超えた問題 |
|---|---:|---:|---:|---:|---:|---:|
| 9 文字まで | 106 | 0.19 | 0.18 | 0.29 | 0.35 | 0 |
| 10〜19 文字 | 556 | 0.26 | 0.25 | 0.35 | 0.51 | 1 |
| 20〜29 文字 | 308 | 0.40 | 0.38 | 0.50 | 0.70 | 30 |
| 30〜39 文字 | 100 | 0.57 | 0.54 | 0.73 | 0.80 | 67 |
| 40〜49 文字 | 35 | 0.74 | 0.74 | 0.88 | 1.00 | 35 |
| 50〜59 文字 | 12 | 0.89 | 0.86 | 1.17 | 1.21 | 12 |
| 60 文字以上 | 83 | 1.16 | 1.12 | 1.37 | 1.71 | 83 |
| 全部 | 1200 | 0.40 | 0.32 | 0.75 | 1.71 | 228 |

- モデルなしの同じコマンドは、同じ引き方で平均 0.02 秒。
- 読みが 20 文字より短い 662 問は、1 問を除いて 0.5 秒に収まる。30〜39 文字は 3 分の 2 が、40 文字以上は全てが収まらない。時間には左文脈のぶんも入る (左文脈の 1 文字はプロンプトの 1 トークン)。

数文節ずつ変換する打ち方 (上の `bench_chunked.py` と同じ切り方) での、1 回の変換の時間 (秒)。1200 問から 6 問おきに取った 200 問の全ての変換を、上と同じ測り方で測った。

| 1 回に変換する文節 | 左文脈 | 変換の数 | 読みの平均 | 平均 | 中央値 | 90% 点 | 最大 | 0.5 秒を超えた変換 |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 2 | 問題のまま (平均 17 文字) | 605 | 7.5 文字 | 0.21 | 0.19 | 0.31 | 0.43 | 0 |
| 2 | 40 文字 | 605 | 7.5 文字 | 0.32 | 0.31 | 0.38 | 0.55 | 1 |
| 3 | 40 文字 | 433 | 10.5 文字 | 0.36 | 0.37 | 0.45 | 0.63 | 9 |

- 「40 文字」は、左文脈の前に別の文を足して、モデルが読む左文脈を上限の 40 文字にしたもの。長い文章の途中を打っている状態にあたる。
- 左文脈は変換のたびに計算し直す。プロンプトの 1 トークンは 4.7 ms (下) なので、40 文字の左文脈は 1 回の変換に 0.19 秒かかる。

`jamo model run` で測った、プロセスの中の推論だけの時間 (同じ 1200 問)。

| | 時間 |
|---|---:|
| プロンプトの 1 トークンあたり | 4.7 ms |
| 生成の 1 トークンあたり | 9.6 ms |
| 1 変換 (平均 / 中央値 / 90% 点 / 最大) | 331 / 258 / 630 / 1425 ms |

- 積和 1 回あたり約 1 サイクルかかる (1 変換の平均は 130.1M 回の積和で、135M サイクル)。`qemu-arm` で数えた命令数と比べると、1 命令あたり約 3 サイクル。
- 時間を決めているのは NEON の演算の遅さ。同じ命令を 8 個並べたループを実機で回すと、1 命令のサイクル数は次のとおりだった。

  | 命令 | サイクル |
  |---|---:|
  | 整数の足し算、積和、4 バイトの読み込み | 1 |
  | NEON の 64 bit の演算 (`veor d`、`vmul.i16 d`)、8 バイトの読み込み | 1 |
  | NEON の 128 bit の演算 (`vmull.s8`、`vmlal.s8`、`vmovl.s8`、`veor q`)、16 バイトの読み込み | 2 |
  | `vpadal.s16 q`、f32 の 128 bit の演算 (`vmul.f32 q`、`vmla.f32 q`、`vcvt.f32.s32 q`)、32 バイトの読み込み | 4 |
  | 前の結果を待って同じレジスタに足す演算の連なり (`vadd`、`vmlal`、`vpadal`、f32 の足し算) | 4〜5 |

- 行列の積の内側のループ (128 回の積和、29 命令) は、重みがキャッシュにあるとき 85 サイクル。上の表の値を足すと、読み込みが 20、掛け算が 32、32 bit への足し込みが 32。
- 命令数は時間の目安にならない。命令の種類で 1 命令のサイクル数が 4 倍違う。
- 同じ実行を同時にいくつ走らせても、1 つあたりの時間はほとんど伸びない。40 問で、1 つだけのとき 8.8 秒、2 つ同時で 8.9 秒、3 つ同時で 9.1 秒、4 つ同時で 9.7 秒。jamo-core の推論は 1 スレッドしか使わない。
- 1 問 1 プロセスの平均 (0.40 秒) は、プロセスの中の推論の平均 (0.33 秒) より 0.07 秒長い。うち 0.02 秒は jamo の変換 (モデルなしの時間)。残りの内訳は測っていない。
- 同じ実機の IME (jamo-core を組み込んで動き続けるアプリ) の中でも 4 回変換した。変換のキーを押してから候補が画面に出るまでは、読み 8 文字で 0.16 秒、12 文字で 0.23 秒、27 文字で 0.41 秒、41 文字で 0.64 秒 (左文脈なし、各 1 回)。うちキーの処理 (変換を含む) は 0.12 秒、0.19 秒、0.37 秒、0.56 秒。

### 確かめていないこと

- 実機の IME の中で打ったときの時間の分布。IME の中では 4 回しか測っていない。ほかの実機の時間は、CLI で 1 問ずつ測ったもの。
- 人が実際に打ったときの変換の当たり方。上の「数文節ずつ」は、ベンチマークの文を機械的に切ったもの。
- fcitx5 のアドオンの確認は、テスト用のフロントエンドでのもの。実際のアプリ (周辺テキストを教えるもの、教えないもの) では試していない。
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

`model build` の 2 つ目の引数は、`vocab.json` と `meta.json` のあるフォルダ。`model run` は `infer_neon` と同じ形の JSON を出す (積和の数は出さない。時間には合計 `sum` が付く)。C ランナーと出力を突き合わせるには、次のビルドの出力と比べる。

```bash
cc -O2 -ffp-contract=off -DJAMO_MATH -o work/infer_jamo $N/infer_neon.c -lm
work/infer_jamo work/model.bin work/bench.bin work/ids-c.bin
cmp work/ids.bin work/ids-c.bin
```

変換に使うには `--model` を付ける。`convert` は変換結果を、`candidates` は文節ごとの候補を出す。`--context` は左文脈。

```bash
target/release/jamo-cli convert --dict data/mozc.dict --model work/neural.model きょうははいしゃにいく
target/release/jamo-cli candidates --dict data/mozc.dict --model work/neural.model --context "子供と近所の" こうえんで
python3 $N/bench_session.py target/release/jamo-cli data/mozc.dict work/neural.model $AJ $IB work/bench-session.json
python3 $N/score.py jamo work/bench-session.json $AJ $IB
```

最後の 2 行は、2 つのベンチマークを IME と同じ経路で変換して採点する。

数文節ずつ変換する打ち方で採点するには、その出力 (文節の切れ目に使う) と、何文節ずつ切るかを渡す。モデルの位置に `-` を渡すと、モデルなしで測る。

```bash
python3 $N/bench_chunked.py target/release/jamo-cli data/mozc.dict work/neural.model $AJ $IB work/bench-session.json 2 work/bench-chunked.json
python3 $N/score.py jamo work/bench-chunked.json $AJ $IB
```

fcitx5 で使うには、辞書の隣に、辞書と同じ名前で置いて、fcitx5 を再起動する。

```bash
cp work/neural.model ~/.local/share/jamo/mozc.model
```

`data/mozc.model` に置くと、fcitx5 アドオンの E2E テスト (`ctest`) が、左文脈がモデルに渡ることも確かめる。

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
