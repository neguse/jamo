# 現在の状態

## バージョン

**0.2.0** (2026-08-19) — crates.io 未公開につき pre-1.0 の 0.x に整理。C API は第2世代 (セッション型)。辞書フォーマットは v4 (ゼロコピー、2026-12-31。文節境界ペナルティの表が必須で、v3 以前は読めないので `jamo dict build` で再構築)。

## イテレーション進捗

| Iter | 状態 | テーマ |
|------|------|--------|
| 0 | 完了 | 足場 |
| 1 | 完了 | 針金 (最薄E2E) |
| 2 | ほぼ完了 | 実データ |
| 3 | 完了 | 運用 |
| 4 | 完了 | 品質→1.0 |
| 5 | 進行中 | Windows IME |
| 8 | 進行中 | 変換精度・C API v2 (T130-T134 完了) |
| 9 | ほぼ完了 | 省メモリ辞書 (ゼロコピー v3): T140-T149 完了。.dict 83.5→19.3MB、peak RSS 152.6→17.9MB (ext4) / 9.5MB (tmpfs)。残: T150 cgroup 検証、T151 bit 符号化 |
| 10 | 完了 | 入力体験 (キー一打の手触り): T160-T165 完了。lite-dm2x の host ハーネス (`just test-ime`) と DM250 実機 (2026-08-25、keyin 注入 + screenshot) で検証済み |
| 11 | 完了 | Linux IME (fcitx5): T170 アドオン + E2E (CI は Arch コンテナ)、T171 Omarchy 実機導入 |
| 12 | 完了 | 本家 mozc との比較: T180 bench-engines.py (IPC で mozc_server を駆動)、T181 文節境界ペナルティ (boundary.def)、T182 記号の全角/半角候補、T183 文節伸縮で文節を増やす |
| 13 | 進行中 | 決まった文字列を IME で打つ: T190 逆変換 (`jamo-cli reading`)、T191 変換候補の確認 (`jamo-cli candidates`)、T192 文節の中の語の区切りが違う候補 |
| 14 | 完了 | 使い勝手 (初めて使う人が引っかかる所を無くす): T200-T212 完了。fcitx5 の E2E は fcitx5 のあるコンテナ (CI と同じ Arch) で検証 |
| 15 | 進行中 | ニューラル変換: T220 候補を入力に取る小型変換モデルの作り方と実測 (doc/neural.md)、T222 jamo-core の 8 bit 推論 (`jamo model`)、T223 / T226 / T230 / T231 32 bit ARM 向けの手書きの計算、T224 変換への組み込み (モデルファイルを渡したときだけ使う)、T232 実機での時間の実測 (平均 0.40 秒。読みが 40 文字以上だと 0.5 秒に収まらない) |

## ゴール (2026-10-01): mozc より省メモリ・高速で、精度は同等以上

同一コーパス (56 文) で本家 mozc_server と直接比較した (scripts/bench-engines.py、doc/bench.md、2026-10-02、cold start):

| 軸 | jamo v3 (mozc 辞書) | 本家 mozc_server 3.34 | 状態 |
|----|--------------------|-----------------|------|
| 辞書バイナリ | **19.3 MB** (.dict) | 22.7 MB (バイナリ埋め込み、データ部 16.87 MB) | 勝ち (バイナリ対バイナリ)。データ対データは 2.4 MB 及ばない (T151) |
| peak RSS (56 文 × 21 回変換後) | **8.5 MB** | 25.2 MB (起動直後 17.3 MB) | 勝ち |
| 変換レイテンシ 平均 / p50 / p95 | **57 / 33 / 128 us** | 1246 / 930 / 2561 us (IPC 往復込み) | 勝ち (往復 ~0.6 ms を差し引いても 10 倍以上) |
| 起動 | **2.4 ms** | 116.6 ms | 勝ち |
| 精度 Top-1 / Top-5 | 54/56 / 55/56 | 54/56 / 55/56 | 同点。初回は 50/56 で単文節 4 件負けていたが、本家の boundary.def (文節境界ペナルティ) を移植して同点 |

残る 2 文 (からかさ→傘、あたたかい→温かい) は本家も同じ外し方。

次のアクション: (1) T151 の bit 符号化でデータ部 16.87 MB を下回る、(2) T150 の cgroup
検証、(3) もっと大きいコーパス (本家との差が統計的に出る規模) での精度比較。

## Iter 14: 使い勝手

一時英字モードは、確定・リセットに加えて preedit を消して空にしたときにも終わる (R と誤って打って消したあと kyou が きょう になる)。
かなの後ろに大文字から英字を打って変換すると (kyouRust)、かなは通常どおり変換し、英字列はラティスが数字列と同じく 1 語として扱う (今日 + Rust)。
英字だけのときは今までどおり幅と大小文字の候補を出す。
fcitx5 の Shift+Space / Shift+変換 は、入力中は変換、変換中は前の候補 (mozc / MS-IME と同じ)。
fcitx5 は文節ごとに 45 候補 (9 件 × 5 ページ) まで取り、変換中の PageDown / PageUp で一覧を出してページ単位に動く。
変換中に合成を始めない文字 (括弧、コロン、Tab など) を打つと、確定してからその文字をアプリへ渡す (未入力のときの素通しと同じ文字がアプリに届く)。
英字への変換 (F10 / F9) は Session が持つ打鍵列を返すので、cat、code、coffee、linux が打った綴りに戻る。打鍵列は末尾への入力と末尾の Backspace の間だけ追い、途中を編集したあとはかなからの逆変換で代える。
変換の取消やカーソル移動で末尾の n が ん に確定したあと続きを打つと、打鍵列の n は nn になる (kan → 取消 → i の かんい は kanni に戻る。続きを打たなければ kan のまま)。
半角カタカナへの変換 (`Transform::HalfKatakana`、C API は `JAMO_TRANSFORM_HALF_KATAKANA`) がある。fcitx5 では F8、無変換は ひらがな → 全角カタカナ → 半角カタカナ を巡回する (ほかの操作を挟むと最初から)。
候補一覧の数字キー (とクリック) は、候補を選んで一覧を閉じ、後ろに文節があれば次の文節へ進み、最後の文節なら確定する。ページに無い番号は何もしない。
fcitx5 の合成中は Ctrl+H / D / B / F / A / E / N / G / M / J を BackSpace / Delete / ← / → / Home / End / ↓ / Escape / Enter / Enter に読み替える。変換中の Home / End は先頭 / 末尾の文節へ動く。変換中の Delete (Ctrl+D) は何もせずに受け取る。Ctrl+英字は fcitx5 が大文字の keysym に正規化して渡すので、判定は同じ正規化を通した Key と比べる (`isCtrl`)。
fcitx5 で辞書を使えないときは、切り替えたときとキーを打ったときに入力パネルの補助テキストで理由を出し、キーはアプリへ渡す。ファイルが無ければ「Jamo: 辞書が見つかりません (探した場所)」、あるのに読めなければ「Jamo: 辞書を開けません (辞書のパス)」。E2E は `testjamo --no-dict` と `testjamo --bad-dict` (ctest の testjamo-nodict、testjamo-baddict)。
jamo-cli は `-h` / `--help` (全体と `<command> --help`) と `-V` / `--version` を受け付ける。使い方の文はサブコマンドごとに 1 箇所 (`COMMANDS`) で持ち、全体のヘルプ・コマンドのヘルプ・引数不足のエラーが同じ文を出す。
jamo-cli は辞書を `--dict` → `$JAMO_DICT` → カレントからの `data/*.dict` → `$XDG_DATA_HOME/jamo/*.dict` (未設定なら `$HOME/.local/share/jamo/`) → カレントからの辞書ソースの順に探す (同じ場所では mozc を IPAdic より先)。データホームは fcitx5 アドオンと同じ場所。
`--dict` と `$JAMO_DICT` がファイルを指していれば、拡張子によらずその辞書バイナリを開く (fcitx5 アドオンと同じ)。ファイルでなければ、拡張子を `.dict` にしたバイナリ、辞書ソースのディレクトリの順に見る。
`jamo convert` は文字列をいくつでも受け取り、1 つずつ変換して 1 行ずつ出す。文字列を省いて標準入力がパイプやファイルなら、標準入力を 1 行ずつ変換する (空行は空行のまま)。
mozc 形式の辞書ソースに `boundary.def` が無いと `jamo dict build` は失敗し、`scripts/fetch-mozc.sh` での取り直しを伝える。辞書バイナリは文節境界ペナルティの表を必ず持ち (IPAdic は全て 0)、表の無い辞書 (v3) は開かずに `jamo dict build` での作り直しを伝える。表が無いと文頭の助詞が勝ち、とみ が と|見 に割れて 富 が候補に出ない。

## Iter 15: ニューラル変換の試作

jamo の文節候補を入力に取る文字単位の変換モデル (d=192、5 層、約 1190 万パラメータ) を学習して測った。AJIMEE-Bench 200 問で 136 (jamo 単体 101)、IME-bench v1 1000 問で 802 (同 670)。全体を 8 bit にしても 135 / 798。
作り方は `scripts/neural/` と doc/neural.md にある。学習済みの重みは配らない (学習データのライセンスによる)。
jamo-core の `neural` モジュールが 8 bit の推論を持つ。`jamo model build` が学習スクリプトの重みからモデルファイルを作り、`jamo model run` がプロンプトを通す (135 / 797)。出力は CPU やコンパイラによらず同じで、C ランナーの `-DJAMO_MATH` ビルドと 1200 問すべて一致する。
モデルファイルを渡すと、変換はモデルの出力を各文節の第 1 候補にする (`Session::convert` に渡す関数、C API の `jamo_engine_load_model`、`jamo convert / candidates --model`)。モデルファイルが無ければ今までどおり。
モデルの出力は辞書を使って読みに位置合わせし (`neural::align`)、変換と同じ規則で文節に分ける。学習済みの表層はモデルの出力より前に出る。
Session は左文脈 (確定してきた文字列の末尾) を持ち、モデルに渡す。入力を捨てても (`reset`) 残る。カーソルの前の文字列を知っているホストは `set_left_context` (C API は `jamo_session_set_left_context`) で置き換え、知らないホストはカーソルの前が変わったときに空にする。
左文脈が無く 1 文節だけの読みと、使えない出力 (終わらない、文字表に無い文字、読みの書き落とし) には、モデルを使わない。
IME と同じ経路で測ると 135 / 796 (`scripts/neural/bench_session.py`)。
数文節ずつ変換して確定する打ち方でも測った (`scripts/neural/bench_chunked.py`)。1 文節ずつで 106 / 728 (モデルなしは 75 / 612)、2 文節ずつで 121 / 771 (同 92 / 654)、3 文節ずつで 122 / 788 (同 95 / 659)。
学習は、利用者が候補を選び直して確定した文節だけを記録する (学習済みの表層をそのまま確定したときは、その学習を新しくする)。変換やモデルが出した先頭の候補をそのまま確定しても記録しない。
fcitx5 のアドオンは、辞書と同じ場所にある同じ名前の `.model` を読む (`mozc.dict` なら `mozc.model`)。左文脈は、アプリが教える周辺テキストのカーソルの前。教えないアプリでは確定してきた文字列で、キーをアプリへ渡したとき、入力のやり直しを求められたとき、入力メソッドの切り替え、フォーカスの移動で捨てる。
32 bit ARM (NEON) では、行列の積、8 bit への丸め、正規化、GELU、出力の最大値探し、注意の内積と重みつきの和に、手で書いた命令列を使う (`kernel_arm.rs`、cargo の `neon` feature)。ほかの CPU は `kernel_plain.rs` の同じ名前の関数を使い、出力は同じ。
最後の層では、プロンプトの最後以外の位置は key と value だけ計算する (出力を使うのは最後の位置と生成する位置だけ)。
評価用の C ランナーは `scripts/neural/infer.c` と、8 bit の実行を SDOT の無い ARM 向けに速くした `infer_neon.c`。
実機 (DM250) での速さは測っていない。Cortex-A7 向けのビルドを qemu-arm で動かして数えた命令数は、1 変換の平均で `infer.c` が 180.0M、`infer_neon.c` が 53.2M、jamo-core (`neon`) が 47.5M (408 MHz の 0.5 秒は 204M サイクル)。変換への組み込みを通すと、起動とモデルの読み込みを含めて 1 問の平均 64.0M。

## Iter 13: 決まった文字列を IME で打つ

`jamo_core::reverse` は漢字かな交じりの文字列に読みを付ける (逆変換)。
変換と同じ辞書・単語コスト・接続コスト・文節境界ペナルティのラティスを Viterbi で解くので、同じ字でも前後で読みが決まる (待っている間に → まっているあいだに)。
`jamo-cli reading [--json] <text>...` で使う (`--json` は語の区切りと語ごとの読みも出す)。
BinDict は表層からの索引を持たないので、表層での辞書引きは表層プールの走査 (1 回 20〜30 ms) で、複数の文字列はまとめて 1 回で引く。
語の結び付きで決まる読み (雨が降り → ふり) は品詞の接続コストでは決まらず、mozc の再変換と同じく おり になる。
`jamo-cli candidates [-n N] <input>...` は入力を Session に 1 文字ずつ入れて変換し (ローマ字はかなになる)、文節ごとの読みと候補を 1 行の JSON で出す。
候補の並びは IME のセッションと同じ (学習は使わない) なので、打つ前にどの単位で変換すれば狙いの字が候補に出るかを確かめられる。
文節の候補には、1 語の置き換えに加えて、文節の中の語の区切りが違う並び (さらに → 皿に、ついに → 対に) も並ぶ。
文節の読みの範囲で、先頭で始まる語ごとに残りを付属語だけで埋める最も安い並びを作り、コスト順に n - 1 個まで足す。
Top-1 は変わらず、コーパス (56 文) の Top-1 / Top-5 は 54/56 / 55/56 のまま、変換レイテンシ平均は 39 → 55 us (warm、repeat 20、同じ機械で本家は 964 us)。

## Iter 11: Linux IME (fcitx5)

`jamo-fcitx5/` (C++ アドオン、jamo-core を staticlib でリンク)。testfrontend による E2E
(`ctest --test-dir jamo-fcitx5/build`)。この Linux 機 (Omarchy, Hyprland 0.56) に
`~/.local` で導入済み (README の手順、DefaultIM=jamo、元設定は `~/.config/fcitx5/profile.bak-mozc`)。

候補一覧は mozc / MS-IME 式 (最初の Space は変換のみ、次の Space / ↑↓ で表示)。
Hyprland / sway は text-input のカーソル矩形の更新で popup を置き直さないため、preedit と
同時に出すと古い位置に出る (tasks.md Iter 11 の設計決定)。

## Iter 5: Windows IME

### 完了タスク

| タスク | 備考 |
|--------|------|
| T070 ローマ字エンジン | romaji.rs, ~300パターン |
| T071 jamo-ime crate 骨格 | cdylib, DllMain + 4 COM exports |
| T072 COM/TSF 登録 | registry.rs (CLSID, Profile, Category) |
| T073 IClassFactory | class_factory.rs |
| T074 TextInputProcessor | text_service.rs (Activate/Deactivate) |
| T075 KeyEventSink | OnTestKeyDown/OnKeyDown |
| T076 EditSession | edit_session.rs |
| T077 Composition 状態マシン | composition.rs, 16テスト, Platform非依存 |
| T078 ひらがな Composition | ローマ字→ひらがな + TSF統合 |
| T079 DisplayAttribute | 3種下線 (Input/Converted/Focused) |
| T080 かな漢字変換統合 | engine.rs (辞書ロード + convert/resize/predict) |
| T081-T083 候補選択/文節伸縮/候補UI | Space/↓/←/→, Shift+←/→, OS標準UI |
| T084 GHA Windows CI | windows-latest ビルド + テスト |
| T085 IME マルチプロセス化 | IPC プロトコル + Named Pipe + DLL プロキシ化 |
| T086 デプロイスクリプト | scripts/deploy-ime.ps1 |

### 残タスク

- Windows 実機テスト (`jamo serve --ime` + regsvr32 → メモ帳)
- 辞書同梱インストーラー
- IPC タイムアウト設定
- サーバー自動起動 (DLL からサーバープロセスを spawn)

## パフォーマンス

| 項目 | v3 (2026-10-01) | v2 (同環境で再計測) |
|------|-----|-----|
| 変換 (短文) | 12.8us | 14.0us |
| 変換 (中文) | 95us | 114us |
| 変換 (長文) | 107us | 122us |
| 変換 (複雑) | 131us | 157us |
| 辞書ロード (IPAdic) | 93us (mmap) | 87ms |
| prefix_search | 1.9-5.9us | 1.6-3.0us |
| WASM バイナリ | 144KB | |
| 辞書バイナリ (IPAdic) | 8.4MB | 19.2MB |
| 辞書バイナリ (mozc) | 19.3MB (ロード 0.1ms) | 79.7MB (ロード 0.20s) |
| peak RSS (mozc 辞書、変換 1 回) | 17.9MB ext4 / 9.5MB tmpfs | 152.6MB |

criterion (IPAdic、`cargo bench -p jamo-core`)。v3 の変換が速いのは Viterbi の前ノード
集約 (right_id ごと) と (開始位置, left_id) ごとの最良メモ化で接続コスト参照が激減した
ため (接続コスト 1 回は v2 の 1.7ns → v3 4.7ns と遅いが、回数が 1/5 以下)。
実行時メモリ (peak RSS) の実測と他エンジン比較は doc/memory.md を参照。

## 精度

### mozc 辞書 (推奨、56文コーパス実測)

| 指標 | 値 |
|------|-----|
| Top-1 | **96.4%** (54/56、本家 mozc_server と同点) |
| Top-5 (候補選択で到達可能) | **98.2%** |

`scripts/fetch-mozc.sh && jamo dict build --dict data/mozc -o data/mozc.dict` で構築。
辞書バイナリ 79.7MB、ロード 0.20s。残る失敗は文脈依存 (温かい/暖かい 等) と
単独短語の同音語で、commit 学習で恒久修正される類。

### IPAdic (参考、bigram LMなし)

| カテゴリ | 正解率 |
|---------|--------|
| VerbConjugation | 100% |
| Place | 100% |
| Time | 100% |
| NounPhrase | 60% |
| Complex | 50% |
| Polite | 50% |
| ShortVerb | 43% |
| Daily | 40% |
| ShortNoun | 30% |
| Adjective | 0% |
| **全体** | **48.1%** (文字精度 69.1%) |

Top-5 到達率 (各文節の上位5候補から選んで正解に到達できる率): **78.8%**

主因は分析済み (Iter 8 参照): カタカナ恒等表層のコストが漢字表層より低い
(ホン 3692 vs 本 5947)、IPAdic 単語コストが変換用途向けでない (核 3422 vs 書く 7325)。
対処として mozc 辞書ソース (T132) を推奨とした。

## 組み込み C API (v2: セッション型)

単一プロセス組み込み (DM250 / lite-dm2x 等) 向けに capi.rs で公開。
v2 で JSON 返しのステートレス API (jamo_convert/jamo_resize/jamo_predict/
jamo_romaji_*) を廃止し、セッションハンドル + アクセサに刷新:
`jamo_session_*` (new/free/feed/input/backspace/preedit/focused_range/
convert/clause_count/clause_yomi/candidate_count/candidate/selected/select/
focus/set_focus/resize/revert/commit/reset)。
状態機械は jamo-core/src/session.rs (プラットフォーム非依存、キーイベント
処理は含まない)。返却文字列は次の呼び出しまで有効で解放不要。
Iter 10 で追加: preedit カーソル (`cursor/move_cursor/set_cursor/
delete_forward`)、一時英字モード (`is_alpha/set_alpha`、大文字入力で自動 on)、
文字種変換 (`transform` + `JAMO_TRANSFORM_*`: ひらがな/カタカナ/半角英字/
全角英字)、部分確定 (`commit_prefix`)。学習は直前文節の表層を文脈に持つ
(TSV 3 列、旧 2 列も読める)。
commit 学習 (learning.rs の読み→表層 LRU、エンジン単位で全セッション共有)
を内蔵し、`jamo_engine_save_user_data` / `jamo_engine_load_user_data` で
ホスト提供パス (DM250 は SD) に永続化できる。
ヘッダは cbindgen 生成 (include/jamo.h、`~/.cargo/bin/cbindgen --config
jamo-core/cbindgen.toml -o jamo-core/include/jamo.h jamo-core`)。lite-dm2x 側
(api_jamo.c / ime.lua) は rev 7a8ecad に追随済み。Windows の composition.rs は
独自状態機械のままで Session の新機能 (英字モード・カーソル・transform) は未対応。

## テスト

全295テスト通過 (2026-12-08 実測、cargo test。IPAdic / mozc データあり)

## プロジェクト構成

```
jamo/
├── jamo-core/          # 変換エンジン (Rust lib)
│   └── src/
│       ├── bindict/    # v3 ゼロコピー辞書 (format / build / charcode)
│       ├── bitvec.rs   # rank/select ビット列 (BitVec = ビルド、BitView = 借用)
│       ├── ipadic.rs   # 辞書ソース (IPAdic CSV / mozc TSV) のパース → v3 ビルド
│       ├── ipc.rs      # IPC プロトコル型 (ipc feature)
│       └── romaji.rs   # ローマ字→ひらがな変換 FSM
├── jamo-cli/           # CLI・サーバー (Rust bin)
│   └── src/
│       ├── ime_server.rs # [NEW] IME IPC サーバー (Named Pipe / Unix Socket)
│       ├── main.rs       # convert/serve/dict + serve --ime
│       └── serve.rs      # HTTP API サーバー
├── jamo-ime/           # Windows IME (TSF COM DLL → IPC プロキシ)
│   └── src/
│       ├── engine.rs   # [CHANGED] IPC クライアント (辞書ロード削除)
│       └── ...         # TSF COM 実装
├── scripts/            # [NEW] 開発スクリプト
│   ├── deploy-ime.ps1  # DLL デプロイ (リネーム方式)
│   └── neural/         # 候補を入力に取る変換モデルの作り方 (doc/neural.md)
├── jamo-worker/        # CF Worker/DO (TypeScript)
├── doc/                # ドキュメント
└── .github/workflows/  # CI (Linux + Windows)
```

## repo 公開

準備完了 (2026-08-19)。秘匿情報は git 全履歴スキャンでクリーン確認済み。
mozc 由来の boundary.rs / romaji/table.rs に出典を付け、上流 (Google, BSD-3-Clause) の通知全文は THIRD_PARTY_NOTICES に一本化した (2026-10-20)。辞書データは配布物に含めず取得スクリプトを配る方針。
外部 contribution は受け付けない方針 (CONTRIBUTING.md は作らず GitHub 設定で制限)。
残手順 (ユーザー実行):

1. `gh repo edit neguse/jamo --visibility public --accept-visibility-change-consequences`
2. `gh api repos/neguse/jamo/interaction-limits -X PUT -f limit=collaborators_only -f expiry=six_months`
   — 外部からの PR/issue/comment をブロック。最長6ヶ月で失効するため要再設定

## 1.0 後の課題

- T022 bigram LM (mozc 辞書採用で優先度低下。残る文脈依存誤りの解消用。
  mozc OSS の collocation.txt はスタブで連語データは無い。当面は文脈つき学習 T164 で対処)
- 予測変換 (入力途中の候補提示)。Iter 10 では射程外とした
- Windows composition.rs を Session に乗せ換え (英字モード・カーソル・transform を Windows でも)
- 日付・時刻候補 (きょう → 2026/08/23)、全角数字入力の数字ノード化
- 組み込み向け軽量辞書ビルド (mozc 79.7MB の低頻度語削減)
- T060 trigram LM
- T061 NN リランキング
- T062 長文脈変換
- NEologd CSV 自動ダウンロードスクリプト
