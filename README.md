# Jamo - ポータブルなかな漢字変換エンジン

ポータブルなかな漢字変換エンジン (Rust)。ひとつのコアが組み込み機器からサーバーまで同じように動く。

**開発状態: pre-1.0。** API・辞書フォーマット・内部構造は予告なく変わる。

## 特徴

- **ポータブル** — 単一の Rust コアを C API (組み込み) / CLI / HTTP API / WASM / Windows IME (TSF) から利用可能
- **小さいエンジン** — ゼロコピー辞書 (mmap) + LOUDS trie + Viterbi デコーダ。mozc 辞書で .dict 19.3MB、変換時 peak RSS 9.5MB (4KB ページ環境)、WASM バイナリ 144KB。実測は [doc/memory.md](doc/memory.md)
- **辞書ソース** — mozc dictionary_oss (推奨、Top-1 96.4%、本家 mozc_server と同点) / IPAdic + NEologd 等のマージ
- **本家比較** — 同一コーパスで mozc_server 比 レイテンシ 1/20、変換時 RSS 1/3 ([doc/bench.md](doc/bench.md))
- **Cloudflare Workers 対応** — Durable Objects でユーザーごとに独立した辞書・学習データ

## クイックスタート

### 前提条件

- Rust (edition 2024)
- curl (辞書データの取得に使う)

### 辞書を用意してビルド

推奨の mozc 辞書 (Top-1 96.4%) を取得して辞書バイナリを作る。初回のみ。

```bash
scripts/fetch-mozc.sh
cargo run --release -- dict build --dict data/mozc -o data/mozc.dict
```

ほかの辞書 (IPAdic、NEologd などのマージ) は [辞書](#辞書-mozc-dictionary_oss-推奨) を参照。

CLI は辞書を `--dict <path>` → `$JAMO_DICT` → カレントディレクトリの `data/mozc.dict`、`data/ipadic.dict` → `$XDG_DATA_HOME/jamo/` (未設定なら `~/.local/share/jamo/`) の `mozc.dict`、`ipadic.dict` の順に探す。
リポジトリの外で使うときは、辞書を `~/.local/share/jamo/mozc.dict` に置く (fcitx5 アドオンと同じ場所)。

### CLI で変換

```bash
# かな漢字変換
cargo run --release -- convert きょうはいいてんきですね
# → 今日はいい天気ですね

# 文字列を省くと標準入力を 1 行ずつ変換する (複数の文字列を並べても 1 つずつ変換する)
printf 'きょうはいいてんきですね\nとうきょうにいきたい\n' | cargo run --release -- convert
# → 今日はいい天気ですね
# → 東京に行きたい

# 逆変換 (漢字かな交じり → 読み)。--json で語の区切りと語ごとの読みも出す
cargo run --release -- reading 東京に行きたい
# → とうきょうにいきたい

# 変換の文節と各文節の候補 (JSON、1 入力 1 行)。入力はキーを打つのと同じくローマ字かかな
cargo run --release -- candidates -n 9 toukyouniikitai
# → {"clauses":[{"candidates":["東京に",...],"yomi":"とうきょうに"},...],"input":"toukyouniikitai"}
```

### HTTP サーバー

```bash
cargo run --release -- serve --port 8080

# 変換
curl 'http://localhost:8080/convert?q=きょうはいいてんきですね'

# 予測変換
curl 'http://localhost:8080/predict?q=きょう'
```

## HTTP API

| エンドポイント | メソッド | 説明 | ローカル (`jamo serve`) | Cloudflare Worker |
|---------------|---------|------|:---:|:---:|
| `/health` | GET | ヘルスチェック | ✓ | ✓ |
| `/convert?q=...` | GET | かな漢字変換 | ✓ | ✓ |
| `/resize?q=...&boundaries=...&clause=...&delta=...` | GET | 文節伸縮 | ✓ | ✓ |
| `/predict?q=...` | GET | 予測変換 | ✓ | ✓ |
| `/commit` | POST | 変換確定 (学習) | — | ✓ |
| `/dict/add` | POST | ユーザー辞書に単語追加 | — | ✓ |
| `/dict/remove` | POST | ユーザー辞書から単語削除 | — | ✓ |
| `/dict/list` | GET | ユーザー辞書一覧 | — | ✓ |
| `/dict/import` | POST | ユーザー辞書一括インポート | — | ✓ |
| `/ws` | GET | WebSocket 接続 | — | ✓ |

学習・ユーザー辞書・WebSocket は Worker (Durable Object がユーザーごとに状態を持つ) だけが提供する。

詳細は [doc/api.yaml](doc/api.yaml) (OpenAPI 3.0.3) を参照。

Cloudflare Worker 版は `Authorization: Bearer <JWT>` が必要。JWT は HS256 で署名し、`sub` をユーザーIDとして扱う。開発時だけ `ALLOW_DEV_USER=true` を設定すると `?user=<id>` も使える。

## WASM ビルド

```bash
cd jamo-core
wasm-pack build --target web --features wasm
```

## 辞書 (mozc dictionary_oss 推奨)

```bash
# mozc 辞書データを取得してバイナリ構築 (Top-1 96.4% / Top-5 98.2%)
scripts/fetch-mozc.sh
cargo run -p jamo-cli --release -- dict build --dict data/mozc -o data/mozc.dict
```

`fetch-mozc.sh` は既定で mozc の master を取る。`MOZC_REF=<commit>` で取る版を固定できる (配る辞書を作るときは固定する)。

`data/mozc` に `boundary.def` (文節境界ペナルティの規則) が無いと辞書は作れない。そのときは `fetch-mozc.sh` を実行し直す。
jamo を更新して辞書を開けなくなったとき (辞書フォーマットが古い) も、同じ手順で作り直す。

辞書ディレクトリに `id.def` があれば mozc 形式、なければ IPAdic CSV として自動判別する。
mozc 辞書データのライセンスは IPAdic license + BSD-3-Clause (mozc) + Okinawa dictionary
license (詳細は取得される `data/mozc/README.txt` と `data/mozc/LICENSE`)。辞書バイナリを配布する場合は
これらの帰属表示を同梱すること。

### IPAdic

mozc 辞書を使えないときの代わり。変換用の単語コストではないので精度は mozc 辞書に大きく劣る (Top-1 48.1%)。

```bash
scripts/fetch-ipadic.sh
cargo run --release -- dict build --dict data/ipadic -o data/ipadic.dict
```

### 辞書マージ (NEologd 等)

```bash
# ベース辞書 + 追加 CSV をマージ
cargo run -- dict merge --base data/ipadic --extra path/to/neologd/ -o data/merged.dict

# 複数の追加ソースも可能
cargo run -- dict merge --base data/ipadic --extra extra1.csv --extra extra2/ -o merged.dict
```

追加 CSV は IPAdic と同じ形式 (13フィールド、カンマ区切り):

```
表層形,左文脈ID,右文脈ID,コスト,品詞,品詞細分類1,品詞細分類2,品詞細分類3,活用型,活用形,原形,読み,発音
```

## C API

```bash
# 共有ライブラリをビルド
cargo build --release -p jamo-core

# ヘッダ生成
cbindgen --config jamo-core/cbindgen.toml -o jamo-core/include/jamo.h jamo-core

# 使用例 (v2: セッション型。返却文字列は次の呼び出しまで有効、解放不要)
# jamo_engine_t* engine = jamo_engine_open("data/ipadic.dict");
# jamo_session_t* s = jamo_session_new(engine);
# jamo_session_input(s, "kyouha");
# jamo_session_convert(s, 5);
# const char* c0 = jamo_session_candidate(s, 0, 0);
# const char* text = jamo_session_commit(s);
# jamo_session_free(s);
# jamo_engine_free(engine);
```

ヘッダ: [jamo-core/include/jamo.h](jamo-core/include/jamo.h)

## Cloudflare Workers デプロイ

```bash
cd jamo-worker
npm install
wrangler secret put JWT_SECRET
npm run deploy
```

R2 バケットに辞書バイナリ (`ipadic.dict`) をアップロード:

```bash
wrangler r2 object put jamo-dicts/ipadic.dict --file ../data/ipadic.dict
```

`npm run deploy` は事前に `npm run build-wasm` を実行し、`jamo-core/pkg` を生成してからデプロイする。

## Windows IME

Windows 用の TSF (Text Services Framework) IME として動作する DLL。ローマ字入力→ひらがな→漢字変換を提供。
DLL は辞書を持たず、Named Pipe (`\\.\pipe\jamo-ime`) 経由で IME IPC サーバー (`jamo-cli serve --ime`) に変換を任せる。
サーバーが起動していないと変換できない (サーバーは自動起動しない)。

### ビルド

```bash
cargo build --release -p jamo-ime -p jamo-cli
```

成果物: `target/release/jamo_ime.dll` (IME) と `target/release/jamo-cli.exe` (IPC サーバー)

### インストール

1. 辞書バイナリを構築 (未作成の場合):

```bash
cargo run -p jamo-cli --release -- dict build -o data/ipadic.dict
```

2. 管理者権限の PowerShell を開き、DLL を配置して登録:

```powershell
mkdir "C:\Program Files\Jamo"
copy target\release\jamo_ime.dll "C:\Program Files\Jamo\"
regsvr32 "C:\Program Files\Jamo\jamo_ime.dll"
```

3. IME IPC サーバーを起動する。IME を使う間は起動したままにする:

```powershell
target\release\jamo-cli.exe serve --ime --dict data\ipadic.dict
```

4. Windows の設定 → 時刻と言語 → 言語 → 日本語 → キーボード で「Jamo」を選択。

`--dict` を省くと、`$JAMO_DICT` → カレントディレクトリからの相対パス `data/mozc.dict`、`data/ipadic.dict` → データホーム (`$XDG_DATA_HOME/jamo/`、`$HOME/.local/share/jamo/`) の順に辞書を探す。
DLL は未接続なら要求のたびに接続を試みるので、サーバーは IME を選んだ後に起動してもよい。

### アンインストール

```powershell
regsvr32 /u "C:\Program Files\Jamo\jamo_ime.dll"
```

### 操作方法

| キー | 動作 |
|------|------|
| 半角/全角 / Alt+` | IME オン/オフ切替 |
| 英数字キー | ローマ字入力 → ひらがな変換 |
| Space | かな漢字変換 / 次の候補 |
| Enter | 確定 |
| Escape | 変換取消 |
| ←/→ | 文節移動 |
| Shift+←/→ | 文節伸縮 |
| Backspace | 1文字削除 |

## Linux IME (fcitx5)

fcitx5 の入力メソッドアドオン。Wayland (text-input-v3)・XIM・Qt/GTK モジュールの各経路は fcitx5 が受け持つ。
必要なもの: fcitx5 (5.1.12 以降、開発ヘッダ込み)、CMake、C++20 コンパイラ。

### ビルドとテスト

```bash
cmake -S jamo-fcitx5 -B jamo-fcitx5/build -DCMAKE_BUILD_TYPE=Release
cmake --build jamo-fcitx5/build
ctest --test-dir jamo-fcitx5/build   # data/mozc.dict がなければ skip。data/mozc.model があれば変換モデルつきの確認も走る
```

### インストール (`~/.local`)

```bash
cmake --install jamo-fcitx5/build --prefix ~/.local
mkdir -p ~/.local/share/jamo && cp data/mozc.dict ~/.local/share/jamo/
```

fcitx5 はアドオンの共有ライブラリを `FCITX_ADDON_DIRS` (既定 `/usr/lib/fcitx5`) からしか探さないので、
fcitx5 の起動環境に追加する。Omarchy では systemd の drop-in を置く:

```ini
# ~/.config/systemd/user/omarchy-fcitx5.service.d/jamo.conf
[Service]
Environment=FCITX_ADDON_DIRS=%h/.local/lib/fcitx5:/usr/lib/fcitx5
```

```bash
systemctl --user daemon-reload && systemctl --user restart omarchy-fcitx5.service
```

fcitx5-configtool などで入力メソッド「Jamo」を追加する。IME のオン/オフは fcitx5 の入力メソッド切替
(既定 Ctrl+Space) で行う。アンインストールは上記ファイルを消して fcitx5 を再起動する。

辞書は `$JAMO_DICT` → `~/.local/share/jamo/mozc.dict` → `~/.local/share/jamo/ipadic.dict` の順に探す。
学習データは `~/.local/share/jamo/user.dat` に保存する。
変換モデル ([doc/neural.md](doc/neural.md)。配っていないので自分で作る) は、辞書と同じ場所に、辞書と同じ名前で拡張子を `.model` にして置く (`~/.local/share/jamo/mozc.model`)。あれば、変換の第 1 候補がモデルの出力になる。
モデルには、カーソルの前の文字列を左文脈として渡す。アプリが教えてくれるときはその文字列を、教えてくれないアプリでは確定してきた文字列を使う (カーソルを動かす、文字を消すなど、キーがアプリへ渡ったら捨てる)。
モデルのファイルがあるのに読めないときは、Jamo に切り替えたときに「Jamo: 変換モデルを開けません (モデルのパス)」を出し、モデルなしで変換する。
辞書が見つからないときは、Jamo に切り替えたときとキーを打ったときに「Jamo: 辞書が見つかりません (探した場所)」を入力パネルに出し、キーはそのままアプリへ渡す。
ファイルはあるのに読めないとき (壊れている、フォーマットが古い) は「Jamo: 辞書を開けません (辞書のパス)」を出す。`jamo dict build` で辞書を作り直す。

### 操作方法

| キー | 入力中 | 変換中 |
|------|--------|--------|
| Space / 変換 | かな漢字変換 | 候補一覧を出して次の候補 |
| Shift+Space / Shift+変換 | かな漢字変換 | 候補一覧を出して前の候補 |
| ↑/↓ | — | 候補一覧を出して前/次の候補 |
| PageUp / PageDown | — | 候補一覧を出して前/次のページ |
| 1-9 | — | 一覧の候補を選び、次の文節へ進む (最後の文節なら確定) |
| ←/→ | カーソル移動 | 文節移動 |
| Shift+←/→ | カーソル移動 | 文節伸縮 |
| Home / End | カーソルを先頭 / 末尾へ | 先頭 / 末尾の文節へ |
| BackSpace / Delete | カーソルの前 / 後ろを 1 文字消す | BackSpace は変換取消、Delete は何もしない |
| Ctrl+↓ | — | フォーカス文節までを確定 |
| Enter | ひらがなのまま確定 | 確定 |
| Escape | 入力を破棄 | 変換取消 |
| Ctrl+H / D / B / F / A / E | BackSpace / Delete / ← / → / Home / End と同じ | 同左 |
| Ctrl+N / G / M / J | ↓ / Escape / Enter / Enter と同じ | 同左 |
| F6 / F7 / F8 / F9 / F10 | ひらがな / カタカナ / 半角カタカナ / 全角英字 / 半角英字 | 同左 |
| Ctrl+U / I / O / P / T | F6 / F7 / F8 / F9 / F10 と同じ | 同左 |
| 無変換 | ひらがな → カタカナ → 半角カタカナ を巡回 | 同左 |
| Shift+英字 | 英字モード (確定まで英字) | — |
| 英数字・`,.-?!/[]~` | 読みに入れる | 確定して次の入力を始める |
| その他の記号・Tab | 読みに入れる (Tab はアプリへ) | 確定してアプリへ渡す |

## プロジェクト構成

```
jamo/
├── jamo-core/      変換エンジン (Rust lib)
├── jamo-cli/       CLI / HTTP サーバー / 辞書ビルド (Rust bin)
├── jamo-ime/       Windows IME (TSF DLL, cdylib)
├── jamo-fcitx5/    Linux IME (fcitx5 アドオン, C++)
├── jamo-worker/    Cloudflare Worker / Durable Object (TypeScript)
├── data/           辞書データ
│   ├── ipadic/     IPAdic ソース CSV
│   └── ipadic.dict コンパイル済み辞書バイナリ
└── doc/            ドキュメント
    ├── api.yaml    API 仕様 (OpenAPI 3.0.3)
    └── dict-format.md  辞書バイナリフォーマット仕様
```

## パフォーマンス

| 項目 | 値 |
|------|------|
| 変換 (短文) | 13 us |
| 変換 (中文) | 95 us |
| 変換 (長文) | 107 us |
| 変換 (56 文コーパス平均、mozc 辞書) | 57 us (本家 mozc_server 1246 us) |
| peak RSS (56 文変換後、mozc 辞書) | 8.5 MB (本家 25.2 MB) |
| 辞書ロード | 0.1 ms (mmap) |
| 予測変換 | 2-6 us |
| WASM バイナリ | 144 KB |
| 辞書バイナリ | 8.4 MB (IPAdic) / 19.3 MB (mozc) |

## ライセンス

MIT ([LICENSE](LICENSE))。
mozc に由来する一部 (boundary.rs のテスト規則、ローマ字対応表) は BSD-3-Clause で、対象と通知の全文は [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES) にある。ソース・バイナリを再配布するときは THIRD_PARTY_NOTICES を同梱すること。辞書データは配布物に含めず、そのライセンスは「辞書」節を参照。
