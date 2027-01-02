# マイルストーン & タスク

## 方針: 反復深化

各イテレーションで**薄く全体を通す**。完璧にしてから次に進まない。

```
Iter 0: 足場
  cargo build が通る → cargo test が通る → CI green

Iter 1: 針金
  ハードコード10語辞書 → Viterbi → CLI出力 → HTTP JSON → WASM動作
  全部ハリボテでいい。E2Eで「きょう」→「今日」が通ることだけ証明

Iter 2: 実データ
  IPAdic投入 → 辞書ビルド → 実際の日本語が変換できる → APIで返せる
  LOUDS trie はここで入れる

Iter 3: 運用
  CF DO → ユーザー隔離 → 学習

Iter 4: 品質
  精度改善 → パフォーマンス → API安定化 → 1.0
```

壊すのは当たり前。各イテレーションで前のを作り直してよい。

---

## Iter 0: 足場

完了条件: `cargo test` が通る空のワークスペース、CI green、フック動作

| # | タスク | 成果物 |
|---|--------|--------|
| T001 | Cargo ワークスペース | jamo-core (lib) + jamo-cli (bin) が build 通る |
| T002 | CI | GitHub Actions: test + clippy + fmt |
| T003 | gitフック | pre-commit が動作する |

---

## Iter 1: 針金 — 最薄のE2Eパス

完了条件: `curl localhost:8080/convert?q=きょう` → `{"result":[{"candidates":["今日"]}]}`

**全レイヤーをハリボテで貫通させる。** 辞書は10語ハードコード、LMはunigramだけ、UIは最低限。
目的は「パイプライン全体が繋がる」ことの証明。

| # | タスク | 成果物 |
|---|--------|--------|
| T010 | ハードコード辞書 | 10語。HashMap。テスト: common_prefix_search |
| T011 | ラティス + Viterbi | 最単純な実装。接続コストはハードコード。テスト: 「きょう」→「今日」 |
| T012 | `jamo convert` CLI | 引数→変換→stdout。テスト: E2E |
| T013 | `jamo serve` HTTP | axum, `GET /convert` だけ。テスト: curl で動く |
| T014 | WASM ビルド | wasm-pack build が通る。テスト: Node.js で変換が動く |

ここで得られる学び:
- Viterbi のデータ構造は正しいか
- WASM に載せるときの制約は何か
- API の返り値の形は使いやすいか

---

## Iter 2: 実データ — 本物の日本語が変換できる

完了条件: 「きょうはいいてんきですね」→「今日はいい天気ですね」

Iter 1 の骨格に実データを流し込む。辞書構造を差し替え、精度を上げる。
**Iter 1 の設計が合わなければ壊して作り直す。**

### 辞書パイプライン

| # | タスク | 成果物 |
|---|--------|--------|
| T020 | IPAdic パース | CSV → (読み, 表層形, 品詞ID, コスト) |
| T021 | 品詞接続コスト行列 | matrix.def → i16 行列 |
| T022 | bigram LM | コスト算出・量子化 (8bit) |
| T023 | 辞書バイナリ | 全データを1ファイルにパック。`jamo dict build` |

### 省メモリ辞書

| # | タスク | 成果物 |
|---|--------|--------|
| T024 | ビットベクトル rank/select | テスト: 既知ビット列の rank/select |
| T025 | LOUDS trie | 構築 + 共通接頭辞検索 |
| T026 | HashMap → LOUDS 差し替え | 既存テストが全て通る |

### 変換精度

| # | タスク | 成果物 |
|---|--------|--------|
| T027 | 連文節変換 | 文節区切り。テスト: 複数文節の変換 |
| T028 | 文節伸縮 | 境界の手動調整。テスト: 伸縮→再変換 |
| T029 | N-best | 上位N件。テスト: 2番目以降の候補 |
| T030 | 変換精度テスト | 100文のテストコーパスで検証 |

### CLI/API更新

| # | タスク | 成果物 |
|---|--------|--------|
| T031 | `jamo dict info` | 辞書統計表示 |
| T032 | API: `/candidates`, 文節伸縮対応 | Iter 1 の API を拡充 |
| T033 | WASM更新 | 実辞書を埋め込んだ WASM ビルド |

---

## Iter 3: 運用 — 実際にユーザーが使える

完了条件: CF DO上で2人のユーザーが独立した辞書で変換できる

### デプロイ

| # | タスク | 成果物 |
|---|--------|--------|
| T041 | CF Worker | ルーター + JWT認証 |
| T042 | Durable Object | WASM統合 + SQLiteユーザー辞書 + hibernate |
| T043 | WebSocket | リアルタイム変換 |

### 学習

| # | タスク | 成果物 |
|---|--------|--------|
| T044 | 学習テーブル | LRU、commit時に更新、次回変換に反映 |
| T045 | ユーザー辞書 API | `/dict/add`, `/dict/remove`, `/dict/list`, `/dict/import` |
| T046 | 予測変換 | `/predict` |
| T047 | ドメイン辞書切り替え | `?domain=medical` |

### C API

| # | タスク | 成果物 |
|---|--------|--------|
| T048 | cbindgen | `#[no_mangle] extern "C"` + ヘッダ自動生成 |

---

## Iter 4: 品質 — 1.0 に向けた磨き上げ

完了条件: 「これが正解」と確信できる

| # | タスク | 成果物 |
|---|--------|--------|
| T050 | ベンチマークスイート | 変換レイテンシ、メモリ使用量、辞書サイズ |
| T051 | 精度評価基盤 | テストコーパスでの正解率計測 |
| T052 | NEologd 統合 | 新語辞書ビルド |
| T053 | API 仕様確定 | OpenAPI spec |
| T054 | 辞書フォーマット確定 | バージョニング付き仕様書 |
| T055 | ドキュメント | README, APIガイド, 辞書ビルドガイド |
| T056 | 1.0 リリース | タグ、crates.io、Docker Hub |

### Backlog (1.0後)

| # | タスク |
|---|--------|
| T060 | trigram LM |
| T061 | NN リランキング |
| T062 | 長文脈変換 |
| T063 | マルチスレッドパイプライン |
| T064 | 組み込みプロファイル検証 (Kindle/Raspi Zero) |

---

## Iter 5: Windows IME

完了条件: Windows のメモ帳でローマ字入力→ひらがな→漢字変換ができる

| # | タスク | 成果物 |
|---|--------|--------|
| T070 | ローマ字エンジン | romaji.rs (jamo-core) |
| T071 | jamo-ime crate 骨格 | Cargo.toml, DllMain, COM exports |
| T072 | COM/TSF 登録 | registry.rs |
| T073 | IClassFactory | class_factory.rs |
| T074 | TextInputProcessor | text_service.rs (Activate/Deactivate) |
| T075 | KeyEventSink | OnTestKeyDown/OnKeyDown |
| T076 | EditSession | edit_session.rs |
| T077 | Composition 状態マシン | composition.rs |
| T078 | ひらがな Composition | ローマ字→ひらがな下線表示 |
| T079 | DisplayAttribute | 3種下線スタイル |
| T080 | かな漢字変換統合 | engine.rs + Converting 状態 |
| T081 | 候補選択 | Space/↓/←/→ |
| T082 | 文節伸縮 | Shift+←/→ |
| T083 | 候補ウィンドウ | candidate_ui.rs (OS標準UI) |
| T084 | GHA Windows CI | windows-latest ビルドジョブ |

### 依存関係

```
T070 → T077 → T078
T071 → T072 → T073 → T074 → T075 → T076
T076 + T078 → T079
T079 + T080 → T081 → T082
T081 → T083
T071 → T084
```

| T085 | IME マルチプロセス化 | IPC プロトコル + Named Pipe サーバー + DLL プロキシ化 |
| T086 | デプロイスクリプト | scripts/deploy-ime.ps1 |

### 依存関係 (追加)

```
T085: T084 完了後
T086: 独立
```

---

## Iter 6: 辞書改善

完了条件: naist-jdic または EUC-JP の IPAdic から辞書ビルドが成功する

| # | タスク | 成果物 |
|---|--------|--------|
| T090 | naist-jdic 対応 | README に naist-jdic での辞書ビルド手順を記載、動作確認 |
| T091 | 多エンコード対応 | EUC-JP/Shift_JIS の CSV を自動判定して UTF-8 変換、encoding_rs 依存追加 |

### 依存関係

T090, T091 は独立 (どちらか片方だけでもよい)

---

## Iter 7: コードレビュー是正

完了条件: 2026-06-26 の分散コードレビューで見つかった High/Medium 指摘を潰し、再発防止テストを追加する

### 実装決定

- T100: 未知語はエラーにしない。ラティス構築時に全文字位置へ「1文字未知語ノード」を追加する。surface/yomi は入力1文字、left_id/right_id は 0、pos_type は POS_CONTENT、word_cost は既知語より十分悪い固定値にする。辞書一致がある区間では既知語が優先され、未知語だけの入力も元文字列を保持して返ること。
- T101: `boundaries` は byte offset のまま維持する。ただし core に共通 validator を置き、昇順、重複なし、全値が `input` の UTF-8 文字境界、範囲内、最後が `input.len()` を満たさない場合は slice しない。HTTP は 400、IPC は `IpcResponse::Error`、WASM は `JsError`。
- T102: 既存の `/convert` レスポンス互換性は壊さず、トップレベルに `boundaries: number[]` を追加する。`/resize` も `boundaries` を文字列配列ではなく `number[]` で返す。OpenAPI と README の例を同時に更新する。
- T104: `.dict` は読み込み時に `InvalidData` で落とす。最低限、`bits_len <= blocks.len() * 64`、`labels.len() == terminal.len()`、LOUDS の node 数整合、terminal range が `entries` 範囲内、`num_pos.checked_mul(num_pos)` 成功、`num_pos <= 8192` を検証する。
- T105: Viterbi の累積コストは `i64` に寄せる。公開 result の候補順だけを維持し、辞書エントリの on-disk cost 型は変えない。
- T110: Worker 認証は HMAC JWT に決める。`JWT_SECRET` で HS256 を検証し、`sub` を Durable Object name に使う。`?user=` は `ALLOW_DEV_USER=true` のときだけ許可し、OpenAPI では開発用として明記する。
- T114: CORS は default deny。`ALLOWED_ORIGINS` に完全一致した Origin だけ `Access-Control-Allow-Origin` を返し、OPTIONS は許可 Origin なら 204、不許可なら 403。
- T120: TSF composition は `Rc<RefCell<Option<ITfComposition>>>` で共有し、edit session が service 本体と同じ cell を更新する。`RefCell` 自体の clone は禁止。
- T121: `EndComposition` は空文字でも必ず `SetText` してから `EndComposition` する。Escape は空文字で cancel、IME off/Deactivate は現在の表示文字列を commit する。
- T122: COM lifetime は DLL 内の全 COM object に guard を持たせ、生成時に active count increment、Drop で decrement する。`DllCanUnloadNow` は lock count と active count の両方が 0 のときだけ `S_OK`。
- T126: Windows CI では build/test に加えて `scripts/ime-smoke.ps1` を追加し、DLL export、`regsvr32 /s` 登録/解除、`jamo serve --ime` 起動確認まで自動化する。メモ帳での手動入力確認は checklist として残す。

### Core / CLI

| # | タスク | 成果物 |
|---|--------|--------|
| T100 | 未知語フォールバック | 1文字未知語ノードで辞書未登録入力を保持する。テスト: 未知語のみ/既知語混在 |
| T101 | resize 境界検証 | `boundaries` の昇順・範囲内・UTF-8境界・末尾 `input.len()` を検証し、HTTP/IPC/WASMで 400/Error にする |
| T102 | resize API round-trip | `/convert` が文節境界を返し、`/resize` の `boundaries` は数値配列で返す。OpenAPI と実装を一致 |
| T103 | CLI HTTP API 補完 | `/predict` 実装、HTTP method 検証、malformed JSON/parameter を 4xx にする |
| T104 | 辞書バイナリ堅牢化 | `.dict` の LOUDS/terminal/entry/matrix 整合性検証、巨大 allocation/overflow 防止、破損辞書テスト |
| T105 | Viterbi コスト overflow 対策 | 累積コストを `i64` に変更し、長文・極端コストの回帰テスト |

### Cloudflare Worker

| # | タスク | 成果物 |
|---|--------|--------|
| T110 | Worker 認証 | HS256 JWT を `JWT_SECRET` で検証し、`sub` を user_id にする。dev query auth は明示フラグ時のみ |
| T111 | Worker deploy 手順修正 | `build-wasm` を deploy 前提に組み込み、README の R2 upload bucket/path を `jamo-dicts` と実作業ディレクトリに合わせる |
| T112 | Worker 辞書ロード retry | R2 miss/一時失敗で rejected promise を永続キャッシュしない。再試行・エラー分類テスト |
| T113 | WebSocket state 操作分離 | `commit`/`dict.*`/`dict.list` は wasm 辞書ロードなしで動くようにする |
| T114 | Worker API 契約整合 | method 検証、default deny CORS、許可 Origin の OPTIONS 204 を実装し、OpenAPI と一致 |
| T115 | `/dict/import` 件数修正 | `INSERT OR IGNORE` の実挿入件数だけ `added` に数える |

### Windows IME

| # | タスク | 成果物 |
|---|--------|--------|
| T120 | TSF composition 保持修正 | `Rc<RefCell<Option<ITfComposition>>>` で service/edit session が同じ cell を共有 |
| T121 | 空文字 EndComposition 修正 | 空文字でも `SetText` して終了。Escape は cancel、IME off/Deactivate は表示文字列を commit |
| T122 | COM lifetime 管理 | active object 参照を `DllCanUnloadNow` に反映し、参照中 DLL unload を防ぐ |
| T123 | モード切替/Deactivate cleanup | composition 中の IME off/Deactivate で現在の表示文字列を commit して active composition を終了 |
| T124 | 文節伸縮の実配線 | Shift+←/→ で `ImeEngine::resize` を呼び、結果・境界・候補 index を更新 |
| T125 | Candidate UI flags 修正 | `GetUpdatedFlags` と `GetDocumentMgr`/candidate string 更新通知の整合を取る |
| T126 | Windows 実行時 smoke test | `scripts/ime-smoke.ps1` で DLL export、登録/解除、`serve --ime` 起動確認を CI 化 |

---

## Iter 8: 変換精度・C API v2

完了条件: 文一致率 70%+、lite-dm2x が JSON パーサなしで統合できる C API

### 設計決定

- 辞書ソースは **mozc dictionary_oss を推奨** (ユーザー承認済み)。語彙+単語コスト+品詞ID+
  接続行列を三位一体で使い、top1 89.3% / top5 98.2% (IPAdic 単体 51.8% / 80.4%)。
  部分移植は全て実測で棄却: コストのみ移植 12.5%、ブレンド 41.1%、同読み内の順位のみ移植は
  品詞IDとコストの対応が崩れて文節分割が歪む (綿市/学製)。コスト・品詞ID・行列は分離不能。
  ライセンスは IPAdic license + BSD-3 (mozc) + Okinawa dic。辞書バイナリ 79.7MB (IPAdic 19.2MB)、
  ロード 0.20s。組み込み向け軽量ビルド (低頻度語の削減) は後続課題。IPAdic パスは維持。
- カタカナ恒等表層 (surface == katakana(reading)) へのフラットペナルティは**却下**。
  実測: ホン(3692)/本(5947) の修正には +2255 超が必要だが、コーヒー(3121)/珈琲(5545) は
  +2424 で反転する。ペナルティ +5000 では IPAdic 全域で 3543 読みの最良候補が反転し、
  正当なカタカナ語を大量に壊す (クラブ→倶楽部、ガラス→硝子、ドイツ→独逸、クラス→暮す)。
  頑健な閾値は存在しない。根本対処は T132 (単語コスト再推定) で行う。
- 候補ランキングは word_cost 単独でなく、パス上の前後ノードとの接続コストを算入した
  文脈込みコストでソートする (現状は「書く」が「かく」の候補10位圏外)。
- 文節候補列には読みのひらがな/カタカナをフォールバックとして常に含める (辞書にない語の救済)。
- C API v2 はセッション型のモデル操作 API とする。キーイベント処理は入れない
  (キー方針はホスト側: lite-dm2x は ime.lua、Windows は composition.rs)。
  返却文字列の寿命は「次の同一セッション呼び出しまで有効」。
  学習データの永続化パスはホストが与える (DM250 は SD)。破壊的変更なので v2.0。
- accuracy_test の Top-5 メトリクスは candidates を検査しておらず無意味な値を返している。
  実測化してから候補品質の改善に着手する。

| # | タスク | 成果物 |
|---|--------|--------|
| T130 | 候補ランキング接続コスト算入 | 文脈込みコストでソート + Top-5 メトリクス実測化 |
| T131 | かな/カナ フォールバック候補 | 文節候補列に読みのひらがな/カタカナを常に含める |
| T132 | mozc 辞書ソース対応 | scripts/fetch-mozc.sh + `jamo dict build` 自動判別 (旧: コスト再推定) |
| T133 | セッション型 C API v2 | core に Session 新設、capi.rs 書き直し、lite-dm2x 統合 |
| T134 | commit 学習 | 読み→表層 LRU、Session::commit で更新、変換時に先頭へ |

### 依存関係

```
T130, T131, T132 は独立
T133 → T134
T132 はデータソース選定 (ライセンス判断) 待ちで着手可能
```

---

## Iter 10: 入力体験 (キー一打の手触り)

完了条件: DM250 (lite-dm2x) で、英字混じりの日本語メモを IME の on/off を意識せず
書ける。ユーザー要望 (2026-08-23): 変換精度だけでなく「変換モードで英字を打ったとき」
「モード切替」といった細部の気持ちよさ・自然さ。

### 設計決定

- **手触りは Session (jamo-core) 側に寄せる**。ホスト (ime.lua / composition.rs) は
  「キー → Session 操作」の対応表だけを持つ。生ローマ字の保持・英字モード・
  カーソル・数字・候補整形はホストからは実現できないか二重実装になるため
- 候補 popup は「最初の Space で即表示」を維持し、9 件ページングで一覧性を保つ
  (mozc 式の 2 段階表示は小画面では迷いやすい)
- 予測変換は今回の射程外。Iter 10 完了後に改めて判断する
- Session の入力モード: Shift (大文字) で始めた/挟んだ入力は確定まで英字モード
  (mozc の一時英字モード準拠)。IME on のまま `Rust` と打てる
- 未確定ローマ字 (`kyou` + `k` の `k`) は捨てず、変換・確定時に英字のまま残す
- 数字列は 1 トークンで変換し、半角/全角/漢数字/桁区切りを候補に並べる
- 学習は直前文節の表層を文脈に持つ (前文節つき読み → 表層) を優先し、
  単独の読み → 表層を後退先にする

### 実測した粗さ (2026-08-23、probe と `jamo convert --dict data/mozc.dict`)

| 操作 | 現状 |
|------|------|
| IME on で `Rust` | `R` 素通し + 「うst」preedit |
| `kyouk` + Space | `k` が黙って消える |
| `hon.` | 「ほん.」(pending n で句読点変換が効かない) |
| `2026nen` 変換 | 「2\|0\|2\|6年」1 文字ずつ未知語 |
| 「きかんが」 | 18 候補。「期間画/期間我/期間ガ/期間蛾」の助詞ゆれゴミ |
| Input 中の ←→ | 無反応 (preedit にカーソルがない) |
| 変換キー (変換中) | 無反応 |
| IME on/off | 全 view 共通。terminal に移っても on のまま |
| 変換精度 | ポメラ的 20 文で Top-1 16/20。外れは全て文脈 (雨が振って/返還/使用) |

| # | タスク | 成果物 |
|---|--------|--------|
| T160 | ローマ字の取りこぼし修正 | pending を英字のまま保持、n + 句読点、xtsu/ltsu、n' |
| T161 | preedit カーソル | Session にカーソル (←→/Home/End、途中挿入・削除・forward delete)、C API 追加 |
| T162 | 入力モードと変換 | 一時英字モード (大文字開始)、生ローマ字保持、ひらがな/カタカナ/半角英字/全角英字への変換 (F7/F10/Ctrl+I/U/P/T 相当)、C API 追加 |
| T163 | 数字と候補整形 | 数字列 1 トークン + 表記候補、付属語ゆれ候補の抑制 |
| T164 | 文脈つき学習 | 前文節表層 + 読み → 表層の LRU、TSV 形式更新 |
| T165 | lite-dm2x 追随 | ime.lua: 英字モード、変換キー次候補、Ctrl+I/U/P/T と F7/F10、view ごとの on/off、候補ページング、部分確定、stderr 計測除去。api_jamo.c / build_jamo.sh の rev 更新 |

### 依存関係

```
T160 → T161 → T162 → T165
T163, T164 は T160 以降で独立、T165 は全ての後
```

---

## Iter 11: Linux IME (fcitx5)

完了条件: Omarchy (Hyprland) で fcitx5 の入力メソッドとして jamo を選び、
GTK アプリ・Chromium・ターミナルで ローマ字 → 変換 → 候補選択 → 確定 が通る。

### 設計決定

- **fcitx5 アドオンにする**。Omarchy は fcitx5 を基盤に置く (systemd service、
  CapsLock compose、bar のレイアウト表示)。fcitx5 が text-input-v3 / XIM / Qt /
  IBus 互換の各経路と候補 popup (input-popup-surface) を受け持つので、jamo は
  エンジン 1 つを書くだけで全経路に届く
- 却下: 自前の Wayland IM (input-method-v2 直実装) は seat に 1 つしか居られず
  fcitx5 と排他。IBus は input-method-v2 対応済みだが fcitx5 を置き換える必要がある。
  UIM の Wayland 版は input-method-v1 のみで Hyprland は非対応。fcitx5-lua は
  エンジンを書けない (AddonInstance のみ)
- ホスト (C++) は ime.lua と同じく「キー → Session 操作」の対応表と表示だけを持つ
- IME on/off は fcitx5 の入力メソッド切替 (keyboard-us ↔ jamo) に任せる。
  view ごとの状態も fcitx5 の input context 単位で得られる
- jamo-core を staticlib でリンクし、アドオンは単体の .so にする
- 辞書: `$JAMO_DICT` → `$XDG_DATA_HOME/jamo/mozc.dict` → `ipadic.dict`。
  学習データ: `$XDG_DATA_HOME/jamo/user.dat`
- 候補一覧は mozc / MS-IME 式: 最初の Space は変換のみ、次の Space / ↑↓ で一覧を出す。
  文節移動・伸縮で一覧を閉じる。Hyprland / sway は text-input のカーソル矩形更新で popup を
  置き直さないため、preedit とカーソルが動くのと同時に一覧を出すと古い位置に出る。
  DM250 (ime.lua) の「最初の Space で即表示」は小画面向けの別判断でそのまま
- 実験段階のリポジトリなので、外部プロジェクト (Hyprland 等) への issue / PR は出さない

| # | タスク | 成果物 |
|---|--------|--------|
| T170 | jamo-fcitx5 | CMake + アドオン (キー割当・preedit・候補一覧・学習保存)、testfrontend による E2E テスト |
| T171 | Omarchy 実機導入 | `~/.local` へのインストール手順、DefaultIM 切替、GTK / Chromium / ターミナルで確認 |

---

## Iter 12: 本家 mozc との比較 — 完了 (2026-10-02)

完了条件: 同一コーパスで本家 mozc_server と精度・レイテンシ・メモリを比較でき、
jamo が省メモリ・高速で精度同等以上であること。結果は doc/bench.md。

### 設計決定

- 本家は mozc_server を本物の IPC で駆動する (abstract unix socket に commands.Input を
  生で送り half-close、commands.Output を受ける)。protobuf は必要フィールドだけ手で
  符号化・復号し、依存ライブラリを増やさない。mozc_server は root を拒否するので
  一般ユーザーで再実行する
- 精度の差 (単文節 4 件) は本家の boundary.def (文節境界ペナルティ) の移植で埋める。
  辞書コスト・接続行列の改変や、コーパスに合わせた個別調整はしない
- コーパスは jamo-core/tests/corpus.tsv に出し、accuracy_test.rs と bench で共用する
- 記号の全角/半角は辞書ではなく候補の後処理で出す (本家も symbol.tsv ではなく
  variants_rewriter が担う)。記号の仲間の候補 (「→『【、はてな→？) は symbol.tsv の
  領域で別タスク
- 文節伸縮は本家の Segments::Resize に合わせる: 伸縮した文節までは境界を固定し、後ろは通常の変換で区切り直す。最後の文節を縮めると縮めた分が新しい文節になる

| # | タスク | 成果物 |
|---|--------|--------|
| T180 ✓ | 比較ベンチ | scripts/bench-engines.py (jamo `bench` サブコマンド + mozc IPC クライアント)、doc/bench.md |
| T181 ✓ | 文節境界ペナルティ | jamo-core/src/boundary.rs (boundary.def の規則マッチ)、v3 boundary セクション、lattice 先頭/末尾ノードへの加算。Top-1 50/56 → 54/56 |
| T182 ✓ | 記号の全角/半角候補 | 記号だけの単語の幅を反転した候補 (？→?、(→（、。→.)。記号だけの文節は 2 位、語に付いた記号は末尾 |
| T183 ✓ | 文節伸縮で文節を増やす | `resize_convert` (伸縮 + 再変換を一体化)。最後の文節を縮めると文節が増え、伸縮した文節より後ろは区切り直す |

---

## Iter 13: 決まった文字列を IME で打つ — 読みと候補を打つ前に確かめる

決まった文字列 (漢字かな交じり) を IME で打つ道具が、打つ読みを変換と同じ辞書・コストで決め、打つ前にどの単位で変換すれば狙いの字が候補に出るかを確かめられるようにする。

### 設計決定

- 逆変換は変換と同じ単語コスト・接続コスト・文節境界ペナルティのラティスで解く (mozc の再変換と同じ)。別の読み付け器 (形態素解析器の読み) を使うと、IME が持たない読みや、変換と食い違う区切りが出る
- 表層からの索引は辞書に足さない (辞書フォーマットと配布済みの辞書が変わる)。表層プールを 1 回走査して引き、複数の文字列はまとめて 1 回で引く
- 文節の候補は mozc と同じく「先頭の語 1 つと付属語の並び」に限る。区切りと品詞の並びの形ごとに最良を取ると、付属語を自立語に替えた並び (に → 荷) が候補に入る

| # | タスク | 成果物 |
|---|--------|--------|
| T190 ✓ | 逆変換 | jamo-core/src/reverse.rs (`reading` / `readings`)、`Dictionary::reverse_lookup`、`jamo-cli reading [--json]` |
| T191 ✓ | 変換候補の確認 | `jamo-cli candidates [-n N] <input>...`: Session で変換した文節と候補を JSON で出す (並びは IME と同じ) |
| T192 ✓ | 文節の中の語の区切りが違う候補 | 文節の読みの範囲で、先頭の語ごとに残りを付属語だけで埋めた並びを候補に足す (さらに → 皿に) |

---

## Iter 14: 使い勝手 — 初めて使う人が引っかかる所を無くす — 完了 (2026-12-08)

辞書を置いて切り替えた人が、他の IME で覚えたキーをそのまま打って困らないこと、困ったときに原因が画面で分かることを目指す。

| # | タスク | 成果物 |
|---|--------|--------|
| T200 ✓ | 一時英字モードの解除とかな英字混在の変換 | 全消しで英字モードを終える。かなの後ろの英字列をラティスで 1 語にする |
| T201 ✓ | Shift+Space / Shift+変換 | 入力中は変換、変換中は前候補 |
| T202 ✓ | 候補数の拡大と PageUp / PageDown | 文節ごと 45 候補、ページ単位の移動 |
| T203 ✓ | 変換中の合成を始めない文字の素通し | 確定してからアプリへ渡す |
| T204 ✓ | 英字変換で打った綴りを保つ | Session が打鍵列を持つ |
| T205 ✓ | 半角カタカナ (F8 / 無変換) | `Transform::HalfKatakana` |
| T206 ✓ | 数字キーで選んだ候補の確定 | 選んだら次の文節へ進むか確定する |
| T207 ✓ | 合成中の Ctrl 系編集キー | Ctrl+H/D/B/F/A/E/N/G/M/J |
| T208 ✓ | 辞書が無いときの通知 | 補助テキストに辞書のパスを出す |
| T209 ✓ | README のクイックスタートを mozc 辞書に | |
| T210 ✓ | jamo-cli の --help / --version | |
| T211 ✓ | jamo-cli の辞書探索 (JAMO_DICT、XDG) | |
| T212 ✓ | jamo-cli convert の標準入力と複数引数 | |
| T213 ✓ | 確定した ん のあとの英字変換 | 打鍵列の n を nn にして preedit と揃える |
| T214 ✓ | jamo-cli が指定された辞書ファイルをそのまま開く | 拡張子が .dict でなくても開く |
| T215 ✓ | 変換中の Delete / Ctrl+D | 何もせず受け取る (アプリの文字を消さない) |
| T216 ✓ | 辞書が読めないときの通知を分ける | 「見つかりません」と「開けません」 |
| T217 ✓ | 文節境界ペナルティの無い辞書を作らない・開かない | `boundary.def` を必須にし、辞書フォーマットを v4 に上げる |

---

## Iter 15: ニューラル変換の試作

辞書とコストだけでは外す文 (文脈で決まる同音語、数字と単位、Web の語) を、小さな変換モデルでどこまで直せるかを測る。Backlog の T061 (NN リランキング) と T062 (長文脈変換) の下調べにあたる。T222 から本体に組み込む。

### 設計決定

- モデルは候補の並べ替えではなく、jamo の文節候補を入力に取って変換結果を書く。答えが上位 4 候補に無い文も直せる
- 大きさは Cortex-A7 408 MHz の 1 スレッドで 1 変換 0.5 秒に収まる見積もりから決める
- 学習済みの重みは配らない。学習データ (CC BY-SA 4.0、ODC-BY) の条件が重みの配布に及ぶかが決着していないので、作り方だけを置く
- 推論は jamo-core に Rust で持つ。出力が CPU やコンパイラで変わらないよう、浮動小数の演算の順序を決め、exp と GELU を四則演算だけで計算する
- モデルファイルは 8 bit の重みを推論で読む並びのまま持ち、mmap で開く。モデルファイルが無ければ、変換は今までどおり動く
- モデルの出力は、文節分けごと採用する。出力を辞書で読みに位置合わせし、変換と同じ規則で文節に分け、各文節の第 1 候補にする
- 左文脈が無く 1 文節だけの読みと、使えない出力 (終わらない、文字表に無い文字、読みの書き落とし) には、モデルを使わない

| # | タスク | 成果物 |
|---|--------|--------|
| T220 ✓ | 候補を入力に取る小型変換モデルの作り方と実測 | `scripts/neural/`、doc/neural.md |
| T221 ✓ | SDOT の無い ARM 向けの 8 bit 実行と、命令数での速さの確認 | `scripts/neural/infer_neon.c`、doc/neural.md |
| T222 ✓ | jamo-core の 8 bit 推論とモデルファイル | `jamo-core/src/neural/`、`jamo model build / info / run` |
| T223 ✓ | 32 bit ARM (NEON) 向けの内積 | `jamo-core/src/neural/kernel_arm.rs`、cargo の `neon` feature、CI の `arm` ジョブ |
| T226 ✓ | 32 bit ARM の残りの f32 の計算 | 行列の積 (4 行の組、位置、32 列のループと、倍率と bias)、8 bit への丸め、正規化、GELU、出力の最大値探しを `kernel_arm.rs` に手で書いた。どの CPU でも動く実装は `kernel_plain.rs`。Cortex-A7 向けビルドの命令数は 1 変換の平均で 73.8M → 51.8M (`infer_neon.c` は 53.2M) |
| T224 ✓ | 変換への組み込み | モデルの出力を各文節の第 1 候補にする。`neural::align` (出力の読みへの位置合わせ)、`neural::Converter`、`Session::convert` と左文脈、C API の `jamo_engine_load_model` / `jamo_session_set_left_context`、`jamo convert / candidates --model`、`scripts/neural/bench_session.py` |
| T227 ✓ | 学習は、変換が出した第 1 候補をそのまま確定したときは記録しない | `Session::commit` / `commit_prefix` が記録するのは、選び直した文節と、学習済みの表層・文字種の変換を確定した文節だけ。モデルの出力をそのまま確定した読みが、次から左文脈によらず同じ表層になるのを防ぐ |
| T229 ✓ | 最後の層で、出力を使わない位置の計算を省く | プロンプトの最後以外の位置は、最後の層で key と value だけ計算する。出力は変わらない。積和は 1 変換の平均で 142.5M → 130.1M 回、Cortex-A7 向けビルドの命令数は 51.8M → 47.5M |
| T230 ✓ | 注意の計算を 32 bit ARM の命令列で書く | 1 つの head が見る全ての位置の内積 (`dots`) と重みつきの和 (`mix`)、重みの exp (`exp_sub`) を `kernel_arm.rs` に手で書いた。出力は変わらない。Cortex-A7 向けビルドの命令数は 1 変換の平均で 47.5M → 43.8M |
| T231 ✓ | 行列の積で、先の重みを先読みする | `kernel_arm.rs` の行列の積の内側のループに `pld` を入れた。出力は変わらない。DM250 の実機で、生成は 1 トークンあたり 10.2 ms → 8.7 ms |
| T232 ✓ | 実機 (DM250) で変換の時間を測る | doc/neural.md の「実機での時間」。1 文まるごとの変換は 1 問 1 プロセスの平均で 0.40 秒。読みが 20 文字より短ければほぼ 0.5 秒に収まり、40 文字以上は収まらない。2 文節ずつ変換する打ち方なら、左文脈が 40 文字あっても 605 回のうち 604 回が収まる。`jamo model run` は時間の合計も出す |
| T228 ✓ | 数文節ずつ変換する打ち方での採点 | `scripts/neural/bench_chunked.py`、doc/neural.md。短く切るほど下がるが、どの切り方でもモデルありがモデルなしより上 |
| T225 ✓ | fcitx5 からモデルを使う | 辞書と同じ場所の、同じ名前の `.model` を読む。左文脈は周辺テキストのカーソルの前、無ければ確定してきた文字列。`Session::reset` は左文脈を残す。E2E は `testjamo-badmodel` と、モデルがあるときだけの `testjamo-model` |

## Iter 9: 省メモリ辞書 (ゼロコピー v3) — T141-T149 完了 (2026-10-01)

状態: ゴール「mozc より省メモリ・高速で、変換精度は同等以上」(2026-10-01) を受けて
着手。v3 は実装済みで、.dict 83.5 → 19.3 MB、peak RSS 152.6 → 17.9 MB (ext4) /
9.5 MB (tmpfs 4KB ページ)、変換 15-25% 高速化、精度は不変 (doc/memory.md、doc/done.md)。
残りは T150 の少メモリ動作検証 (cgroup) と T151 の bit 符号化。

完了条件: 「省メモリ」の看板を実測で裏付ける。看板の定義は
**物理メモリが少ないデバイスでも動かせること** (本家とのサイズ比較はプロキシ指標)。

1. **少メモリ動作 (主 KPI)**: 物理メモリ制限下 (cgroup MemoryMax) で mozc 辞書構成の
   変換が完走する。目標は PRD の embedded 予算 **~2MB** (辞書はストレージに mmap)。
   届かない場合はワーキングセットの実測下限と理由を示し、看板の扱いを判断する
2. **サイズ (副 KPI)**: .dict ≤ 20MB (本家 mozc_server バイナリ 22.7MB 未満)。
   データ対データ (本家 dict+conn 16.87MB 未満) は v3.1 の符号化強化 (T151-) で追う
3. 変換精度・全テストのリグレッションなし

前提の整理:
- ゼロコピー + mmap の本質は「辞書全体 ≤ RAM」の要求を「変換時のワーキング
  セット ≤ RAM」に変えること。辞書は DM250 の SD 等ストレージに置ける
- WASM (CF DO) は mmap がなく全ロード必須。PRD の wasm 予算 6MB は軽量辞書
  ビルド (語彙削減) の領分で Iter 9 のスコープ外

### 設計方針 (実測根拠は doc/memory.md)

- v2 の問題: ロードで全エントリを String/Vec にヒープ展開 (ファイル 83.5MB → RSS 152MB)、
  terminal 35.1MB の 83% が非終端センチネル、表層バイトの 41% が読みから生成可能
- v3 はファイルレイアウト = メモリレイアウトのゼロコピー形式。エンジンは `&[u8]` を
  借用参照し、mmap は呼び出し側 (CLI / C API ホスト) の責務。core は no_std を維持
- サイズは scripts/estimate-v3.py で mozc 実データから事前検証済み (v3 合計 17.92MB)。
  素朴な積み上げ (27.2MB) では目標に届かず、以下の3点が必須:
  (1) 終端エントリ範囲の select 用エントリ境界 BitVec 化 (start 配列 3.0MB→0.2MB)、
  (2) 表層プールの可変長文字符号化 (高頻度224字=1B+残り2B、8.3→3.9MB)、
  (3) 接続行列例外の varint 圧縮 (3.6→2.7MB)

| # | タスク | 成果物 |
|---|--------|--------|
| T140 | dict info | scripts/dict-breakdown.py の Rust 化。`jamo dict info` でセクション内訳表示 |
| T141 ✓ | v3 フォーマット設計 | doc/dict-format.md v3: 終端フラグ BitVec + エントリ境界 BitVec (select で範囲)、(left,right,pos_type) 組の辞書化、8 バイト境界の TOC |
| T142 ✓ | v3 ライター/リーダー | bindict::build + BinDict::from_vec/open (整合性検証込み) + roundtrip テスト |
| T143 ✓ | エンジン借用辞書対応 | BinDict が Dictionary + ConnectionCost を実装。IpaDict はビルド専用に縮退、v2 (louds.rs / dict_stats.rs) は削除 |
| T144 ✓ | CLI/serve mmap ロード | memmap2 導入 (MADV_RANDOM)、bench-memory.py を C ランチャー + --shm に改修 |
| T145 ✓ | WASM / C API / IPC 追随 | wasm32 は from_vec、C API は open (mmap)、IPC サーバーは Arc<BinDict> |
| T146 ✓ | 恒等表層の格納省略 | 読みそのもの / カタカナと一致する表層をトークンの 2 bit にした |
| T147 ✓ | 接続行列圧縮 | 行ごと最頻値デフォルト + 例外 BitVec + コスト配列 (rank 1 回で O(1))。14.3→2.9MB。varint 案は参照にスキャンが要るので却下 |
| T148 ✓ | 読みの1バイト符号化 | 頻度上位 255 文字を 1 バイト、表にない文字は 0 + UTF-8 でエスケープ。ノード数 4.39M → 1.84M |
| T149 ✓ | 表層プール符号化 | 恒等除外 uniq 表層 (69.9万) を共有プール化し可変長文字符号化 (224 字 = 1B、7936 字 = 2B、残り 3B)。8.3→4.0MB |
| T150 | 少メモリ動作検証 | tmpfs 計測は bench-memory.py --shm で可能 (mozc 辞書で 9.5 MB)。cgroup MemoryMax 下の完走テストは memory コントローラのある環境で実施。rank 索引のブロックへのインターリーブでページ数削減を検討 |
| T151 | token/表層の bit 符号化 (v3.1) | combo ID の頻度順 Huffman + 同読み内 cost 差分 varint + 表層 Huffman。~15MB 見込みでデータ対データの本家超えを狙う。着手前に estimate で事前検証 |

実測: v3 合計 **19.3MB** (`jamo dict info data/mozc.dict`、見積もり 17.92MB との差は
rank 索引・select サンプルの内蔵 ~1.3MB)。内訳は doc/memory.md。
RSS = 変換時に触れたページ (mmap) + 作業領域。rank/select 索引はファイル内蔵で再構築なし

### 依存関係

```
T140 は独立
T141 → T142 → T143 → T144 → T145
T146, T147, T148, T149 は T142 以降で独立
T150 は T144 以降。T151 は T142 以降 (estimate 事前検証つき)
```

---

## 依存関係

```
Iter 0: T001 → T002 → T003

Iter 1: T010 → T011 → T012 → T013
                         └──→ T014

Iter 2: T020 → T023 → T026 → T027 → T030
        T021 ↗        ↑
        T022 ↗    T024 → T025
                  T027 → T028, T029
                  T030 → T031, T032, T033

Iter 3: T033 → T041 → T042 → T043
        T027 → T044 → T045, T046
               T042 → T045
                       T047
               T048

Iter 4: T050 → T051 → T052 → T053 → T054 → T055 → T056

Iter 5: T070 → T077 → T078 → T079 → T081 → T082 → T083
        T071 → T072 → T073 → T074 → T075 → T076
        T076 + T078 → T079
        T079 + T080 → T081
        T071 → T084
```

## 反復深化のルール

1. **各Iterは全レイヤーを薄く通す** — エンジン・CLI・API・WASMが毎回繋がる
2. **前のIterの設計を壊してよい** — done.md に「なぜ壊したか」を残す
3. **Iter内はトップダウン** — 結合テストから書き始めて、足りないものを作る
4. **完璧にしてから次に進まない** — 「動く」を確認したら次のIterへ
5. **学びを優先** — 「これは違った」と気づくことが最大の成果
