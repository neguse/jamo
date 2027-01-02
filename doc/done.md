# 完了ログ

<!--
エントリ形式:
### タスク名 ✓ (YYYY-MM-DD)
- やったこと: 変更内容
- 変更したファイル: ファイル一覧
- よかったこと: 再利用できる知見
- 判断: 設計判断、却下した代替案
- 残課題: 未完了の作業
-->

### T001: Cargo ワークスペース初期化 ✓ (2026-02-24)
- やったこと: jamo-core (lib) + jamo-cli (bin) ワークスペース作成。dict/lattice/viterbi モジュール骨格。PRD.md, CLAUDE.md, doc/, .githooks/ 初期化。
- 変更したファイル: Cargo.toml, jamo-core/**, jamo-cli/**, PRD.md, CLAUDE.md, doc/*, .githooks/pre-commit, .gitignore
- よかったこと: モジュールを最初から分けておくとテストが書きやすい
- 判断: edition = 2024 を採用。jamo-cli は jamo-core に依存する形にした
- 残課題: CI未設定、gitフック未有効化

### T002+T003: CI + gitフック ✓ (2026-02-24)
- やったこと: GitHub Actions CI (test + clippy + fmt)。git hooks path を .githooks に設定。
- 変更したファイル: .github/workflows/ci.yml, doc/done.md
- よかったこと: dtolnay/rust-toolchain + Swatinem/rust-cache の組み合わせが楽
- 判断: CI は ubuntu-latest のみ。Windows/macOS は需要が出てから追加
- 残課題: pre-commit フックの動作確認は Iter 1 で実コミット時に検証

### T010: ハードコード辞書 ✓ (2026-02-24)
- やったこと: Dictionary トレイト + HashMapDict 実装。test_dict() で10語のテスト辞書。common_prefix_search の7テスト。
- 変更したファイル: jamo-core/src/dict.rs
- よかったこと: char_indices() でUTF-8バイト境界を安全に扱える。ひらがなは1文字3バイト。
- 判断: common_prefix_search の戻り値を (バイト長, Vec<Entry>) にした。バイト長はラティスのノード位置に直接使える。
- 残課題: 品詞IDは仮の値。接続コスト行列はまだない。

### T011: ラティス + Viterbi デコーダ ✓ (2026-02-24)
- やったこと: Lattice::build (辞書→ラティス構築、BOS/EOS付き)。Viterbi decode (前進+後退で最適パス)。SimpleConnectionCost (仮の固定値)。トップレベル convert() 関数。16テスト。
- 変更したファイル: jamo-core/src/lattice.rs, jamo-core/src/viterbi.rs, jamo-core/src/lib.rs
- よかったこと: ends_at[byte_pos] でノードを管理する設計がシンプルで正しく動いた。BOS/EOSを通常ノードと同じ構造にしたので特殊処理が少ない。
- 判断: 接続コストは Iter 1 では固定0。品詞接続で「天気」vs「天+木」の問題が出るが、Iter 2 で対応。Lattice を mutable で渡す設計は Viterbi のコスト書き込みのため。
- 残課題: 接続コスト行列なし。N-best なし。文節伸縮なし。

### T012: jamo convert CLI ✓ (2026-02-24)
- やったこと: `jamo convert <text>` サブコマンド実装。CLI結合テスト3件。
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs
- よかったこと: env!("CARGO_BIN_EXE_jamo-cli") でバイナリパスを取得してサブプロセステストが簡潔に書ける。
- 判断: clap は入れずに std::env::args で十分。Iter 1 では最小限。
- 残課題: サブコマンド体系 (dict, serve) は後続タスク。

### T013: jamo serve HTTP API ✓ (2026-02-24)
- やったこと: axum で `GET /convert` + `GET /health`。`jamo serve --port N` サブコマンド。HTTP結合テスト2件 (curl + サブプロセス)。
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/src/serve.rs, jamo-cli/tests/serve_test.rs, jamo-cli/Cargo.toml
- よかったこと: reqwest の代わりに curl サブプロセスでテストしたらビルド時間が大幅に短縮。ServerGuard の Drop でサーバー確実停止。
- 判断: reqwest を dev-dependency に入れると依存が爆発するので curl でテスト。テストポートは18091,18092で分けて並列実行可能に。
- 残課題: N-best 未対応。ユーザー辞書API未実装。辞書はリクエストごとに生成している (共有化が必要)。

### T020: IPAdic パース ✓ (2026-02-24)
- やったこと: IpaDict 実装。IPAdic CSV (EUC-JP→UTF-8) + matrix.def のパース。カタカナ→ひらがな変換。Dictionary + ConnectionCost トレイト実装。convert_with_conn() 追加。21テスト。
- 変更したファイル: jamo-core/src/ipadic.rs, jamo-core/src/lib.rs, .gitignore
- よかったこと: 接続コスト行列を入れただけで「天木」→「天気」に改善された。IPAdicのmatrix.defは1316x1316=173万エントリだが読み込みは3秒弱。
- 判断: IPAdic のCSVを直接読む方式。辞書バイナリ化はT023で。EUC-JP→UTF-8変換は事前にiconvで実施（Rust側ではUTF-8前提）。data/ipadic/ は .gitignore。
- 残課題: 「今日」vs「教」の精度問題。辞書ロード3秒は遅い（バイナリ化が必要）。LOUDS trie 未実装。

### T021: CLI/HTTP を IPAdic に接続 ✓ (2026-02-24)
- やったこと: CLI と HTTP サーバーを IPAdic 辞書に接続。--dict オプション追加。Arc<IpaDict> でサーバー全体で辞書共有。CLI結合テスト4件、HTTP結合テスト2件を IPAdic 対応に更新。
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/src/serve.rs, jamo-cli/tests/cli_test.rs, jamo-cli/tests/serve_test.rs
- よかったこと: IPAdic + 接続コスト行列だけで「私は学生です」「東京に行きたい」「日本語を勉強する」が正しく変換された。Arc<IpaDict> でリクエスト間の辞書共有が簡潔に実現。
- 判断: load_dict() でデフォルトパス候補 (data/ipadic, ../data/ipadic) を順に試す設計。テストは IPAdic がない環境ではスキップ。curl サブプロセスでの HTTP テストを維持。
- 残課題: 「きょう」→「教」の精度問題。N-best 未対応。辞書バイナリ化未着手。

### T024: ビットベクトル rank/select ✓ (2026-02-24)
- やったこと: 簡潔ビットベクトル (BitVec) 実装。rank1/rank0/select1/select0 を O(1) で提供。大ブロック (256bit) + 小ブロック (64bit) + popcount 方式。11テスト。
- 変更したファイル: jamo-core/src/bitvec.rs, jamo-core/src/lib.rs
- よかったこと: from_bits() と from_raw() の2つのコンストラクタでテストと実用の両方が楽。rank/select の整合性テストで正しさを網羅的に検証できた。
- 判断: select は線形探索 (大ブロック内4ブロック)。LOUDS trie の用途では十分。BMI2 の PDEP/PEXT は WASM で使えないので不採用。
- 残課題: LOUDS trie (T025) で実際に使う。

### T025: LOUDS trie ✓ (2026-02-24)
- やったこと: LOUDS trie 実装。バイト単位の trie で UTF-8 文字列の共通接頭辞検索を行う。中間 trie を BFS で LOUDS ビット列に変換。BitVec の rank0/select0 でナビゲーション。10テスト。
- 変更したファイル: jamo-core/src/louds.rs, jamo-core/src/lib.rs
- よかったこと: node_bit_start(node) = select0(node-1)+1 と node_from_bit(pos) = rank1(pos)+1 の2関数で LOUDS ナビゲーションが完結する。バイト単位 trie なので UTF-8 を意識せず動作。
- 判断: ラベルは u8 (バイト値) で、ひらがな1文字 (3バイト) は trie の3段に展開される。エントリは別プールに持ち、terminal に (start, end) インデックスを格納。find_child は子の線形探索だが、ひらがなは0xe3始まりの3バイトなので分岐は少ない。
- 残課題: IpaDict への組み込み (T026)。

### T026: HashMap → LOUDS trie 差し替え ✓ (2026-02-24)
- やったこと: IpaDict の内部辞書を HashMap<String, Vec<Entry>> から LoudsTrie に差し替え。Dictionary トレイト実装は trie.common_prefix_search() に委譲。vocab_size/reading_count はロード時に計算して保持。全47テスト通過。
- 変更したファイル: jamo-core/src/ipadic.rs
- よかったこと: 差し替えがスムーズ。common_prefix_search の返り値型が同じなので Dictionary トレイト実装は1行で済んだ。IPAdic + 接続コストの変換結果も変化なし。
- 判断: HashMap をソートして LOUDS trie を構築。ロード時間はソート+構築分増えるが、検索時のメモリ効率が大幅改善。ロード時間改善は辞書バイナリ化 (T023) で対応。
- 残課題: メモリ使用量の計測 (HashMap 比較)。

### T023: 辞書バイナリフォーマット ✓ (2026-02-24)
- やったこと: LOUDS trie + 接続コスト行列のバイナリシリアライズ/デシリアライズ。`jamo dict build` サブコマンド。load_dict() でバイナリ辞書を優先ロード。roundtrip テスト。
- 変更したファイル: jamo-core/src/ipadic.rs, jamo-core/src/bitvec.rs, jamo-core/src/louds.rs, jamo-cli/src/main.rs
- よかったこと: CSV ロード 3.76秒 → バイナリロード 0.19秒 (約20倍高速化)。バイナリサイズ 18.8MB。BitVec は blocks+len だけ保存して rank テーブルは再構築。
- 判断: リトルエンディアン固定。magic "JAMO" + version 1 のヘッダ。terminal は u32::MAX をセンチネルに。エントリの surface は可変長 (u16 length prefix)。mmap は将来課題。
- 残課題: バイナリサイズ 18.8MB は大きい (接続コスト行列だけで 3.5MB)。圧縮やエントリのデデュプは後のIter。

### T029: N-best 候補 ✓ (2026-02-24)
- やったこと: Segment に candidates フィールド追加。decode_nbest() で Viterbi 最適パスの各セグメントに対し、同区間の全候補を word_cost 順に返す。convert_nbest() トップレベル API。HTTP API の n パラメータが実際に機能するように更新。7テスト (既存4+新規3)。
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/lib.rs, jamo-cli/src/serve.rs
- よかったこと: Viterbi の forward pass はそのまま。候補収集はラティスの ends_at[end] を走査するだけで追加コスト最小。API の `candidates: vec![s.surface.clone()]` を `s.candidates.clone()` に変えるだけで HTTP 側も完了。
- 判断: 「同じ区間の候補」方式 (各セグメントの読みが同じ他の表層形を列挙)。フルパス N-best (異なるセグメンテーション) は複雑なので見送り。surface は Viterbi 選択のものを使い、candidates の先頭に配置。
- 残課題: フルパス N-best は未対応。

### T027: 連文節変換 ✓ (2026-02-24)
- やったこと: Entry に pos_type (Content/Function) 追加。IPAdic CSV の品詞フィールドから自立語/付属語を分類。Viterbi 結果を文節 (Clause) 単位にグルーピング。文節候補は各単語の代替候補を組み合わせて生成。HTTP API を文節単位のレスポンスに変更。バイナリフォーマット v2 (pos_type 追加)。6テスト新規 (classify_pos, clauses_kyouha, clauses_kyouha_tenki_desune, clauses_candidates, clauses_single_content, clauses_with_ipadic)。
- 変更したファイル: jamo-core/src/dict.rs, jamo-core/src/lattice.rs, jamo-core/src/viterbi.rs, jamo-core/src/ipadic.rs, jamo-core/src/louds.rs, jamo-core/src/lib.rs, jamo-cli/src/serve.rs
- よかったこと: 品詞分類のルールがシンプル (助詞/助動詞/非自立→Function, それ以外→Content)。group_clauses() はセグメント列の後処理で、Viterbi 本体に手を入れずに済んだ。
- 判断: 品詞タイプは2値 (Content/Function) で十分。接頭詞は Content 扱い (新文節開始)。文節候補は単語代替の組み合わせ方式 (再Viterbi方式は複雑なので見送り)。バイナリ v2 で後方互換を切った (pre-1.0)。
- 残課題: 文節伸縮 (T028) 未実装。フルパス N-best による文節候補は未対応。

### T028: 文節伸縮 ✓ (2026-02-24)
- やったこと: resize_boundaries() で文節境界を文字単位で伸縮。convert_with_boundaries() で文節境界を指定して変換。HTTP API に GET /resize エンドポイント追加。伸ばして次の文節がなくなる場合は統合。5テスト新規 (resize_extend, resize_shrink, resize_boundary_limits, convert_with_boundaries, resize_and_reconvert)。
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/lib.rs, jamo-cli/src/serve.rs
- よかったこと: boundaries (バイト位置配列) をクライアントとやり取りする設計がシンプル。各文節を独立に Viterbi 変換するのでパフォーマンスもよい。
- 判断: 文字単位の伸縮 (ひらがな1文字=3バイト)。最後の文節は伸縮不可 (入力末尾に固定)。文節が完全に吸収される場合は統合 (boundary を remove)。
- 残課題: フルパス N-best 未対応。

### T030: 精度テスト ✓ (2026-02-24)
- やったこと: 52文のテストコーパス作成。文一致率・文字精度・Top-N の3指標を計測。回帰検出の閾値設定。jamo-core/tests/accuracy_test.rs に2テスト。
- 変更したファイル: jamo-core/tests/accuracy_test.rs
- よかったこと: ベースライン計測で改善すべき点が明確になった。短い単語 (2-3文字) が特に弱い。文としては半分弱が正解。
- 判断: 文一致率 48.1%、文字精度 69.1% (IPAdic + Viterbi, bigram LM なし)。閾値は文一致率 40%、文字精度 60% (回帰検出用)。短い単語の精度が低いのは接続コスト行列だけでは文脈が不足するため。
- 残課題: bigram LM (T022) で精度改善。コーパス拡充。

### T041/T042: CF Worker + Durable Object ✓ (2026-02-24)
- やったこと: jamo-core に wasm feature 追加 (wasm-bindgen, serde, serde_json)。JamoEngine WASM バインディング (convert, resize)。jamo-worker/ プロジェクト新規作成: CF Worker ルーター + Durable Object (WASM エンジン + R2 辞書ロード)。
- 変更したファイル: jamo-core/Cargo.toml, jamo-core/src/lib.rs, jamo-core/src/ipadic.rs, jamo-core/src/wasm.rs (新規), jamo-worker/ (新規: index.ts, do.ts, wrangler.toml, tsconfig.json, package.json, wasm.d.ts)
- よかったこと: wasm-pack --target web で 144KB の WASM バイナリ。wrangler dry-run で 157KB バンドル。CF Workers から .wasm を直接 import して init() に渡す方式が動作。
- 判断: Durable Object でユーザーごとにエンジンインスタンスを分離。辞書は R2 バケットに格納し、DO 初回リクエスト時にロード (lazy init)。認証は簡易実装 (Bearer トークン = user_id)。
- 残課題: wrangler deploy (R2バケット作成+辞書アップロード要)。SQLite ユーザー辞書 (T044)。

### T043: WebSocket ✓ (2026-02-24)
- やったこと: Durable Object に WebSocket エンドポイント (/ws) 追加。state.acceptWebSocket() で CF の Hibernation API 対応。JSON メッセージで convert/resize をリアルタイム処理。リクエスト ID で応答を対応付け。
- 変更したファイル: jamo-worker/src/do.ts
- よかったこと: Durable Object の webSocketMessage/webSocketClose ハンドラで WebSocket ライフサイクルが簡潔に実装できた。HTTP と WebSocket で同じ ensureEngine() を共有。
- 判断: メッセージ形式は `{ type: "convert"|"resize", id?: string, ... }`。id フィールドでリクエスト・レスポンスの対応付け。バイナリメッセージは非サポート (テキスト JSON のみ)。
- 残課題: 再接続時の状態復元。heartbeat/ping-pong。

### T044: 学習テーブル ✓ (2026-02-24)
- やったこと: DO の SQLite ストレージに user_history テーブル追加。ユーザーの変換確定 (commit) を記録し、次回変換時に候補順位を調整。LRU で上限 10,000 エントリ。HTTP POST /commit + WebSocket commit メッセージ対応。
- 変更したファイル: jamo-worker/src/do.ts, jamo-worker/wrangler.toml
- よかったこと: `new_sqlite_classes` で SQLite バックエンドに切り替えるだけで sql.exec() が使える。候補の reorder は TypeScript 側で WASM 結果を後処理する方式がシンプル。
- 判断: 学習データは WASM エンジンに渡さず TypeScript 側で候補の並べ替えのみ。スキーマは (yomi, surface) を主キーに count + last_used で LRU 管理。ON CONFLICT で UPSERT。
- 残課題: 学習データのエクスポート/インポート。

### T045: ユーザー辞書 API ✓ (2026-02-24)
- やったこと: SQLite user_dict テーブル追加。HTTP API: POST /dict/add, /dict/remove, GET /dict/list, POST /dict/import。WebSocket: dict.add, dict.remove, dict.list メッセージ。変換時にユーザー辞書の候補を注入 (injectUserDict)。
- 変更したファイル: jamo-worker/src/do.ts
- よかったこと: ユーザー辞書の候補は candidates の先頭に unshift するだけで優先表示。学習テーブルの reorder と組み合わせて、ユーザー登録単語は常に上位に来る。
- 判断: user_dict は (yomi, surface) を PK にシンプルな構造。import はバッチ INSERT。WASM エンジンに注入するのではなく、TypeScript 側で候補リストに追加する方式。
- 残課題: ユーザー辞書のエクスポート。品詞指定の対応。

### T046: 予測変換 ✓ (2026-02-24)
- やったこと: LOUDS trie に prefix_search (DFS でサブツリー列挙) 追加。IpaDict.prefix_search() 公開。WASM に predict() メソッド追加。DO に /predict エンドポイント + WebSocket predict メッセージ。ユーザー辞書・履歴からも LIKE prefix% で予測候補追加。
- 変更したファイル: jamo-core/src/louds.rs, jamo-core/src/ipadic.rs, jamo-core/src/wasm.rs, jamo-worker/src/do.ts
- よかったこと: LOUDS trie の構造を活かしてプレフィクスノードまで辿り→DFS で子孫を列挙する方式がシンプル。重複除去は HashSet で O(n)。ユーザー辞書/履歴の候補をシステム辞書候補と統合。
- 判断: limit パラメータで結果数を制限 (DFS 打ち切り)。ユーザー候補をシステム候補より優先 (先頭に配置)。cost=0 でユーザー候補を返す (実コストはユーザー辞書にないため)。
- 残課題: 予測候補のスコアリング改善 (頻度・文脈)。

### T048: C API (cbindgen) ✓ (2026-02-24)
- やったこと: capi.rs に `extern "C"` 関数群を実装。cbindgen で jamo.h 自動生成。jamo_engine_open/free, jamo_convert, jamo_predict, jamo_string_free の5関数。JSON 文字列で結果を返す方式。
- 変更したファイル: jamo-core/src/capi.rs (新規), jamo-core/src/lib.rs, jamo-core/cbindgen.toml (新規), jamo-core/include/jamo.h (新規)
- よかったこと: cbindgen が不透明型 (opaque struct) と関数シグネチャを自動生成。手動の JSON 構築で serde_json 依存を避けた。cdylib で 497KB の共有ライブラリ。
- 判断: WASM の JamoEngine と名前衝突を避けるため C API 側は JamoCEngine。JSON で結果を返す方式は言語非依存で扱いやすい。safety doc は全 unsafe 関数に記載。
- 残課題: resize の C API 追加。エラー情報の取得 API。

### T047: ドメイン辞書切り替え ✓ (2026-02-24)
- やったこと: `?domain=X` パラメータで辞書を切り替え。R2 から `{domain}.dict` をロード。ドメインごとにエンジンをキャッシュ (Map)。WASM 初期化は1回のみ。HTTP/WebSocket 全エンドポイント対応。
- 変更したファイル: jamo-worker/src/do.ts
- よかったこと: Map<domain, WasmEngine> でドメインごとにキャッシュする設計がシンプル。WASM 初期化は1回で済み、辞書のみドメインごとにロード。
- 判断: デフォルトは "ipadic"。R2 のキー命名は `{domain}.dict`。ドメイン辞書の作成自体はユーザー側の責任 (jamo dict build + R2 アップロード)。
- 残課題: ドメイン辞書の管理 API (一覧・削除)。

### T050: ベンチマークスイート ✓ (2026-02-24)
- やったこと: criterion ベンチマーク。convert (short/medium/long/complex)、dict_load、prefix_search (1/2/3char) の3グループ。
- 変更したファイル: jamo-core/Cargo.toml, jamo-core/benches/convert_bench.rs (新規)
- よかったこと: 変換レイテンシ: 短文10µs, 中文87µs, 長文99µs, 複雑123µs。prefix_search 1-2µs。辞書ロード 64ms。十分なパフォーマンス。
- 判断: criterion の html_reports feature で詳細なレポート出力。辞書が見つからない場合はスキップ。
- 残課題: メモリ使用量計測。regression detection (CI統合)。

### T051: 精度評価基盤 ✓ (2026-02-24)
- やったこと: T030 の精度テストをカテゴリ別評価に拡充。10カテゴリ (NounPhrase, Adjective, VerbConjugation, Polite, Daily, Place, Time, Complex, ShortVerb, ShortNoun) に分類。カテゴリ別の正解率を出力。
- 変更したファイル: jamo-core/tests/accuracy_test.rs
- よかったこと: カテゴリ別精度で弱点が明確に: VerbConjugation/Place/Time は 100%、Adjective 0%、ShortNoun 30%。カタカナ変換の問題が主要な失敗パターン。
- 判断: Category enum で構造化。テストケースを TestCase struct に統一。既存の回帰閾値 (文一致≥40%, 文字精度≥60%) は維持。
- 残課題: カテゴリ別の回帰検出。コーパス拡充。

### T053: API 仕様確定 ✓ (2026-02-24)
- やったこと: OpenAPI 3.0.3 仕様書を doc/api.yaml に作成。全エンドポイント (convert, resize, predict, commit, dict/add, dict/remove, dict/list, dict/import, ws, health) を定義。スキーマ (ConvertResponse, PredictResponse)、認証 (Bearer, query param) も記載。
- 変更したファイル: doc/api.yaml (新規)
- よかったこと: 全エンドポイントを一箇所にまとめたことで実装との乖離を検出しやすい。components/schemas でレスポンス型を共有。
- 判断: YAML 形式で OpenAPI spec を記述。WebSocket はパス定義+description でメッセージ形式を文書化。
- 残課題: バリデーションツール (swagger-cli validate) の CI 統合。

### T054: 辞書フォーマット確定 ✓ (2026-02-24)
- やったこと: doc/dict-format.md にバイナリ辞書フォーマットの仕様書を作成。Header, LOUDS BitVec, Labels, Terminal, Entries, Connection Matrix, Stats の各セクションのバイトレイアウトを詳細に記載。変更履歴 (v1→v2) も文書化。
- 変更したファイル: doc/dict-format.md (新規)
- よかったこと: ipadic.rs の write_binary/read_binary の実装と1:1で対応する仕様書。他言語での実装参照としても使える。
- 判断: Markdown + テーブルで記述。コードとの対応を明示するためセクション順を実装の書き込み順に合わせた。
- 残課題: フォーマットのバリデーションツール (magic + version チェック CLI)。

### T052: NEologd統合 — 辞書マージ機能 ✓ (2026-02-24)
- やったこと: IpaDict::load_merge() メソッドを追加。ベースIPAdicディレクトリ + 追加CSV (ファイル/ディレクトリ) をマージして辞書を構築。CLI に `jamo dict merge --base <dir> --extra <path>... -o <output>` コマンドを追加。ipadic.rs をリファクタリングし parse_csv_dir / build_from_entries ヘルパーを抽出。
- 変更したファイル: jamo-core/src/ipadic.rs, jamo-cli/src/main.rs
- よかったこと: NEologd等のCSVはIPAdicと同一形式なので、既存パーサーをそのまま再利用。matrix.defはベースを使用するため品詞IDの整合性が保たれる。load()も内部でparse_csv_dir/build_from_entriesを再利用し重複なし。
- 判断: merge専用の別メソッドにした。load()のシグネチャ変更は既存テストへの影響大。追加CSV側にmatrix.defは不要(ベースを使用)。
- 残課題: NEologd CSV の自動ダウンロード/ビルドスクリプト。

### T055: ドキュメント ✓ (2026-02-24)
- やったこと: README.md を作成。クイックスタート (ビルド・CLI変換・HTTPサーバー・辞書マージ)、HTTP APIリファレンス、WASM/C API/CF Workers デプロイ手順、プロジェクト構成、パフォーマンス表を記載。
- 変更したファイル: README.md (新規)
- よかったこと: 既存の doc/api.yaml, doc/dict-format.md への参照で詳細は委譲し、README は概要+クイックスタートに集中。
- 判断: README 1ファイルに集約。APIガイド・辞書ビルドガイドは README のセクションとして十分な粒度で記載し、別ファイルにはしない。
- 残課題: CONTRIBUTING.md (コントリビューションガイド)。

### T056: 1.0 リリース準備 ✓ (2026-02-24)
- やったこと: jamo-core/jamo-cli のバージョンを 0.1.0 → 1.0.0 に更新。Cargo.toml に crates.io 用メタデータ (description, license, repository, keywords, categories) を追加。MIT LICENSE ファイルを作成。doc/current.md を 1.0 最終状態に更新。
- 変更したファイル: jamo-core/Cargo.toml, jamo-cli/Cargo.toml, LICENSE (新規), doc/current.md, doc/done.md
- よかったこと: Iter 0〜4 の全タスクが完了。68テスト全通過の状態で 1.0 を迎えられた。
- 判断: crates.io publish と git tag は手動で行う (CI/CD 未構築のため)。Cargo.toml の準備のみ自動化。
- 残課題: `cargo publish`, `git tag v1.0.0`, GitHub Release 作成。

### T070-T084: Windows IME (Iter 5) ✓ (2026-02-24)
- やったこと: jamo-core にローマ字→ひらがな変換 FSM (romaji.rs) を追加。jamo-ime crate を新規作成し、Windows TSF COM DLL として IME 全体を実装。Platform 非依存の状態マシン (composition.rs) + Windows 専用 TSF コード (#[cfg(windows)] ゲート)。GHA に Windows CI ジョブ追加。
- 変更したファイル:
  - jamo-core/src/romaji.rs (新規), jamo-core/src/lib.rs
  - jamo-ime/ (新規crate): Cargo.toml, src/lib.rs, src/globals.rs, src/composition.rs, src/class_factory.rs, src/text_service.rs, src/edit_session.rs, src/display_attribute.rs, src/engine.rs, src/candidate_ui.rs, src/registry.rs
  - Cargo.toml (workspace members)
  - .github/workflows/ci.yml (Windows ジョブ追加)
  - doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: composition.rs を Platform 非依存にした設計が良い。Linux 上で 16 テストを実行可能。romaji.rs も完全に Platform 非依存で 35 テスト。windows-rs 0.62 では implement マクロが windows-core 経由で自動的に使える (features に指定不要)。
- 判断: All-Rust (windows-rs) アプローチを採用。jamo-core を直接 Rust ライブラリとして呼び出すため JSON/C API 不要。ローマ字変換は MS-IME 方式 (nn は両方消費して「ん」を確定)。辞書なしのフォールバック (engine.rs の Option<IpaDict>) で起動だけはできる設計。
- 残課題: Windows 実機テスト (regsvr32 → メモ帳)。辞書同梱インストーラー。edit_session.rs の StartComposition で CompositionSink の受け渡しが todo!() のまま。

### T085+T086: IME マルチプロセス化 + デプロイスクリプト ✓ (2026-02-24)
- やったこと:
  - Phase A: `scripts/deploy-ime.ps1` を作成。DLL リネーム→コピー→explorer 再起動でデプロイ1コマンド化。
  - Phase B: IME をマルチプロセス方式に変更。TSF DLL を IPC クライアント化し、変換ロジックを `jamo serve --ime` 別プロセスに分離。
    - jamo-core に `ipc` feature + `ipc.rs` モジュール追加 (IPC プロトコル型定義、NDJSON形式)
    - ConvertResult/Clause/Segment に serde derives 追加 (ipc feature ゲート)
    - jamo-cli に `ime_server.rs` 追加 (Named Pipe (Windows) / Unix Socket (Linux) サーバー)
    - jamo-cli の `serve --ime` サブコマンド追加
    - jamo-ime の engine.rs を IPC クライアントに完全書き換え (辞書ロード削除、Named Pipe 接続)
    - IPC 未接続時はフォールバック (ひらがなをそのまま返す)、自動再接続機能付き
- 変更したファイル:
  - scripts/deploy-ime.ps1 (新規)
  - jamo-core/Cargo.toml, jamo-core/src/lib.rs, jamo-core/src/viterbi.rs, jamo-core/src/ipc.rs (新規)
  - jamo-cli/Cargo.toml, jamo-cli/src/main.rs, jamo-cli/src/ime_server.rs (新規)
  - jamo-ime/Cargo.toml, jamo-ime/src/engine.rs, jamo-ime/src/text_service.rs
  - doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
  - NDJSON プロトコルはシンプルで実装が容易。BufReader/read_line で十分。
  - `#[cfg_attr(feature = "ipc", derive(serde::Serialize, serde::Deserialize))]` で既存型を非侵入的に拡張できた。
  - IPC 型を jamo-core に置くことでクライアント/サーバー間の型不整合を排除。
  - DLL 側は RefCell<Option<IpcConnection>> で single-threaded COM と相性良い。
- 判断:
  - Named Pipe (Windows) + Unix Socket (Linux) を選択。TCP localhost も可能だが、Named Pipe はセキュリティ的に優れ (ACL 制御可)、パイプ名で識別が容易。
  - IPC プロトコルは JSON (NDJSON)。バイナリは速いが、デバッグ容易性と開発効率を優先。
  - DLL 側の辞書ロードを完全削除。サーバー側に辞書を集約することで DLL サイズ削減 + ロード時間短縮。
  - Mozc/azooKey 等の先行 IME と同じマルチプロセスパターンを採用。
- 残課題: Windows 実機テスト。IPC タイムアウト設定。サーバー自動起動 (DLL からサーバープロセスを起動)。

### C API 拡張: jamo_resize + jamo_romaji_* ✓ (2026-08-18)
- やったこと:
    - capi.rs に文節伸縮 `jamo_resize` を追加 (resize_boundaries → try_convert_with_boundaries を convert と同じ JSON で返す)
    - RomajiConverter の C API `jamo_romaji_new/free/feed/backspace/flush/pending/reset` と `JAMO_BACKSPACE_*` 定数を追加
    - convert の JSON 生成を `convert_result_to_json` に共通化
    - cbindgen 設定に JamoCRomaji (jamo_romaji_t) を追加しヘッダ再生成
    - capi テスト 5 件追加 (romaji 3 + 実辞書での convert/resize e2e 2)
- 変更したファイル: jamo-core/src/capi.rs, jamo-core/cbindgen.toml, jamo-core/include/jamo.h, doc/current.md, doc/done.md
- よかったこと: HTTP /resize と同じ流れ (resize → 再変換) を C API でも踏襲し、応答 JSON を convert と共通化できた
- 判断:
    - DM250 組み込み (lite-dm2x) は単一プロセスで使うため、IPC (ime_server) ではなく in-process C API を選択
    - romaji の状態は不透明ハンドルで保持 (グローバル状態を避け、複数インスタンス可)
    - boundaries はカンマ区切り文字列で受ける (HTTP API のパラメータ表現と揃え、C の配列受け渡しを避ける)
    - engine 系テストは ../data/ipadic.dict が無ければ skip (既存 test_convert_with_ipadic と同じ流儀)
- 残課題: 学習・ユーザー辞書は core 未実装 (DM250 は当面無学習で使う)

### T130 候補ランキング接続コスト算入 + Top-5 メトリクス実測化 ✓ (2026-08-18)
- やったこと:
    - decode_nbest の同区間候補の順位付けを word_cost 単独から文脈込みコスト (total_cost + 次パスノードへの接続コスト) に変更
    - 同一表層の品詞違いエントリが候補に重複して並ぶバグを修正 (表層で dedup してからスコア順ソート)
    - accuracy_test の Top-5 メトリクスを実測化 (従来は candidates を検査しておらず Top-1 と同値を報告していた)。「各文節の上位5候補から選んで期待文に到達できるか」を再帰で判定
    - Top-5 到達率の回帰閾値 (60%) を追加
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, jamo-core/tests/accuracy_test.rs, doc/current.md, doc/done.md
- よかったこと: Viterbi 前進パスで全ノードに計算済みの total_cost をそのまま候補スコアに流用でき、追加コストは接続行列引き1回のみ
- 判断:
    - 候補スコアは「BOS からそのノードまでの最良コスト + 次パスノードへの接続コスト」とした。前ノード固定の局所スコアより、上流の分割違いも織り込める
    - Top-1 (48.1%) はこの変更では動かない (最良パス自体は不変)。実測 Top-5 到達率は 75.0% → 78.8%
- 残課題: 到達不能 11 件 (かく→書く が候補圏外等) は単語コスト再推定 (T132) の領分

### T131 かな/カナ フォールバック候補 + 境界変換の候補生成修正 ✓ (2026-08-18)
- やったこと:
    - 文節候補列の末尾に読みのひらがな/カタカナを重複なしで常に追加 (group_clauses と try_convert_with_boundaries の両経路)
    - try_convert_with_boundaries の候補生成を修正: 複数の内部文節を含む境界区間で部分スパンの候補文字列がそのまま並んでいた (選ぶと文節の残りが消える)。内部文節1つを置換した全スパンのバリエーションに変更
    - テスト4件追加 (フォールバック2経路、重複なし、全スパン置換の回帰)
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, doc/current.md, doc/done.md
- よかったこと: フォールバック追加で境界変換経路の部分スパン混入バグが顕在化し、同時に修正できた
- 判断:
    - フォールバックは候補列の末尾 (最低優先)。カタカナ語の第1候補化は T132 (単語コスト再推定) の領分で、ここでは「必ず選べる」ことだけ保証する
    - カタカナ恒等表層へのペナルティ案は Iter 8 設計決定の通り却下済み (コーヒー/珈琲問題)
- 残課題: 52文コーパスでは Top-5 到達率は不変 (78.8%)。効果は辞書にない語・カタカナ語入力時の UX で、コーパスにそのケースを足すのは T132 と同時に行う

### T133 セッション型 C API v2 ✓ (2026-08-18)
- やったこと:
    - jamo-core/src/session.rs 新設: 入力→変換→候補選択→伸縮→確定の状態機械 (Session)。辞書は保持せず操作の引数で受け取る (状態とロジックの分離)。テスト16件
    - capi.rs を全面書き換え: JSON 返しのステートレス API (jamo_convert/jamo_resize/jamo_predict/jamo_romaji_*/jamo_string_free) を廃止し、jamo_session_* (21関数) に刷新。文字列は セッション内バッファ返しで呼び出し側の解放不要
    - エラーコード導入 (JAMO_OK/JAMO_ERR/JAMO_ERR_STATE/JAMO_ERR_INDEX/JAMO_ERR_RESIZE/JAMO_ERR_EMPTY)
    - cbindgen.toml 更新 + jamo.h 再生成、README / PRD の C API 節を v2 に同期
    - jamo-core を 2.0.0 に (破壊的変更のためメジャーバンプ)
- 変更したファイル: jamo-core/src/session.rs (新規), jamo-core/src/capi.rs, jamo-core/src/lib.rs, jamo-core/cbindgen.toml, jamo-core/include/jamo.h, jamo-core/Cargo.toml, README.md, PRD.md, doc/current.md, doc/done.md, doc/tasks.md
- よかったこと: lite-dm2x の ime.lua が自前実装していた状態管理 (state/kana/clauses/boundaries/focus/sel + 手書き JSON デコーダ75行) がセッションに丸ごと対応し、シム側の設計検証に使えた
- 判断:
    - モデル操作 API に徹し、キーイベント処理を入れない (キー方針は lite-dm2x の ime.lua、Windows の composition.rs などホスト側の責務)
    - 返却文字列の寿命は「同じセッションへの次の呼び出しまで」。Lua バインディング (lua_pushstring が即コピー) とも C 呼び出し側とも相性が良く、malloc/free 往復を排除できる
    - engine はセッション生成時に束縛 (毎回渡すより誤用しにくい)。寿命規約はヘッダの Safety に明記
    - JSON API は残さない (CLAUDE.md: 互換 shim を作らない。HTTP/WASM は Rust API 直叩きで無関係)
- 残課題: lite-dm2x 側の追随 (api_jamo.c / ime.lua / abi_smoke.c)。commit 学習 (T134) をセッションに載せる。jamo-ime (Windows) の composition.rs を core Session ベースに寄せる統合。capi.rs 607行 (YELLOW) の分割検討

### T134 commit 学習 ✓ (2026-08-18)
- やったこと:
    - jamo-core/src/learning.rs 新設: 読み→確定表層の LRU (LearningStore、容量1024)。TSV でファイル永続化。テスト7件
    - Session::convert/resize が Option<&LearningStore> を受け、学習済み表層を文節候補の先頭へ (候補になければ挿入)。commit(Option<&mut LearningStore>) で各文節の (読み→確定表層) を記録
    - C API: エンジンが RefCell<LearningStore> を保持し全セッションで共有。jamo_session_convert/resize/commit に自動配線。jamo_engine_save_user_data / jamo_engine_load_user_data を追加しヘッダ再生成
    - セッション学習テスト2件 + capi 学習フローのテスト1件 (別セッションへの学習反映と保存/読込)
- 変更したファイル: jamo-core/src/learning.rs (新規), jamo-core/src/session.rs, jamo-core/src/capi.rs, jamo-core/src/lib.rs, jamo-core/include/jamo.h, doc/current.md, doc/done.md
- よかったこと: Session が辞書非保持の設計だったので、学習も引数渡しで自然に入り core は入出力レスのまま保てた
- 判断:
    - 記録は確定した全文節 (選択変更の有無を問わず)。ユーザーが受け入れた変換は正例であり、LRU 上限があるので肥大しない
    - 学習表層が候補にない場合も先頭に挿入する (この読みで過去に確定した文字列なので提示してよい)
    - ストアはエンジン単位 (C API)。複数セッションで学習を共有し、永続化パスはホストが与える
    - 線形走査の Vec 実装 (容量1024で µs オーダー、HashMap+順序管理の複雑さに見合わない)
- 残課題: serve (HTTP/DO) への学習配線は別タスク (PRD の /commit)。jamo-ime (Windows) は IPC サーバー側への配線が必要

### 「省メモリ」看板を下ろし Iter 9 をバックログ化 ✓ (2026-08-19)
- やったこと: README の特徴から「省メモリ」を外し「小さいエンジン (WASM 144KB)」に置き換え。Iter 9 をバックログに変更し、tasks.md に状態と「完了が看板を掲げ直す条件」を記載。
- 変更したファイル: README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 実測基盤 (bench-memory.py / dict info / estimate-v3.py) と v3 設計検証が資産として残り、着手判断を数字でできる状態でバックログ化できた
- 判断: 現行ユースケース (デスクトップ IME、CF DO 128MB 内、DM250 RAM 1GB で実機動作中) は現状メモリで動いており短期の削減必要なし (ユーザー確認)。看板は「ポータブル」に一本化し、「省メモリ」は Iter 9 完了時に実測をもって掲げ直す
- 残課題: repo public 化の残手順 (ユーザー実行): push → visibility 切替 → interaction limits 設定

### 省メモリの定義確立 (Iter 9 完了条件の再構成) ✓ (2026-08-19)
- やったこと: 「省メモリ」の看板の定義を「物理メモリが少ないデバイスでも動かせること」と確立 (ユーザー決定。言えないなら看板を下ろす)。Iter 9 の主 KPI を cgroup MemoryMax 下での変換完走 (目標 PRD embedded 予算 ~2MB、辞書はストレージに mmap) に再構成し、サイズは副 KPI に。T150 (少メモリ動作検証) と T151 (v3.1 bit 符号化、データ対データの本家超え) を追加。
- 変更したファイル: doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 勝利条件の議論が「何と比べるか」から「どの環境で動くか」に転換し、PRD のメモリ予算と Iter 9 の目標が一本化された
- 判断: 本家とのサイズ競争はプロキシ指標。mmap ゼロコピーの本質は「辞書全体 ≤ RAM」の要求を「変換時ワーキングセット ≤ RAM」に変えることで、看板の可否は T150 の実測で判定する。WASM は mmap がなく全ロード必須のため、PRD の wasm 予算 6MB は軽量辞書ビルドの領分として Iter 9 から切り離した
- 残課題: 主 KPI ~2MB に実測で届かない場合の看板判断 (T150 で下限の evidence を出す)

### mozc_server 22.7MB の内訳検証 ✓ (2026-08-19)
- やったこと: 比較基準「本家 22.7MB」の中身を一次情報で検証。readelf の ELF セクション実測 (コード .text 2.9MB / .rodata 19.2MB)、埋め込み dataset の magic 確認、TOC (protobuf DataSetMetadata) のパースで46チャンクの内訳を取得し doc/memory.md に記録。
- 変更したファイル: doc/memory.md, doc/done.md
- よかったこと: dataset TOC が protobuf の単純な繰り返しで、アンカーなしでもエントリ単位のパターンマッチで回収できた。チャンク合計 18.9MB が .rodata 19.2MB と整合し検証が閉じた
- 判断: jamo 同等機能のデータは dict 14.65 + conn 2.22 = 16.87MB。v3 見積もり 17.92MB は「バイナリ全体 22.7MB に勝つ」条件は満たすが「データ対データ」では 1.05MB 及ばない — 勝利条件の解釈をユーザーに確認する
- 残課題: 勝利条件の確定 (バイナリ比較 or データ対データ)。後者なら token/表層の bit 単位符号化の追加検討が必要

### v3 サイズの事前検証 (勝算判定) ✓ (2026-08-19)
- やったこと: scripts/estimate-v3.py を追加し、v3 各施策のサイズを mozc 実データで厳密見積もり。素の T141-T149 積み上げは 27.2MB で目標 (.dict ≤ 20MB) に届かないと判明。エントリ境界 BitVec 化・表層の可変長文字符号化・行列例外 varint の3施策を追加して 17.92MB を確認し、tasks.md の設計方針と成果物を実測値で更新。
- 変更したファイル: scripts/estimate-v3.py (新規), doc/memory.md, doc/tasks.md, doc/done.md
- よかったこと: trie ノード数を「ソート済みキーの LCP 法」で構築なしに算出でき、v2 実ノード数と一致して手法を検証できた。設計前のシミュレーションで「作ってから届かない」を回避
- 判断: 表層は trie 化 (4.0MB) と可変長文字符号化 (3.9MB) が同等サイズ → 実装と復元が単純な符号化を採用。読み1バイト符号化のノード削減は 41.9% (1/3 ではない: UTF-8 の先頭バイトは既に共有されていた)。読み文字種 255 は1バイト上限ぎりぎりでエスケープ設計を T148 に明記
- 残課題: T141 設計に3施策を織り込む。estimate-v3.py は v3 実装後に dict info 実測へ役目を譲り削除する

### T140 dict info ✓ (2026-08-19)
- やったこと: jamo-core に dict_stats モジュール新設 (バイナリ v2 のセクション走査)。CLI に `jamo dict info <dict>` サブコマンド追加。テスト4件 (core: セクション合計整合・不正 magic・切断/末尾余剰、CLI: ミニ辞書 build→info 結合)。役目を終えた scripts/dict-breakdown.py を削除し doc/memory.md の再現手順を dict info に更新。
- 変更したファイル: jamo-core/src/dict_stats.rs (新規), jamo-core/src/lib.rs, jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, scripts/dict-breakdown.py (削除), doc/memory.md, doc/current.md, doc/done.md
- よかったこと: CSV + matrix.def を temp に生成するミニ辞書パターンで IPAdic 非依存の自己完結テストができた (既存 CLI テストは実辞書がないと skip だった)。実辞書での出力が Python 版と完全一致し移植を検証できた
- 判断: 内訳計算はフォーマット知識なので core (dict_stats)、CLI は表示のみ。ロード実装 (read_binary) と独立のバイト走査にした — v3 追加時に両実装の相互検証として機能する。ipadic.rs (574行、YELLOW 目前) には足さず新モジュール
- 残課題: T141 (v3 フォーマット設計)。v3 対応時に dict_stats も追随が必要

### メモリ実測基盤 + Iter 9 計画 ✓ (2026-08-19)
- やったこと: scripts/bench-memory.py (jamo / Anthy / mozc_server の peak RSS 比較、外部エンジンは work 内で取得・ビルドしシステム無変更) と scripts/dict-breakdown.py (辞書バイナリのセクション内訳) を追加。実測結果と分析を doc/memory.md に記録。省メモリ辞書 (ゼロコピー v3) を Iter 9 (T140-T147) として計画。
- 変更したファイル: scripts/bench-memory.py (新規), scripts/dict-breakdown.py (新規), doc/memory.md (新規), doc/tasks.md, doc/current.md, doc/done.md, README.md
- よかったこと: getrusage(RUSAGE_CHILDREN) は累積 max のため使い捨て子プロセスで測る方式が確実だった。内訳計測で削減余地が定量化できた (terminal の 83% がセンチネル、表層の 41% が生成可能)
- 判断: README の「省メモリ」は実測 (mozc 構成 RSS 152.4MB、Anthy 16.8MB の約9倍) と乖離しており、記述の弱体化ではなく実装での回収を選択 (ユーザー決定)。mozc_server は計測環境でデーモンが即終了し変換込み計測が不能のため、起動直後値 6.2MB を下限として記録し、スクリプトは観測不能時に skip を明示する設計にした
- 残課題: T140-T147 の実装。README の省メモリ記述は Iter 9 完了時に実測値で更新

### プロジェクト方針の整理 (バージョン 0.x・アイデンティティ) ✓ (2026-08-19)
- やったこと: crate バージョンを 0.x に整理 (jamo-core 2.0.0→0.2.0, jamo-cli 1.0.0→0.1.0)。README を「ポータブルなかな漢字変換エンジン」を軸に書き換え、開発状態 (pre-1.0) を明記。
- 変更したファイル: jamo-core/Cargo.toml, jamo-cli/Cargo.toml, Cargo.lock, README.md, doc/current.md, doc/done.md
- よかったこと: git tag も crates.io 公開も皆無だったため、番号の付け直しに移行コストがゼロだった
- 判断: crates.io 未公開で対外依存がなく、実フェーズは pre-1.0 (破壊的変更を恐れない)。semver でも 0.x は「minor で破壊可」でフェーズ表現として正しい。jamo-core は 0.2.0 とし「C API v2」世代との対応を残した。プロジェクトの主体は「ポータブルな変換エンジン」、C API/CLI/HTTP/WASM/IME はインターフェース群 (PRD の CF API 主軸像は初期構想として据え置き)
- 残課題: PRD 全面改訂 (構成図・ロードマップが実態と乖離)

### repo public 化準備 ✓ (2026-08-19)
- やったこと: 秘匿情報スキャン (git 全履歴、クリーン確認)。GitHub 設定 (Projects 無効化、description 設定)。CLAUDE.md のプロジェクト構成を実態に同期 (dicts/ 削除、data/・jamo-ime・scripts 追記)。
- 変更したファイル: CLAUDE.md, doc/current.md, doc/done.md
- よかったこと: LICENSE / Cargo メタデータ / 辞書ライセンス表示 (README・fetch-mozc.sh) が整備済みで追加作業ゼロ。辞書バイナリを gitignore + fetch スクリプト方式にしていたのでライセンス上の配布問題もない
- 判断: 外部 contribution は受け付けない。CONTRIBUTING.md は作らず GitHub の interaction limits (collaborators_only) で制限する。interaction limits は private repo に設定できないため public 化後に適用する。visibility 切替はユーザーが実行する
- 残課題: public 切替 (ユーザー実行)。切替後の interaction limits 設定 (最長6ヶ月で失効、要再設定)

### T132 mozc 辞書ソース対応 ✓ (2026-08-18)
- やったこと:
    - jamo-core/src/mozc.rs 新設: mozc dictionary_oss (dictionary*.txt + id.def + connection_single_column.txt) を IpaDict としてロード。既存のバイナリ形式・エンジンは無変更
    - jamo-cli: 辞書ディレクトリに id.def があれば mozc 形式と自動判別 (dict build / 実行時ロード共通)。デフォルト探索パスに data/mozc(.dict) を追加し IPAdic より優先
    - scripts/fetch-mozc.sh: mozc データ13ファイルのダウンロードスクリプト (README.txt = ライセンス文書込み)
    - accuracy_test: カタカナ語ガード4文を追加 (計56文)、mozc 辞書用の精度テスト (Top-1≥80% / Top-5≥90%) を追加
    - 実測: mozc Top-1 89.3% / Top-5 98.2% (IPAdic 51.8% / 80.4%)。辞書 79.7MB、ロード 0.20s
- 変更したファイル: jamo-core/src/mozc.rs (新規), jamo-core/src/ipadic.rs, jamo-core/src/lib.rs, jamo-cli/src/main.rs, jamo-core/tests/accuracy_test.rs, scripts/fetch-mozc.sh (新規), .gitignore, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: id.def の品詞素性が IPAdic 互換形式だったため classify_pos とバイナリ形式をそのまま流用でき、ローダー追加だけで済んだ。スクラッチパッドでの事前実験が部分移植の全滅を早期に示し、実装前に方針を確定できた
- 判断:
    - 当初案の「頻度リストで unigram 再推定」から方針変更 (ask #38/#39 でユーザー承認)。実測により、単語コスト・品詞ID・接続行列は分離不能で、コストのみ移植 12.5%、ブレンド 41.1%、順位のみ移植も文節分割が歪むことを確認。三位一体の丸ごと採用が唯一機能した
    - IPAdic ビルドパスは維持 (naist-jdic 対応 T090 とも整合)
    - 辞書バイナリはコミットしない (gitignore 済み、fetch スクリプトで再現可能)
- 残課題: 組み込み向け軽量ビルド (低頻度語削減で 79.7MB を縮める)。lite-dm2x payload の辞書差し替え。単独短語 (かく→各 等) は学習で対処

### ローマ字 wi/we の現代表記化 ✓ (2026-08-20)
- やったこと: wi/we を うぃ/うぇ に修正し、旧仮名 ゐ/ゑ は wyi/wye へ移した (MS-IME 準拠)。test_wi_we 追加
- 変更したファイル: jamo-core/src/romaji.rs, doc/done.md
- よかったこと: DM250 実機常用が実用バグの検出網になっている (we→ゑ の報告が発端)
- 判断: yi/ye→い/いぇ と同じ現代表記方針に統一。wha/whi/whe/who 系の追加は要望が出るまで見送り
- 残課題: なし

### T160 ローマ字の取りこぼし修正 ✓ (2026-08-23)
- やったこと:
    - `flush()` が「n」以外の未確定子音を捨てていたのを、打った英字のまま返すよう変更 (`kyouk` + Space/Enter で k が消えない)
    - 句読点変換を pending の有無に関わらず適用 (`hon.` → ほん。、`k.` → k。)
    - `xtsu`/`ltsu` → っ、`n'` → ん (アポストロフィ消費) を追加
    - romaji.rs (743 行) をテーブル `romaji/table.rs` とテスト `romaji/tests.rs` に分割
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs (新規), jamo-core/src/romaji/tests.rs (新規), doc/done.md, doc/tasks.md, doc/current.md
- よかったこと: probe crate (scratchpad) で feed 列→出力を一括で見る手順が、仕様の粗さをテストケースにそのまま落とせた
- 判断: 未確定子音の扱いは mozc 準拠 (preedit に英字として残す)。捨てる方が「きれい」に見えるが、入力が黙って失われる方が害が大きい
- 残課題: なし

### T161 preedit カーソル ✓ (2026-08-23)
- やったこと:
    - Session にカーソル (kana 内バイト位置) を導入。`move_cursor` / `set_cursor` / `delete_forward` / `cursor` を追加し、feed・backspace はカーソル位置で動く。未確定ローマ字はカーソル位置に表示され、カーソル移動・変換・Delete の前に flush される
    - `focused_range` は Input 中にカーソル位置 (長さ 0) を返すので、ホストはそのまま caret 表示に使える
    - C API: `jamo_session_cursor` / `jamo_session_move_cursor` / `jamo_session_set_cursor` / `jamo_session_delete_forward`。include/jamo.h 再生成
    - session.rs / capi.rs のテストを `session/tests.rs` / `capi/tests.rs` に分離
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs (新規), jamo-core/src/capi.rs, jamo-core/src/capi/tests.rs (新規), jamo-core/include/jamo.h, doc/done.md
- よかったこと: preedit を「かな + カーソル位置の pending」と定義し直すだけで、表示文字列・caret・挿入・削除が全て同じ式で書けた
- 判断: カーソルは文字単位 (chunk 単位ではない)。「きょ」を 1 単位で消す案は MS-IME/mozc と違う手触りになるため却下。生ローマ字の保持は T162 で読みからの逆変換により実現する (chunk 方式は不要)
- 残課題: なし

### T162 入力モードと変換 ✓ (2026-08-23)
- やったこと:
    - 一時英字モード: 大文字 (Shift+英字) を feed すると未確定ローマ字を flush して英字モードに入り、確定/リセットまで文字をそのまま preedit に入れる (`Rust`、`きょうはJamo`)。`set_alpha` で明示切替も可。英字モードの `convert` は幅・大小文字バリエーションを候補にする
    - `Session::transform(Hiragana|Katakana|HalfAlpha|WideAlpha)`: preedit 全体を文字種変換した 1 文節の Converting にする。同種別の繰り返しで大小文字を巡回、変換中からは読み全体に適用、英字変換は学習しない
    - `romaji::kana_to_romaji`: 読みから打鍵ローマ字を復元 (っ は子音重ね、ん は次が母音/y/n なら nn、ASCII/句読点はそのまま)。chunk 方式でなく逆変換で生ローマ字を得る
    - romaji FSM で不一致の pending を捨てていたのを英字として残す (`rust` → るst、以前は るt)
    - `kana.rs` 新設 (to_katakana / to_hiragana / to_wide / capitalize)。viterbi のカタカナ変換を移設
    - C API: `jamo_session_is_alpha` / `jamo_session_set_alpha` / `jamo_session_transform` + `JAMO_TRANSFORM_*`。include/jamo.h 再生成
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/romaji.rs, jamo-core/src/romaji/tests.rs, jamo-core/src/kana.rs (新規), jamo-core/src/viterbi.rs, jamo-core/src/lib.rs, jamo-core/src/capi.rs, jamo-core/src/capi/tests.rs, jamo-core/include/jamo.h, doc/done.md
- よかったこと: 文字種変換を「候補 1 文節の Converting」として既存の preedit/focused_range/commit/学習の経路に乗せたので、ホスト側は transform を呼ぶだけで表示も確定も変わらない
- 判断:
    - 逆変換の綴りはテーブル先頭優先 + 少数の上書き (じゃ→ja、い→i)。打鍵の完全保持 (chunk 方式) はカーソル編集と相性が悪く、F10 用途には逆変換で十分
    - 半角カタカナ変換は DM250/エディタ用途で需要がないため未実装
- 残課題: Windows composition.rs は独自状態機械のままで、英字モード・カーソル・transform は未対応 (Session へ乗せ換える別タスク)

### T163 数字と候補整形 ✓ (2026-08-23)
- やったこと:
    - Lattice に数字列ノードを追加。ASCII 数字の連続を 1 トークンにし、品詞 ID とコストは辞書の数詞エントリ ("1" か「一」) から借りる (無ければ固定コスト)。「2026ねん」が 2|0|2|6 に割れなくなった
    - `number.rs` 新設: 全角・漢数字 (二〇二六)・位取り漢数字 (二千二十六、万/億/兆)・桁区切り (2,026)。読みが数字で始まる文節の先頭候補の数字部分を置き換えた候補を 2 位以降に差し込む (「6年」→「６年」「六年」)
    - 文節候補の生成で、2 語目以降の付属語の同音異義を展開しないようにした。「きかんが」が 18 候補 (期間画/期間我/期間ガ/期間蛾…) から 11 候補になり、ひらがな/カタカナが 1 ページに収まる
- 変更したファイル: jamo-core/src/lattice.rs, jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, jamo-core/src/number.rs (新規), jamo-core/src/lib.rs, doc/done.md
- よかったこと: 数字ノードの品詞を辞書から借りる方式で、mozc/IPAdic どちらでも辞書フォーマットを変えずに済んだ。mozc では「1」(名詞,数,アラビア数字) がそのまま使える
- 判断: 数字候補は先頭候補の数字部分だけを置換する (候補全部に掛けると組合せ爆発)。「2,026年」のような無意味な候補も出るが、mozc と同じ並びで害は小さい
- 残課題: 日付・時刻の候補 (きょう → 2026/08/23) は未実装。全角数字入力 (２０２６) は数字ノードにならない

### T164 文脈つき学習 ✓ (2026-08-23)
- やったこと:
    - LearningStore のエントリを (文脈, 読み, 表層) にした。文脈は直前文節の確定表層 (文頭は空)。`get(context, yomi)` は同じ文脈を優先し、なければ文脈を問わず最新の表層を返す
    - Session::commit は各文節を直前文節の表層つきで記録し、convert/resize は左から順に (学習適用後の) 直前表層を文脈に学習を引く
    - TSV は 3 列 (文脈, 読み, 表層)。旧 2 列の行は文脈なしとして読めるので、SD 上の jamo_user.dat はそのまま使える
- 変更したファイル: jamo-core/src/learning.rs, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, doc/done.md
- よかったこと: 文脈なし検索を「文脈不一致時の後退先」と定義したことで、単文節学習の挙動を変えずに連語学習を足せた
- 判断: 文脈は表層 1 文節 (読みではなく表層)。「雨が|降って」と「手を|振って」を区別するには表層が要る。bigram LM (T022) のようなコーパス統計ではなく、ユーザー自身の確定履歴だけを使う
- 残課題: 連語データ (mozc collocation 等) の事前投入は別タスク。学習容量 1024 は文脈つきで消費が早まるため、実使用で足りなければ拡張

### ローマ字 z 記号 (mozc 準拠) ✓ (2026-08-23)
- やったこと: zh/zj/zk/zl → ←↓↑→、z. → …、z, → ‥、z- → 〜、z/ → ・、z[ → 『、z] → 』 をテーブルに追加。記号文字つきの一致を句読点変換より先に引くよう FSM を修正
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs, jamo-core/src/romaji/tests.rs, doc/done.md
- よかったこと: mozc の romanji-hiragana.tsv をそのまま参照できた。矢印・三点リーダは文章書きで頻出
- 判断: mozc OSS の collocation.txt は 679 バイトのスタブで実データが無く、連語の事前投入は不可能と確認 (文脈学習 T164 が代替)
- 残課題: なし

### Session 部分確定 (commit_prefix) ✓ (2026-08-23)
- やったこと: `Session::commit_prefix` — フォーカス文節までを確定して返し、残りの文節を変換中のまま残す (境界・かな・カーソルを詰め直す)。部分確定した文節の表層は残りの学習文脈として引き継ぐ。C API `jamo_session_commit_prefix`、include/jamo.h 再生成
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/capi.rs, jamo-core/src/capi/tests.rs, jamo-core/include/jamo.h, doc/done.md
- よかったこと: 境界配列がバイト位置の累積なので、先頭 n 文節の除去が「オフセットを引く」だけで済んだ
- 判断: mozc の CommitOnlyFirstSegment (先頭 1 文節) ではなく「フォーカスまで」を確定する。左から順に直して Ctrl+↓ で確定する流れで、フォーカスが先頭なら同じ挙動になる
- 残課題: なし

### jamo-worker 依存の脆弱性解消 ✓ (2026-08-25)
- やったこと: Dependabot の 20 件 (undici 15 / ws 2 / esbuild 1 / sharp 1、全て jamo-worker の wrangler 推移的依存) を wrangler 4.125.0 への更新で解消。wrangler の peer 要求に合わせ @cloudflare/workers-types を ^4 → ^5 に更新
- 変更したファイル: jamo-worker/package.json, jamo-worker/package-lock.json, doc/done.md
- よかったこと: 検証は `npm audit` (0 件)、`tsc --noEmit` (型互換 OK)、`wrangler deploy --dry-run` (バンドル OK) の3点で完結し、Rust 側は無関係と確認できた
- 判断: devDependencies のみの更新で worker 実装コードは無変更。デプロイは含めない (ユーザーの手順)
- 残課題: なし

### CI: IPAdic 自動取得で cargo test を green に ✓ (2026-09-27)
- やったこと: `scripts/fetch-ipadic.sh` を追加 (fetch-mozc.sh と同じ構成)。mecab リポジトリの mecab-ipadic (EUC-JP) を取得し UTF-8 へ変換して `data/ipadic/` に配置する。CI `check` ジョブに fetch + `dict build` ステップを追加し、`ime_server.rs` の `test_ime_server_convert`/`test_ime_server_predict` が実データで実行されるようにした (これまで CI に IPAdic が無く `read_dir ../data/ipadic: No such file or directory` で fail していた)。README のクイックスタート前提条件を fetch スクリプトの案内に更新
- 変更したファイル: scripts/fetch-ipadic.sh (新規), .github/workflows/ci.yml, README.md, doc/done.md
- よかったこと: `IpaDict::load` は `*.csv` を全読みして `matrix.def` を要求するだけなので、mecab-ipadic の CSV/def を機械的に EUC-JP→UTF-8 変換するだけで既存パーサがそのまま通った
- 判断: ソースは `https://codeload.github.com/taku910/mecab/tar.gz/refs/heads/master` (mecab 本家、mecab-ipadic を同梱)。windows-build ジョブは同じコミット時点で `smoke jamo-ime` (`jamo serve --ime` 起動失敗) という別原因で落ちていたため、本タスクでは触らない
- 残課題: windows-build の `smoke jamo-ime` 失敗は未調査・未修正 (ipadic とは無関係)

### T170 jamo-fcitx5 ✓ (2026-09-27)
- やったこと:
    - fcitx5 の入力メソッドアドオン `jamo-fcitx5/` を追加。キー割当は lite-dm2x の ime.lua (MS-IME 準拠) と同じで、Session 操作と preedit・候補一覧 (9 件ページング、1-9 選択、クリック選択) の表示だけを持つ
    - jamo-core の crate-type に staticlib を追加し、CMake から cargo を呼んでリンクする
    - cbindgen に `cpp_compat = true` を追加して jamo.h を再生成 (C++ から extern "C" で使える)
    - fcitx5 testfrontend による E2E テスト (ひらがな確定、連文節変換、Escape 破棄、F7/F10、英字モード、数字キー選択、文節伸縮、変換中の打鍵で確定、IME 切替で確定)
    - CI に Arch コンテナのジョブを追加 (mozc 辞書をビルドして E2E を実行)
- 変更したファイル: jamo-fcitx5/, jamo-core/Cargo.toml, jamo-core/cbindgen.toml, jamo-core/include/jamo.h, .github/workflows/ci.yml, CLAUDE.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 手触りを Session に寄せた Iter 10 の設計のおかげで、ホストはキー対応表 + 表示の約 400 行で済んだ。testfrontend で確定文字列を順に照合でき、GUI なしで E2E が書ける
- 判断: fcitx5 アドオンを選んだ (Omarchy の基盤。IBus / UIM / 自前 input-method-v2 を却下した理由は tasks.md Iter 11)。辞書はアドオン生成時にロードする (fcitx5 は property 登録時に既存の input context 全てに状態を作るため、遅延ロードだとセッションが辞書なしで作られる)。フォーカス喪失時は fcitx5 がクライアント preedit を確定済みなので破棄、入力メソッド切替時は確定する。FCITX_ADDON_FACTORY_V2 を使うため fcitx5 5.1.12 以上が必要 (Ubuntu 24.04 の 5.1.7 は非対応)
- 残課題: 最初の Space で候補 popup が古いカーソル位置に出る (Hyprland/sway の popup 再配置の問題、current.md)。text-input-v3 では文節ごとの強調をクライアントが描けないアプリがある (Chromium は下線のみ)

### T171 Omarchy 実機導入 ✓ (2026-09-27)
- やったこと:
    - README に Linux IME (fcitx5) 節を追加 (ビルド・テスト、`~/.local` へのインストール、FCITX_ADDON_DIRS の drop-in、辞書と学習データの場所、操作方法)
    - この Linux 機 (Omarchy, Hyprland 0.56) に導入し DefaultIM を jamo に切り替え。Chromium で ローマ字 → 変換 → 確定 を確認
    - 画面を使わない隔離環境 (専用 D-Bus / runtime / config の headless sway + fcitx5) で GTK4・foot・Chromium を確認し、mozc と候補 popup の位置を比較
- 変更したファイル: README.md, doc/done.md
- よかったこと: headless sway を pacman パッケージの展開だけで root なしに動かせ、wtype / grim / swaymsg でユーザーのデスクトップに触れずに GUI 検証できた
- 判断: `~/.local` に入れる (システム領域を汚さない)。fcitx5 はアドオン .so を FCITX_ADDON_DIRS からしか探さないため、Omarchy の omarchy-fcitx5.service に drop-in で環境変数を足す。Hyprland は headless 専用起動がなく (Compositor.cpp の TODO)、同一セッション内で起動すると DRM を掴みに行くため検証には使わない
- 残課題: 候補 popup の初回位置ずれ (current.md)

### jamo-fcitx5 候補一覧の 2 段階表示 ✓ (2026-09-27)
- やったこと: 最初の Space は変換のみにし、次の Space / ↑↓ で候補一覧を出して候補を進める。文節移動・伸縮・部分確定で一覧を閉じる。一覧を出していない間の数字キーは確定して次の入力にする。E2E を更新
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 隔離環境 (headless sway) で mozc と並べて比べたことで、ずれの原因が jamo ではなくコンポジタの popup 再配置にあると切り分けられた
- 判断: Hyprland (InputMethodPopup.cpp の updateBox) も sway (text_input.c) も popup を置き直すのは popup surface の map/commit のときだけで、クライアントのカーソル矩形更新では動かさない。preedit とカーソルが動くのと同時に一覧を出すと古い位置に出るので、デスクトップ IME の慣習 (mozc / MS-IME) どおり分ける。外部プロジェクトへの報告はしない (実験段階のため)。DM250 の即表示は小画面向けの別判断で変えない
- 残課題: なし

### CI: windows-build の smoke に IPAdic を取得 ✓ (2026-09-27)
- やったこと: windows-build ジョブで smoke の前に `scripts/fetch-ipadic.sh` を実行する。Git Bash の iconv (libiconv) は `-o` を持たないため、スクリプトの出力をリダイレクトに変更
- 変更したファイル: .github/workflows/ci.yml, scripts/fetch-ipadic.sh, doc/done.md
- よかったこと: `jamo-cli serve --ime --dict data/ipadic` をデータなしで起動すると `failed to load IPAdic` で panic し exit 101 になることを Linux で再現でき、CI の失敗 (`exited early with code 101`) と一致した
- 判断: check ジョブと同じ取得スクリプトを Git Bash で使う (smoke は IPAdic のソースディレクトリを直接読む)
- 残課題: なし

### T141-T149 辞書フォーマット v3 (ゼロコピー、mmap) ✓ (2026-10-01)
- やったこと:
    - ゴール「mozc より省メモリ・高速で、精度は同等以上」を受けて Iter 9 に着手。jamo-core/src/bindict/ (format / build / charcode) を新設し、ファイルレイアウト = メモリレイアウトの v3 を実装。`BinDict` は Vec または mmap (memmap2、MADV_RANDOM) のバイト列を所有し、Dictionary + ConnectionCost を借用参照で実装する
    - 読みは頻度上位 255 文字の 1 バイト符号 (表外は 0 + UTF-8) で LOUDS trie 化 (ノード 4.39M → 1.84M)。終端フラグ + エントリ境界 BitVec で select から範囲を引く。(left,right,pos_type) は combo 表 (14 bit)、読みと同一の表層 (ひらがな/カタカナ) は 2 bit フラグ、残りは可変長文字符号化 (224 字 = 1B / 7936 字 = 2B / 残り 3B) した共有プールを u24 で参照
    - 接続行列は行最頻値デフォルト + 例外 BitVec + コスト配列 (rank 1 回で O(1))。14.3 → 2.9 MB
    - bitvec.rs を書き直し: `BitVec` (ビルド・直列化) と `BitView` (借用 rank/select)。rank 索引は 256bit ごとに u64 1 本 (累積 u32 + 小ブロック u8×3 をインターリーブ)、select は 64 個ごとのサンプル + ブロック走査。索引もファイルに含めロード時再構築なし。接続行列用に select サンプルなしの直列化も用意
    - `IpaDict` はソース (IPAdic CSV / mozc TSV) パース + v3 ビルド専用に縮退。v2 (louds.rs、dict_stats.rs、v2 read/write)、scripts/estimate-v3.py を削除。CLI / serve / IME IPC / C API / WASM / bench / accuracy_test を `BinDict` に乗せ換え (C API は mmap、wasm32 は from_vec)。`jamo dict info` は v3 セクション内訳 + `verify` (全 BitVec 索引・参照範囲の深い検証)
    - IPAdic の "," は CSV 分割で表層が空になり、空表層はプール境界 BitVec で表現できないためソース側で捨て、ビルド側はエラーにする
    - scripts/bench-memory.py: fork+exec+wait4 の C ランチャーで計測 (Python fork は子に ~10MB の RSS を引き継ぎ下限になる)、`--shm` で tmpfs (4KB ページ) 計測
    - 実測 (mozc 辞書): .dict 83.5 → 19.3 MB、peak RSS 152.6 → 17.9 MB (ext4) / 9.5 MB (tmpfs)、ロード 0.20 s → 0.1 ms。IPAdic は 19.2 → 8.4 MB、42.9 → 11.2 / 7.0 MB。精度は mozc Top-1 89.3% / Top-5 98.2%、IPAdic 42.9% / 71.4% で v2 と同一 (v2 を同一データで再計測して確認)
- 変更したファイル: jamo-core/src/bindict/{mod,format,build,charcode,tests}.rs (新規), jamo-core/src/bitvec.rs, jamo-core/src/ipadic.rs, jamo-core/src/ipadic/tests.rs, jamo-core/src/lib.rs, jamo-core/src/capi.rs, jamo-core/src/wasm.rs, jamo-core/src/mozc.rs, jamo-core/src/louds.rs (削除), jamo-core/src/dict_stats.rs (削除), jamo-core/Cargo.toml, jamo-core/benches/convert_bench.rs, jamo-core/tests/accuracy_test.rs, jamo-cli/src/{main,serve,ime_server}.rs, jamo-cli/tests/cli_test.rs, scripts/bench-memory.py, scripts/estimate-v3.py (削除), doc/dict-format.md, doc/memory.md, doc/tasks.md, doc/current.md, README.md, doc/done.md
- よかったこと: 全セクションを `&[u8]` + from_le_bytes で読むので unsafe は mmap の 1 箇所だけで済み、アライメント要件もない。estimate-v3.py の事前見積もり (17.92 MB) と実測 (19.3 MB、差は索引の内蔵分) がほぼ一致し、設計を迷わず実装できた。IPAdic 検証でビルド側と検証側の両方が「空表層」を別々に検出でき、BitVec 境界表現の前提 (非空) を明文化できた
- 判断: `memmap2::Advice` (madvise) は unix 専用なので `#[cfg(unix)]` で囲む (Windows CI で発覚)。行列の varint 圧縮案 (見積 2.7 MB) は参照にスキャンが要るので却下し、BitVec + rank (2.9 MB、O(1)) にした。`BinDict::open` は構造検証のみでファイル全体に触れない (mmap の遅延ロードを保つ)、深い検証は `verify` に分離。壊れた内容でも panic しない (境界検査つき) ことをテストで担保。unsafe は CLAUDE.md の「ffi.rs のみ」の例外として `BinDict::open` の mmap 1 箇所に限定 (SAFETY コメントつき)。Linux 6.x の large folio ページキャッシュでは mmap 辞書に 1 バイト触れると 2 MB 単位でマップされるため、組み込みの目安は tmpfs 計測 (4KB ページ) とした。v2 との互換 shim は作らない (pre-1.0)
- 残課題: T150 (cgroup MemoryMax 下の完走テスト。この環境は cgroup v1 で memory コントローラなし)、T151 (tokens 5.2 MB + surface ids 2.7 MB の bit 符号化でデータ対データ 16.87 MB を下回る)、rank 索引のブロック内インターリーブで変換時のページ数削減。本家 mozc_server の変換込み RSS / レイテンシ / 精度は本家が動く環境で要計測。prefix_search (予測) は v2 より 1.5-2 倍遅い (select 2 回 + DFS でのキー復元)

### Viterbi の接続コスト参照を集約・メモ化 ✓ (2026-10-01)
- やったこと: 前進パスで、位置ごとに「そこで終わるノード」を right_id ごとの最良 1 つに集約し、さらに (開始位置, left_id) ごとに「前ノード群 + 接続コスト」の最良をメモ化。接続コスト参照回数が ノード数 × 前ノード数 から 異なり left_id 数 × 異なり right_id 数 に減る。長さ 0 ノード (EOS) はその位置の集約が確定してから緩和する。lattice のノード生成でエントリ表層を clone せず move。criterion (IPAdic): 短文 14.0 → 12.8us、中文 114 → 95us、長文 122 → 107us、複雑 157 → 131us (v2 比)。mozc 辞書の中文は 150 → 129us
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/lattice.rs, doc/current.md, doc/done.md
- よかったこと: callgrind で `ConnectionCost::cost` が 38% と出て対処が一意に決まった。v3 の圧縮行列は 1 参照 4.7ns と v2 の密行列 (1.7ns) より遅いが、参照回数を減らすことで差し引き v2 より速くなった
- 判断: 密行列をメモリに展開する案 (14 MB) はゴールに反するので却下。集約は Viterbi の最適性を変えない (同じ right_id の前ノードは次ノードから区別できない) ため精度テストは不変。同コストのタイブレークは変わりうるが候補順への影響はない
- 残課題: 候補生成 (decode_nbest 後半) と文字列アロケーションが残りの主要コスト。prefix_search の select 回数削減

### T180 本家 mozc との比較ベンチ (scripts/bench-engines.py) ✓ (2026-10-02)
- やったこと:
    - `jamo bench <corpus.tsv>` サブコマンド (jamo-cli/src/bench.rs): コーパス一括変換で Top-1 / Top-5 (候補選択で到達可能) / レイテンシ (1 回ウォームアップ後 repeat 回の平均、p50/p95) / VmHWM を TSV + `#summary` JSON で出す
    - 精度コーパスを jamo-core/tests/corpus.tsv に出し、accuracy_test.rs は include_str! で読む (bench と共用)
    - scripts/bench-engines.py: mozc_server を起動し本家クライアントと同じ IPC で駆動する。abstract unix socket `\0tmp/.mozc.<key>.session` (key は ~/.config/mozc/.session.ipc の protobuf) に commands.Input を生で送って half-close し commands.Output を受ける。かなは KeyEvent.key_string + AS_IS、Space で変換、preedit.segment が Top-1、all_candidate_words (Right で文節移動) の上位 5 件が Top-5、REVERT で学習させない。protobuf は必要フィールドだけ手で符号化・復号 (group 型含む) し依存なし。root では mozc_server が abort するので `--user` で一般ユーザーとして自分を再実行、`--drop-caches` で cold start 計測。結果は markdown 表 + 両者の差分一覧 + JSON
    - scripts/bench-memory.py にも `--drop-caches` を追加
    - 結果 (doc/bench.md): レイテンシ 57 us vs 1246 us、起動 2.4 ms vs 117 ms、バイナリ 19.3 MB vs 22.7 MB、peak RSS 8.5 MB vs 25.2 MB。精度は初回 50/56 vs 54/56 で負け (→ T181 で同点)
- 変更したファイル: jamo-cli/src/bench.rs (新規), jamo-cli/src/main.rs, jamo-core/tests/corpus.tsv (新規), jamo-core/tests/accuracy_test.rs, scripts/bench-engines.py (新規), scripts/bench-memory.py, doc/bench.md (新規), doc/memory.md, doc/current.md, doc/tasks.md, README.md, doc/done.md
- よかったこと: mozc_server が root で黙って abort する原因 (geteuid()==0 → tgkill SIGABRT) と、IPC が Command ではなく Input を生で送る形式であることを strace と本家ソース (unix_ipc.cc, session_server.cc) から特定でき、GUI なしで本家を駆動できた。large folio による RSS の水増しは drop_caches で 4KB ページ単位の実測に戻せた (1 バイト触れて 2048 kB → 4 kB)
- 判断: 本家のレイテンシは IPC 往復込みで比較する (fcitx5-mozc も同じ経路で話すので実使用の値)。往復分 ~0.6 ms を差し引いても 10 倍以上差がある。protobuf ライブラリや grpcio-tools を requirements にしない (手符号化で十分)。zstd 展開は tar --zstd → zstd CLI の順で試す
- 残課題: 56 文では統計的な差は言えない。大きいコーパスでの比較。本家の予測変換 (サジェスト) は比較対象外

### T181 文節境界ペナルティ (mozc boundary.def の移植) ✓ (2026-10-02)
- やったこと:
    - 本家に負けていた単文節 4 件 (いく→いく、くる→くる、かく→各、かわ→側) の原因を特定: 非自立動詞 (〜ていく、コスト 0)、接頭詞「各」(コスト 0)、接尾辞「側」が単独で勝つ。本家は converter/segmenter の boundary データで、変換キー先頭のノードに品詞ごとの PREFIX ペナルティ (動詞,非自立 = 4000)、末尾のノードに SUFFIX ペナルティ (接頭詞 = 4000、名詞,接尾 = 700) を足している
    - jamo-core/src/boundary.rs: boundary.def の規則 (`PREFIX|SUFFIX <品詞パターン> <コスト>`、`*` = 1 フィールド、`(a|b)` 選択、末尾カンマなしは直後がカンマか末尾) を本家 gen_boundary_data.py と同じ意味でマッチし、id.def から品詞 ID ごとの表を作る
    - v3 に boundary セクション (14、u16 prefix + u16 suffix × num_pos、空なら 0) を追加。Dictionary trait に prefix_penalty / suffix_penalty (既定 0)、lattice 構築時に start == 0 のノードへ PREFIX、end == 入力長のノードへ SUFFIX を加算
    - scripts/fetch-mozc.sh が boundary.def も取得。mozc ローダーは boundary.def があれば表を作る (IPAdic は 0)
    - 結果: Top-1 50/56 → 54/56 (本家と同点)、Top-5 不変、IPAdic 不変。4 件とも本家と同じ答えになった
- 変更したファイル: jamo-core/src/boundary.rs (新規), jamo-core/src/lib.rs, jamo-core/src/dict.rs, jamo-core/src/lattice.rs, jamo-core/src/bindict/{format,build,mod,tests}.rs, jamo-core/src/ipadic.rs, jamo-core/src/mozc.rs, scripts/fetch-mozc.sh, doc/dict-format.md, doc/current.md, doc/tasks.md, doc/done.md
- よかったこと: 本家のコスト計算 (immutable_converter.cc の ApplyPrefixSuffixPenalty) を読んで同じ規則ファイルを移植したので、コーパスに合わせた個別調整なしで 4 件全部が本家と同じ答えになった。各 (接頭詞) は 7 フィールド素性に 8 フィールドの「SUFFIX … (各|約|…) 0」規則が当たらず 4000 になる、という本家の挙動も再現している
- 判断: 辞書コストや接続行列には手を入れない (本家と同じデータ + 同じ規則で同じ答えが出ることを優先)。ペナルティは Lattice::build に入力される範囲の先頭/末尾に適用する (文節伸縮の再変換では各文節の端。文節が付属語で始まらないという意味で妥当)。正規表現 crate は入れず、`*` と選択だけの小さなマッチャで足りる
- 残課題: 本家の segmenter (文節境界の可否ビット表) は未移植。jamo の文節分けは pos_type (自立/付属) のまま。残り 2 文は本家も同じ外し方で、文脈モデル (T022 bigram) の領域

### T182 記号の全角/半角候補 ✓ (2026-10-05)
- やったこと:
    - `?` は打鍵時点で全角「？」になり、辞書にも無いため変換候補が「？」だけだった。逆に句読点テーブルに無い `( : @` などは半角のままで全角候補が無かった
    - `kana::flip_symbol_width`: 記号だけの文字列の幅を反転する (ASCII 記号 ↔ 全角記号、和文句読点 。、・「」ー！？〜 は打鍵した ASCII 記号へ)。記号以外を含めば None
    - `viterbi::push_symbol_width_variant`: 文節内の記号だけの単語を反転した候補を足す。文節全体が記号なら 2 位、語に付いた記号は末尾
    - `romaji::punct_to_ascii` を切り出し、kana_to_romaji の句読点逆引きと共用
- 変更したファイル: jamo-core/src/kana.rs, jamo-core/src/romaji.rs, jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 単語 (セグメント) 単位で記号だけかを見るので、「ラーメン」の ー のような語中の記号は触らずに済む
- 判断: mozc の symbol.tsv を取り込む案は却下。symbol.tsv は「？」の読みに ? を持たず (？ ？？ ？！ ！？ のみ)、本家の半角候補は variants_rewriter.cc の後処理で出ている。語に付いた記号 (何。) の反転候補を 2 位にすると句点付き文節で毎回上位を占めるので末尾に置く
- 残課題: 記号の仲間の候補 (「→『【、やじるし→→) は symbol.tsv の取り込みが要る。英数字の全角/半角は数字 (number.rs) と文字種変換 (F9/F10) のみ

### fcitx5 ビルドが jamo-core の変更を拾わない問題の修正 ✓ (2026-10-05)
- やったこと:
    - libjamo_core.a の生成規則が Cargo.toml にしか依存しておらず、Rust ソースを変えても cargo が呼ばれず古い staticlib がリンクされていた (E2E も古いコードで通っていた)
    - add_custom_command (OUTPUT/DEPENDS) をやめ、毎回 cargo を呼ぶ add_custom_target + BYPRODUCTS にした
- 変更したファイル: jamo-fcitx5/CMakeLists.txt, doc/done.md
- よかったこと: cargo 自身が差分判定するので、変更なしのビルドは cargo 0.04 秒で再リンクも起きない
- 判断: jamo-core/src を CMake の DEPENDS に glob で並べる案は却下 (Cargo の依存グラフを CMake に二重管理することになり、ファイル追加で漏れる)
- 残課題: なし

### mozc 由来部分のライセンス通知と README の Windows / HTTP 手順の修正 ✓ (2026-10-20)
- やったこと:
    - boundary.rs の規則パース・マッチは mozc の segmenter.cc / gen_boundary_data.py の移植で、テストの DEF は boundary.def の抜粋 (12 規則とも上流と一致) なのに、上流の Google 著作権表示・BSD 条件・免責文が無かった。対象と出典を明記して上流の通知をファイル先頭に置いた
    - README の Windows IME 手順は DLL と辞書を置くだけで、現実装 (DLL は IPC プロキシ) では変換が動かなかった。`jamo-cli serve --ime` の起動手順を足し、DLL に無い辞書探索順の説明を消した
    - README の HTTP API 表にローカル (`jamo serve`) と Worker の対応列を足した。学習・ユーザー辞書・WebSocket は Worker だけ
    - romaji/table.rs の 221 件中 220 件が mozc の romanji-hiragana.tsv と一致し、z 記号など mozc 固有の割り当ても含むので、同じく上流の通知を付けた (tsv に個別表示が無いため mozc の LICENSE の表示を使う)
    - README のライセンス節に THIRD_PARTY_NOTICES を、mozc 辞書の Top-1 を bench.md の実測値に、cbindgen の出力先を実際のヘッダの場所に直した
- 変更したファイル: jamo-core/src/boundary.rs, jamo-core/src/romaji/table.rs, THIRD_PARTY_NOTICES (新規), jamo-core/Cargo.toml, README.md, doc/done.md, doc/current.md
- よかったこと: 上流ファイルを取得して規則を 1 行ずつ照合すると、抜粋か独自かを推測でなく判定できる
- 判断: 通知は移植部分のあるファイル先頭 (ソース再配布の条件) と THIRD_PARTY_NOTICES (バイナリ再配布で同梱する資料) の両方に置く。LICENSE に追記せず別ファイルにしたのは、LICENSE を MIT 単独のまま保つため。jamo-core の license は BSD-3 のコードを含むので `MIT AND BSD-3-Clause`
- 残課題: バイナリ配布物に THIRD_PARTY_NOTICES を同梱する仕組み (配布物はまだ無い)。crates.io 公開時は crate に LICENSE / THIRD_PARTY_NOTICES が入らない (cargo package はクレートディレクトリ配下のみ) ので対処が要る

### mozc 由来部分の通知を実態に合わせ、全文を THIRD_PARTY_NOTICES に一本化 ✓ (2026-10-20)
- やったこと:
    - 上流の gen_boundary_data.py / segmenter.cc / romanji-hiragana.tsv を取得して照合し、boundary.rs の「移植」は実態「書式に合わせた独立実装 + テスト DEF 12 行の逐語抜粋」、table.rs は 220/221 一致 (大半は一般的な対応、z 記号などが mozc 固有) と判定。ヘッダと THIRD_PARTY_NOTICES の対象記述をその通りに直した
    - 両ファイル先頭の BSD 全文 (33 行 x2) を出典 3 行 + THIRD_PARTY_NOTICES 参照に置き換え、全文は THIRD_PARTY_NOTICES の 1 か所だけにした
    - THIRD_PARTY_NOTICES の冒頭が「バイナリ再配布時はこれを同梱すれば足りる」と読めるのに辞書 (IPAdic / mozc 辞書 / 沖縄辞書) を含まなかった。辞書は配布物に含めず取得スクリプトを配ること、辞書のライセンスは取得される README.txt にあり対象外であることを明記した
- 変更したファイル: THIRD_PARTY_NOTICES, jamo-core/src/boundary.rs, jamo-core/src/romaji/table.rs, README.md, doc/done.md, doc/current.md
- よかったこと: 「移植」のような由来の表明は、上流コードを読んで何が逐語で何が独立実装かを分けてから書くと、ヘッダ (法的表明) が実態と一致する
- 判断: BSD-3 の条件は「再配布物に表示を保持」でファイルごとではないので、全文は 1 か所で足りる。jamo-core の license は逐語の BSD 由来部分 (テスト DEF、mozc 固有のテーブル項目) が残るので `MIT AND BSD-3-Clause` を維持。クリーンルーム化 (テスト DEF を自作、テーブルを出典 1 行に) は、辞書を使うバイナリに IPAdic/mozc の表示がどうせ要るので負担が減らず却下
- 残課題: バイナリ配布物に THIRD_PARTY_NOTICES と辞書取得手順を入れる仕組み (配布物はまだ無い)。crates.io 公開時に crate へ LICENSE / THIRD_PARTY_NOTICES が入らない件

### ファイル・関数の行数上限を廃止 ✓ (2026-10-31)
- やったこと: CLAUDE.md の構造メトリクス節と pre-commit のファイル行数チェックを消した
- 変更したファイル: CLAUDE.md, .githooks/pre-commit, doc/done.md
- よかったこと: 関数行数は CLAUDE.md に書かれているだけで、どこにも検査が無かった
- 判断: 行数は読みやすさの代理指標でしかなく、上限に合わせた切り出しを誘発するので廃止する。分割するかは中身で決める
- 残課題: なし

### ローマ字表の不足を mozc の表に合わせる ✓ (2026-10-31)
- やったこと:
    - mozc の romanji-hiragana.tsv と逆向きに比べ、jamo に無い綴り (ca 行、cy 行、q 行、kw/gw/sw/zw/tw/dw/hw/wh 行、vy 行、xn、wu、t'i / d'i 系など) を追加した。打つと英字が残り、消さないと正しいかなを出せなかった
    - 促音の重ね打ちに q/x/y/l を足し、tch を っ + ch にした
    - www を英字のまま出すようにした (っっw になっていた)。ww + 他の文字は従来どおり促音
    - q が黙って消えていたのは q で始まる綴りが無かったため。追加で解消した
    - feed を表駆動に置き換え、重ね打ち判定と特例分岐を消した
    - THIRD_PARTY_NOTICES と table.rs の由来の記述を、上流の全行を収録した実態に合わせた
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs, jamo-core/src/romaji/tests.rs, THIRD_PARTY_NOTICES, doc/current.md, doc/done.md
- よかったこと: 一致率は片方向では不足を見逃す。上流との比較は両方向で取る
- 判断: feed の特例の連鎖 (nn、n'、重ね打ち、m + b/p、記号) をやめ、mozc と同じ「綴り・かな・持ち越し」の表駆動にした。特例を足すたびに順序依存が増えるのに対し、表なら行を足すだけで済む。追加の綴りは逆変換の優先綴り (か → ka) を変えないようテーブル末尾に置く。nn → ん は mozc の表と同じなので変えない
- 残課題: 英字モードは確定するまで抜けられず、全部消しても解除されない (常用では使っていないので今回は対象外)

### nn + 母音を ん + な行にする ✓ (2026-10-31)
- やったこと:
    - nn を即確定せず待ち、nn + 母音/y を ん + な行にした (konnichiha → こんにちは、onna → おんな)。nnn と nn + 子音は従来どおり (konnnichiha、sannka)
    - 逆変換の ん を、次が母音/y なら n'、な行なら n にした (かんい → kan'i、かんな → kanna)
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs, jamo-core/src/romaji/tests.rs, THIRD_PARTY_NOTICES, doc/done.md
- よかったこと: 表駆動なので特例分岐を足さず行の追加で済んだ
- 判断: mozc の表の nn → ん より、常用で打ちやすい方を取る。代わりに ん + 母音/y は n' が要る (kanni → かんに、かんい は kan'i)
- 残課題: なし

### Backspace で出てきた英字を綴りに戻す ✓ (2026-11-01)
- やったこと:
    - 綴りが続かず英字のままかな列へ確定した文字が Backspace で末尾に出てきたら、未確定ローマ字に戻すようにした (gk BS a と gka BS a → が、sht BS a → しゃ)
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, doc/done.md
- よかったこと: 打ち直しの経路を Session の Backspace 1 か所に閉じられた
- 判断: か → k と 1 打ずつ崩す案は却下した。かなごとに打った綴りを持つ必要があり、普段の削除の打鍵も増える。gka BS BS a は g まで消しているので あ のまま。英字モード中は打った文字そのものなので戻さない
- 残課題: Windows の composition.rs は Session 未移行なので対象外

### 逆変換 (表層 → 読み) ✓ (2026-11-08)
- やったこと:
    - 漢字かな交じりの文字列に読みを付ける `jamo_core::reverse::{reading, readings}` と `jamo-cli reading [--json]` を足した。決まった文字列を IME で打つ道具が、打つ読みを変換と同じ辞書・コストで決められるようにするため
    - 変換と同じ単語コスト・接続コスト・文節境界ペナルティで、入力の部分文字列と表層が一致する語のラティスを作り、Viterbi で最良の語の並びを選ぶ (mozc の再変換と同じ考え方)。同じ字でも前後で読みが決まる (待っている間に → まっているあいだに、間に合う → まにあう)
    - 表層で引く `Dictionary::reverse_lookup` を足した。BinDict は表層からの索引を持たないので、かなだけの表層は読みの trie を引き、ほかは表層プールを 1 回走査してトークンを集め、読みは終端ノードから LOUDS を根まで遡って復号する
    - Lattice::build から BOS/EOS と文節境界ペナルティの組み立てを `Lattice::from_words` に、decode_nbest から前進と後退を `viterbi::best_path` に切り出し、逆変換のラティスでも使う
- 変更したファイル: jamo-core/src/reverse.rs (新規), jamo-core/src/reverse/tests.rs (新規), jamo-core/tests/reverse_test.rs (新規), jamo-core/src/dict.rs, jamo-core/src/bindict/mod.rs, jamo-core/src/kana.rs, jamo-core/src/lattice.rs, jamo-core/src/viterbi.rs, jamo-core/src/lib.rs, jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, README.md, doc/done.md, doc/current.md, doc/tasks.md
- よかったこと: 重いのは表層での辞書引き (プールの走査) だけなので、複数の文字列の部分文字列をまとめて 1 回で引けば、文字列の数が増えても 1 回分で済む
- 判断: 表層からの索引 (mozc の value trie に当たるもの) を辞書に足す案は、辞書フォーマットと配布済みの辞書が変わるので見送った。逆変換は打つ前にまとめて呼ぶ使い方なので、1 回の走査で足りる。読みと違うかなの表層 (プールにあるもの) は引かない。名詞,接尾 や連濁形の読み (勝ち → がち) を選ぶ誤りは辞書のコストどおりで、mozc の再変換も同じ読みを返すので、品詞ごとの補正は入れない
- 残課題: 語の結び付きで決まる読み (雨が降り → ふり) は品詞の接続コストだけでは決まらない (mozc の再変換も おり)。C API (jamo.h) には出していない

### 変換候補を JSON で出す `jamo-cli candidates` ✓ (2026-11-08)
- やったこと:
    - `jamo-cli candidates [--dict DIR] [-n N] <input>...` を足した。入力をキーを打つのと同じく Session に 1 文字ずつ入れて (ローマ字はかなになり、かなはそのまま) 変換し、文節ごとの読みと候補を 1 入力 1 行の JSON で出す
    - 決まった文字列を IME で打つ道具が、打つ前にどの単位で変換すれば狙いの字が候補に出るかを確かめられるようにするため
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, README.md, doc/done.md, doc/current.md, doc/tasks.md
- よかったこと: convert_nbest を直接呼ばずに Session を通すので、IME のホストが見る候補 (文節の区切り、並び、かなの候補) とずれない
- 判断: 学習は使わない (学習は候補の順を入れ替えるだけで、文節の区切りと候補の集まりは変わらない)。n の既定は 9 (数字キーで選べる数)
- 残課題: なし

### 文節の候補に、文節の中の語の区切りが違う並びを足す ✓ (2026-11-08)
- やったこと:
    - 文節の候補は、最良パスの 1 語を同じ読みの別の語に置き換えたものだけで、文節の中の語の区切りが違う候補 (さらに → 皿に、ついに → 対に) が出なかった。文節の読みの範囲で、先頭で始まる語 (長さを問わない) ごとに残りを付属語だけで埋める最も安い並びを作り、前後の語への接続を含めたコスト順に n - 1 個まで足した
    - 足す候補は、1 語の置き換えの候補の後、数字・記号・かなの候補の前に置く
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, doc/done.md, doc/current.md, doc/tasks.md
- よかったこと: 文節を mozc と同じく「先頭の語 1 つと付属語の並び」に限ると、付属語の同音異義のゴミ候補 (皿荷 のような、自立語が 2 つ並ぶ並び) が出ない
- 判断: 区切りと品詞の並びの形ごとに最良を取る案は、付属語を自立語や数字に替えた並び (に → 荷、2) が上位に入るので却下した。Top-1 は変わらない。コーパス (56 文) の Top-1 / Top-5 は 54/56 / 55/56 のまま。変換レイテンシ平均は 39 → 55 us に増える (warm、repeat 20、同じ機械で本家は 964 us)。重いのは先頭の語ごとの接続コストの参照
- 残課題: 名詞,非自立 (ところ) は付属語として前の文節に入るので、所 のような自立語の表記は候補に出ない (文節を分けて変換すれば出る)。文節の区切りそのものの誤りは文節の伸縮で直す

### nn + y を ん + や行にする ✓ (2026-11-12)
- やったこと:
    - nn + y を ん + にゃ行にする行 (nnya → んにゃ など) を消し、mozc の表と同じく ん + や行にした (nnyaro → んやろ、konnya → こんや、shinnyuu → しんゆう)。ん + にゃ行は nnn で打つ (shinnnyuu → しんにゅう、konnnyaku → こんにゃく)
    - 逆変換の ん を、次がにゃ行なら nn にした (しんにゅう → shinnnyuu)
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs, jamo-core/src/romaji/tests.rs, THIRD_PARTY_NOTICES, doc/done.md
- よかったこと: 表駆動なので行を消すだけで済み、Session 側の変更は要らなかった
- 判断: mozc 辞書の読み (重複除く) で ん + や行 は 3291、ん + にゃ行 は 350 で、多い方を短く打てる mozc の流儀に戻した。nn + 母音 (konnichiha → こんにちは) は ん + 母音 8209、ん + な行 10037 とほぼ半々なので今のまま残した。逆変換の ん + や行 は n' のまま (nn でも打てるが、ん + 母音と同じ綴りにそろえる)
- 残課題: なし

### Rust 1.100 の clippy (needless_range_loop) 対応 ✓ (2026-11-13)
- やったこと:
    - Rust 1.100 の clippy で `viterbi.rs` の文節内の区切り候補 (終了位置ごとの走査) が needless_range_loop になり、CI の check ジョブが落ちていた
    - 終了位置の範囲と `ends_at` のスライスを zip して回すようにした (挙動は同じ)
- 変更したファイル: jamo-core/src/viterbi.rs, doc/done.md
- よかったこと: 添字 end は node.start との比較にも使うので、enumerate + skip/take より範囲と zip した方が読みやすい
- 判断: `#[allow]` で黙らせる案は却下 (書き換えで素直に消せる)
- 残課題: `cargo clippy --all-targets` で出るテストコード側の警告 (bitvec.rs, ipadic/tests.rs) は CI の対象外なので残している

### T183 文節伸縮で文節を増やす ✓ (2026-11-13)
- やったこと:
    - 伸縮しても文節数が増えなかった。最後の文節は縮められず、縮めた文字を受け取った次の文節は 1 文節に固定されたまま再変換されていた
    - `viterbi::resize_convert`: 伸縮した文節までは境界を固定して変換し、後ろは通常の変換 (decode_nbest) で区切り直す。最後の文節を縮めると縮めた分が新しい文節になる
    - `resize_boundaries` + `try_convert_with_boundaries` の組を呼んでいた session / wasm / serve / ime_server を `resize_convert` に置き換え、`resize_boundaries` は公開をやめた。wasm と serve が返す boundaries は再変換結果の文節から計算する
    - 伸縮量 0 で添字が範囲外になり panic していたのを None にした
- 変更したファイル: jamo-core/src/viterbi.rs, jamo-core/src/viterbi/tests.rs, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/lib.rs, jamo-core/src/wasm.rs, jamo-cli/src/serve.rs, jamo-cli/src/ime_server.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: mozc 辞書で「今日は|いい天気」の最後の文節を縮めると「今日は|良い点|き」、「私の|名前は|中野です」の先頭を縮めると「私|の|名前は|中野です」になり、2 文節から 3 文節を作れる
- 判断: 本家 (segments.cc の Segments::Resize) は縮めた分を次の文節にだけ足して FREE にし、それより後ろの文節は区切りを保つ。jamo は伸縮した文節より後ろをまとめて区切り直す (文節ごとの FIXED/FREE 状態を持たずに済む)。伸ばす量は次の文節の長さで止めず、入力末尾までの文字数を超えたら None (本家と同じ)。以前は次の文節の長さ以上伸ばすと次の文節をちょうど吸収していた
- 残課題: 再変換で全文節の選択が先頭候補に戻る (伸縮前に選んだ候補を保たない) のは以前のまま

### fcitx5 で変換前の Shift+←/→ がアプリへ漏れる問題の修正 ✓ (2026-11-13)
- やったこと:
    - 変換前のキー処理が修飾なしの ←/→ だけを見ていたため、Shift+←/→ を受け取らずアプリへ渡し、アプリ側のカーソルや選択が動いていた
    - 変換前の Shift+←/→ を ←/→ と同じく preedit 内のカーソル移動にした。E2E に変換前の Shift+←/→ でカーソルが動くケースを足した
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/done.md
- よかったこと: testfrontend の sendKeyEvent の戻り値 (受け取ったか) で、アプリへ漏れたかを直接確かめられる
- 判断: 本家 mozc の MS-IME 式キーマップ (src/data/keymap/ms-ime.tsv) と同じく Composition の Shift+←/→ は MoveCursorLeft/Right にする。変換を始めて最初の文節を縮める案は、mozc のどのキーマップ (ms-ime / atok / kotoeri) にもないので却下
- 残課題: なし

### fetch-mozc.sh で取る mozc の版を固定できるようにする ✓ (2026-11-18)
- やったこと:
    - `fetch-mozc.sh` が mozc の master を決め打ちで取っていて、辞書を配る build が毎回違う版の辞書を作りえた
    - env `MOZC_REF` で取る commit か branch を選べるようにした (既定は master のまま)
    - mozc の LICENSE (BSD-3-Clause の表示) も辞書のディレクトリに取るようにした。辞書バイナリを配るときに README.txt と一緒に同梱する物が揃う
- 変更したファイル: scripts/fetch-mozc.sh, README.md, THIRD_PARTY_NOTICES, doc/done.md
- よかったこと: raw.githubusercontent.com は branch 名と同じ形で commit を受けるので、URL の 1 箇所を変えるだけで済む
- 判断: 固定する commit は jamo に持たず、辞書を配る側 (呼び出し側) が渡す。jamo の開発と CI は今までどおり master を追う

### nn を mozc と同じく常に ん にする ✓ (2026-11-21)
- やったこと:
    - nn + 母音を ん + な行にする行 (nna → んな など) と nnn の行を消し、mozc の表と同じく nn をその場で ん に確定するようにした (hanni → はんい、rennai → れんあい、zenninn → ぜんいん)。ん + な行は n を 3 つ打つ (konnna → こんな、konnnichiha → こんにちは)
    - 逆変換の ん を、次が母音/y/n なら nn、それ以外は n にした (かんい → kanni、かんな → kannna、ほんや → honnya)。n' は出さない
- 変更したファイル: jamo-core/src/romaji.rs, jamo-core/src/romaji/table.rs, jamo-core/src/romaji/tests.rs, THIRD_PARTY_NOTICES, doc/done.md
- よかったこと: 表から jamo 独自の行を消すだけで済み、flush の nn 特例も要らなくなった
- 判断: ん の綴りの決め方を、語の数ではなく誰がどれだけの手間を払うかで決めた。mozc やタイピングソフトで覚えた手は ん + な行をもともと n 3 つで打つので、nn = ん にしても失うものがない。nn + 母音を ん + な行にすると、その手で打つ ん + 母音が別の実在語になり (tanni → 単に、zenninn → 前任)、正しく打つには n' (JIS では Shift+7) か xn が要る。nn = ん の手間は n を 1 つ多く打つことだけで、nn + y と nn + 母音で決まりが食い違うことも無くなる。ん + な行を n 2 つで打つ手 (konna、jibunno) は 1 打増える。母音ごとに分ける案 (nna は んな、nni は んい) は、母音ごとの例外を覚える必要があるので却下した。nn + 母音の両方の読みを変換側で当てて選ぶ案は、未確定の読みと変換結果の読みが食い違い、読みを 1 つに決める前提が崩れるので今回は対象外
- 残課題: なし

### 一時英字モードの解除とかな英字混在の変換 (T200) ✓ (2026-12-08)
- やったこと:
    - 一時英字モードが確定かリセットでしか終わらず、R と誤って打って Backspace で消したあとの kyou が英字のまま入っていた。Backspace / Delete で preedit が空になったら英字モードを終えるようにした
    - かなの後ろに英字を打って変換すると (kyouRust)、英字モードの変換が全体を 1 文節の英字として扱い、かなが変換されなかった。英字だけのときに限って幅・大小文字の候補を出し、かなが混ざるときは通常の変換に通すようにした
    - ラティスが連続する ASCII 英字を数字列と同じく 1 語のノードにするようにした (Rust が R|u|s|t に割れない)
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/lattice.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 数字列のノードを作る箇所が「列の先頭でだけ、列の終わりまでを 1 語にする」形だったので、列の種類 (数字 / 英字) を選ぶだけで英字列にも使えた。mozc 辞書で kyouRust が 今日 | Rust の 2 文節になる
- 判断: 英字列の品詞 ID とコストは数字列と同じく辞書の数詞から借りる (名詞相当で後ろに助詞が付く)。英字と数字の混ざった列 (abc123) は別々のノードにし、まとめた語は作らない。英字モードを終える条件は「空になったとき」だけにし、かなが残っている間は英字のまま (kaR で R を消しても英字モード)。mozc も一時英字モードは英字が残る間続く
- 残課題: 英字モードは確定まで続くので、kyouhaRustwokaku の wokaku は英字のまま。英字のあとにかなへ戻る手段は set_alpha だけで、fcitx5 にはそのキーが無い

### fcitx5 の Shift+Space / Shift+変換 (T201) ✓ (2026-12-08)
- やったこと:
    - Shift を押したままの Space が変換キーの判定に掛からず、空白の文字入力として扱われていた。入力中は読みに空白が入り、変換中は確定して空白の preedit が新しく始まっていた
    - 入力中の Shift+Space / Shift+変換 を変換、変換中を前の候補への移動にした。E2E にケースを足した
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 変換キーの判定を 1 つの関数にまとめ、Shift の有無は呼び出し側が渡す形にしたので、入力中と変換中で同じ判定を使える
- 判断: 本家 mozc の MS-IME 式キーマップ (ms-ime.tsv) と同じく、Conversion の Shift+Space / Shift+Henkan は ConvertPrev にする。Shift を文字キーの判定から外す案は、大文字と記号が打てなくなるので取らない。未入力のときの Shift+Space は今までどおりアプリへ渡す
- 残課題: なし

### fcitx5 の候補数の拡大と PageUp / PageDown (T202) ✓ (2026-12-08)
- やったこと:
    - 文節ごとの候補を 9 件しか取らず、一覧が常に 1 ページだったので、同音語の多い読み (こう など) で 10 番目以降の字を選べなかった。候補数を 45 (9 件 × 5 ページ) にした
    - 変換中の PageDown / PageUp を受け取らずアプリへ渡していた (裏のアプリがスクロールする)。一覧を出して前後のページの先頭の候補へ動くようにした。入力中の PageDown / PageUp も ↑/↓ と同じく受け取るだけにした
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 一覧のページは選択中の候補から決めている (selected / kPageSize) ので、ページ移動は「次のページの先頭を選ぶ」だけで済み、ページの状態を別に持たなくてよい
- 判断: 候補数はページ件数の倍数で持つ (kPageSize * 5)。44 文字の文を 200 回変換して 1 文あたり 493 us (9 候補) → 603 us (45 候補) で、キー 1 打の中では見えない。ページの端では反対の端へ回る (Space での候補移動が末尾から先頭へ回るのと揃える)。FcitxKey_Next / FcitxKey_Prior は Page_Down / Page_Up と同じ keysym なので判定は 1 つ
- 残課題: 45 件を超える同音語は出ない。候補を必要になったページの分だけ取る形にすれば上限を無くせる

### fcitx5 で変換中に打った合成を始めない文字を素通しする (T203) ✓ (2026-12-08)
- やったこと:
    - 変換中の文字入力は、どの文字でも確定して次の preedit に入れていた。未入力のときはアプリへ素通しする文字 (括弧、コロン、引用符など) が、変換の直後に打つと preedit に入り、もう一度 Enter を打たないとアプリに届かなかった
    - 変換中に合成を始めない文字を打ったら、確定してからキーをアプリへ渡すようにした。Tab などの制御文字も同じ扱いになり、preedit に入らない
    - 入力中の制御文字 (Tab) も preedit に入れないようにした
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 合成を始める文字かの判定 (startsComposition) が未入力のときと同じ関数なので、「未入力なら素通しする文字は、変換の直後でも素通しする」が 1 つの判定で揃う
- 判断: 素通しする文字はアプリがそのまま受け取る (括弧の自動補完やショートカットがアプリの側で働く)。確定文字列として IME から送る案は、アプリから見てキー入力でなくなるので取らない。入力中 (変換前) に打った括弧は今までどおり preedit に入る (読みの途中の記号は変換で全角/半角を選べる)
- 残課題: 入力中の Tab は処理せずアプリへ渡る。mozc は予測候補の選択に使うが、jamo の fcitx5 には予測の UI が無い

### 英字への変換で打った綴りを保つ (T204) ✓ (2026-12-08)
- やったこと:
    - 半角英字 / 全角英字への変換が、かなを逆変換した綴りを出していた。かなに 1 通りでない綴りは戻らず、cat → kat、code → kode、coffee → koffee、linux → xinux になっていた
    - Session が打ったキーの並びを持ち、英字への変換でそれを返すようにした
    - 末尾の Backspace では、打ち直すと今の preedit の先頭になる最長の打鍵を残し、足りないかなは逆変換で補う (cokyo の ょ を消すと coki)。preedit が空になったら最初から追い直す
    - カーソルを末尾以外に置いた入力・削除、Delete、明示の英字モード切替、部分確定、ASCII でない文字の入力のあとは打鍵列を使わず、今までどおりかなから逆変換する
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-fcitx5/test/testjamo.cpp, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: Backspace のあとの打鍵列を「打ち直して preedit と比べる」で決めたので、ローマ字の表の中身 (何打でどのかなが出るか) を Session が知らなくてよい。nn や促音の打ち方が変わっても追随する
- 判断: 打鍵列とかなの対応を 1 打ごとに記録する案 (かな 1 文字ごとに元の打鍵を持つ) は、1 打で 2 文字出る綴り (kya) や 2 打目で前の字が変わる綴り (nn、促音) の対応を Session が持つことになるので取らない。途中を編集したあとは打鍵列を直さず捨てる (編集の種類ごとに直し方を持たない)。その後は preedit を空にするか確定するまで逆変換になる
- 残課題: 途中を編集したあとの英字変換は今までどおり kat などになる。学習は英字変換を記録しないまま

### cbindgen が辞書フォーマットの内部定数をヘッダに出さないようにする ✓ (2026-12-08)
- やったこと:
    - README の手順 (`cbindgen --config jamo-core/cbindgen.toml -o jamo-core/include/jamo.h jamo-core`) でヘッダを作り直すと、辞書フォーマットの内部定数 (`VERSION`、`HEADER_LEN`、`SEC_*`、`KIND_*` など 29 個) が `#define` として加わっていた
    - `bindict` の `format` と `charcode` に `cbindgen:ignore` を付け、作り直したヘッダがリポジトリのものと一致するようにした
- 変更したファイル: jamo-core/src/bindict/mod.rs, doc/done.md
- よかったこと: 除外をモジュールの宣言に書いたので、フォーマットに定数を足しても除外の一覧を直さなくてよい
- 判断: cbindgen.toml の `[export] exclude` に名前を並べる案は、定数を足すたびに一覧を直すことになるので取らない。`item_types` で定数を出さない案は `JAMO_*` も消える
- 残課題: なし

### 半角カタカナへの変換 (T205) ✓ (2026-12-08)
- やったこと:
    - 半角カタカナを出す手段が無かった。`kana::to_half_katakana` と `Transform::HalfKatakana`、C API の `JAMO_TRANSFORM_HALF_KATAKANA` を足し、`jamo.h` を作り直した
    - 濁音・半濁音は 2 文字にし (が → ｶﾞ、ぱ → ﾊﾟ)、長音と和文の句読点 (ー。「」、・) も半角にする。全角の英数字・記号は半角に、小書きの無い字 (ヮヵヶ) は大きい字にする
    - fcitx5 の F8 を半角カタカナにし、無変換で ひらがな → 全角カタカナ → 半角カタカナ を巡回するようにした
    - 文字種変換の巡回の位置 (直前の種別) を、変換やカーソル移動などほかの操作を受け取ったときに最初へ戻すようにした。前の文字種変換の種別が残り、変換し直したあとの無変換やカタカナひらがなキーが途中から始まっていた
- 変更したファイル: jamo-core/src/kana.rs, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/capi.rs, jamo-core/src/capi/tests.rs, jamo-core/include/jamo.h, jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 全角と半角を同じ並びの 2 つの文字列で持ち、位置で対応させたので、対応表を 1 行ずつ目で確かめられる
- 判断: 半角カタカナで確定した読みは、全角カタカナと同じく学習する (英字への変換だけ学習しない、の決まりを変えない)。無変換の巡回の位置は Session に持たせず fcitx5 の側で持つ (どのキーで何を巡回するかはホストが決める)
- 残課題: Ctrl+O (MS-IME の半角カタカナ) は Ctrl 系のキーをまとめて直すタスク (T207) で足す

### fcitx5 の数字キーで選んだ候補を確定へ進める (T206) ✓ (2026-12-08)
- やったこと:
    - 候補一覧の数字キーが候補を選ぶだけで、一覧は出たまま、確定には Enter がもう 1 打要った
    - 数字キーで選んだら一覧を閉じ、後ろに文節があれば次の文節へフォーカスを進め、最後の文節 (文節が 1 つのときも) ならそのまま確定するようにした。候補のクリックも同じ動きにした
    - 一覧の今のページに無い番号は、何もせずキーだけ受け取る (今までと同じ。E2E で固定した)
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 数字キーとクリックが同じ関数 (selectCandidate) を通っていたので、動きを 1 箇所で揃えられた
- 判断: 選んだあとの動きは「次の文節へ進む、無ければ確定」の 1 つにする。数字を押す時点でその文節は決まっているので、残りの仕事 (次の文節か、確定か) まで進める。最後の文節で選び直したいときは ↑↓ / Space で動かして Enter で確定する
- 残課題: テンキーの数字は候補の選択にならない (文字として確定して次の入力を始める)

### fcitx5 の合成中の Ctrl 系キー (T207) ✓ (2026-12-08)
- やったこと:
    - Ctrl+U / I / P / T (F6 / F7 / F9 / F10 と同じ) が効いていなかった。fcitx5 は修飾つきの英字を大文字の keysym に正規化して渡すのに、小文字の keysym と比べていた。比べる側も同じ正規化を通すようにし、Ctrl+O (半角カタカナ) を足した
    - 合成中の Ctrl+H / D / B / F / A / E / N / G / M / J がアプリへ渡っていた (端末では preedit を残したまま行の編集や改行が起きる)。BackSpace / Delete / ← / → / Home / End / ↓ / Escape / Enter / Enter に読み替えて処理するようにした
    - 変換中の Home / End を受け取らずアプリへ渡していた。先頭 / 末尾の文節へ動くようにした
    - isConvertKey の既定引数が explicit なコンストラクタを波括弧で呼んでいてコンパイラの警告が出ていたのを直した
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: Ctrl 系のキーを入口で単独キーに読み替えたので、入力中と変換中の処理には 1 行も足さずに済み、単独キーと動きが食い違わない (Ctrl+H は変換中なら BackSpace と同じく変換取消)
- 判断: Ctrl+P は今までどおり全角英字 (F9) にし、↑ にはしない (MS-IME の割当を優先し、Emacs 式の前候補は Shift+Space と ↑ で足りる)。読み替えるのは挙げたキーだけで、ほかの Ctrl+英字 (Ctrl+C など) は合成中も今までどおりアプリへ渡す
- 残課題: 合成中の Ctrl+C / Ctrl+W などは preedit を残したままアプリへ渡る。Ctrl+K / Ctrl+L (文節の伸縮) は割り当てていない

### fcitx5 で辞書が無いことを知らせる (T208) ✓ (2026-12-08)
- やったこと:
    - 辞書が見つからないか開けないと、Jamo に切り替えてもキーが全部アプリへ素通しになり、理由は fcitx5 のログにしか出なかった
    - Jamo に切り替えたときとキーを打ったときに、入力パネルの補助テキストで「Jamo: 辞書が見つかりません (探した場所)」を出すようにした。キーは今までどおりアプリへ渡す。ほかの入力メソッドへ切り替えたときとリセットで消す
    - E2E に辞書なしで起動するケースを足した (`testjamo --no-dict`、ctest では testjamo-nodict)。テストの準備 (入力メソッドの並びと入力コンテキスト) を関数に分けた
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, jamo-fcitx5/test/CMakeLists.txt, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 辞書なしのケースは辞書ファイルを使わないので、辞書を置いていない環境でも skip されずに走る
- 判断: 括弧の中は決まった文 (`~/.local/share/jamo/mozc.dict`) ではなく実際に探した場所を出す (`$JAMO_DICT` を指していればそのパス、`$XDG_DATA_HOME` があればその下)。決まった文だと、環境変数で別の場所を指しているときに直す場所を間違える。キーを消費して何も打てなくする案は、辞書を置くまでその窓で文字が打てなくなるので取らない
- 残課題: 辞書を置いたあとは fcitx5 を再起動するまで読み直さない

### README のクイックスタートを mozc 辞書にする (T209) ✓ (2026-12-08)
- やったこと:
    - README 冒頭のクイックスタートが IPAdic (Top-1 48.1%) の手順で、初めて試す人が推奨の mozc 辞書 (Top-1 96.4%) ではない方の精度を見ることになっていた
    - クイックスタートを mozc 辞書の取得と構築にした。IPAdic の手順と辞書マージは「辞書」の節へ移した
- 変更したファイル: README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: CLI は `--dict` を省くと `data/mozc.dict` を先に探すので、クイックスタートの変換のコマンドは辞書の指定なしのまま使える
- 判断: クイックスタートのコマンドは `--release` に揃える (mozc 辞書の構築はデバッグビルドだと遅い)。IPAdic は消さずに残す (mozc 辞書を使えないときの代わりと、辞書マージのベース)
- 残課題: なし

### jamo-cli の --help / --version (T210) ✓ (2026-12-08)
- やったこと:
    - `jamo --help` が「Unknown command」で失敗し、`jamo convert --help` は `--help` という文字列を変換していた (辞書も読みに行く)。バージョンを出す手段も無かった
    - `-h` / `--help` で使い方を標準出力に出して終了コード 0 で終わるようにした。サブコマンドの後ろの `--help` / `-h` は、辞書を読む前にそのコマンドの使い方を出す
    - `-V` / `--version` で `jamo <バージョン>` を出すようにした
    - 使い方の文をサブコマンドごとに 1 箇所で持ち、全体のヘルプ・コマンドのヘルプ・引数不足のエラーで同じ文を使うようにした
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: サブコマンドのヘルプを振り分けの手前で見るので、各コマンドの引数の読み取りには手を入れずに済んだ
- 判断: 引数なしの実行は今までどおり使い方を標準エラーに出して終了コード 1 (頼まれたヘルプは標準出力と 0、使い方の誤りは標準エラーと 1)。引数パーサのクレート (clap) は入れない (コマンドが 6 つで、位置引数と数個のオプションしか無い)
- 残課題: `--help` という文字列そのものは変換できない。知らないオプション (`--dcit` など) は今までどおり変換する文字列として扱う

### jamo-cli の辞書探索に JAMO_DICT とデータホームを足す (T211) ✓ (2026-12-08)
- やったこと:
    - `--dict` を省くとカレントディレクトリからの `data/` しか探さず、リポジトリの外で実行すると、辞書を fcitx5 用に `~/.local/share/jamo/` へ置いてあっても「no dictionary available」になっていた
    - 探す場所に `$JAMO_DICT` と、`$XDG_DATA_HOME/jamo/` (未設定なら `$HOME/.local/share/jamo/`) の `mozc.dict`、`ipadic.dict` を足した
    - 見つからないときのヒントが「IPAdic を data/ipadic/ に置く」だけだったのを、探した場所の一覧と mozc 辞書の作り方にした
    - `--dict` や `$JAMO_DICT` が無いパスを指しているとき、辞書ソースとして読みに行って panic していたのを、「dictionary not found」で終了コード 1 にした
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: テストは作業 dir・HOME・環境変数を差し替えて実行ファイルを起こすので、探す順番を実物で確かめられる (テスト用の辞書は 1 語の CSV から `dict build` で作る)
- 判断: 順番は、明示の指定 (`--dict`、`$JAMO_DICT`) → カレントのバイナリ → データホームのバイナリ → カレントの辞書ソース。カレントをデータホームより先にするのは、リポジトリの中で作り直した辞書をすぐ試せるようにするため。辞書ソースを最後にするのは、ソースからの構築が毎回数秒かかるため。`$JAMO_DICT` が無いパスを指していたら、ほかを探さず失敗する (指したつもりの辞書と違う辞書で動かない)。環境変数とデータホームの決まりは fcitx5 アドオン (`$JAMO_DICT` → データホームの mozc.dict → ipadic.dict) と揃えた
- 残課題: Windows のデータホーム (`%APPDATA%`) は見ない

### jamo-cli convert の標準入力と複数の文字列 (T212) ✓ (2026-12-08)
- やったこと:
    - `jamo convert` は文字列を 1 つしか変換せず、2 つ目以降の引数を黙って捨てていた。ファイルやほかのコマンドの出力を変換するには 1 行ごとに起動するしかなかった
    - 引数の文字列を順に変換して 1 行ずつ出すようにした
    - 文字列を省いたとき、標準入力が端末でなければ標準入力を 1 行ずつ変換するようにした。空行は空行のまま出し、入力と出力の行が対応する。行末の CR は除く
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 辞書を 1 回開いて何行でも変換するので、行ごとに起動するのに比べて辞書を開く手間が 1 回で済む
- 判断: 標準入力を読むのは文字列を省いたときだけにし、`-` のような印は作らない (`reading` と `candidates` に合わせて、引数があれば引数を使う)。端末から文字列なしで実行したときは、今までどおり使い方を出して終了コード 1 (入力待ちで止まって見えるのを避ける)。空行を飛ばす案は、入力と出力の行がずれるので取らない
- 残課題: 文字列を省き、標準入力に何も繋がっていない場合 (`</dev/null`、cron) は、何も出さず終了コード 0 で終わる (以前は使い方を出して 1)。`reading` と `candidates` は標準入力を読まない

### 確定した ん のあとの英字変換を preedit と揃える (T213) ✓ (2026-12-08)
- やったこと:
    - `kan` を変換か文字種変換して取り消し、続けて `i` を打つと preedit は `かんい` なのに、F10 は `kani` (打ち直すと `かに`) を返していた。カーソルを動かして戻したあとも同じ (`かんあ` に `kana`)
    - 取消やカーソル移動は未確定の `n` を `ん` に確定するが、打鍵列は `n` 1 つのままだった。続きを打つ前に、`n` を足して打ち直すと今の preedit になるなら打鍵列の `n` を `nn` にするようにした
    - `feed` を、打鍵列を追う部分と preedit に入れる部分 (`input`) に分けた。打ち直しは `input` だけを使う
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 「打ち直すと今の preedit になるか」で確かめるので、英字モードの途中など `n` が確定していない場面では打鍵列を変えない
- 判断: `n` を足すのは続きを打つときだけ (`can` を変換して取り消し、そのまま F10 なら `can`)。確定した時点で足す案は、英単語の末尾の n が nn になるので取らない
- 残課題: `katta` の `た` を消して `te` を打つと、F10 は `kaxtute` (打ち直せば `かって` に戻るが、`katte` ではない)

### jamo-cli が指定された辞書ファイルをそのまま開く (T214) ✓ (2026-12-08)
- やったこと:
    - `$JAMO_DICT` や `--dict` に拡張子が `.dict` でない辞書バイナリ (`jamo.bin` など) を指すと、CLI は拡張子を `.dict` に差し替えたパスを探して「dictionary not found」になっていた。fcitx5 アドオンは同じ `$JAMO_DICT` をそのまま開くので、同じ設定で片方だけ動かなかった
    - 指されたパスがファイルなら、その辞書バイナリを開くようにした
- 変更したファイル: jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: ファイルかどうかを先に見るだけなので、`--dict data/mozc` (ディレクトリ) で隣の `data/mozc.dict` を使う今までの動きは変わらない
- 判断: 拡張子の差し替えをやめる案は、`--dict data/mozc` で辞書ソースを毎回構築することになるので取らない
- 残課題: なし

### fcitx5 の変換中の Delete でアプリの文字を消さない (T215) ✓ (2026-12-08)
- やったこと:
    - 変換中に Delete (Ctrl+D も Delete に読み替える) を押すと、変換を確定したうえで Delete がアプリへ渡り、確定した文字列の後ろの 1 文字が消えていた。fcitx5 は Delete の keysym を文字 U+007F として返すので、「合成を始めない文字は確定してアプリへ渡す」の分岐に入っていた
    - 変換中の Delete は何もせずに受け取るようにした
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: Ctrl+D は Delete に読み替えてから同じ分岐を通るので、分岐は 1 つで済む
- 判断: 変換取消 (BackSpace と同じ) にする案もあるが、変換中の preedit にはカーソルの後ろの文字が無く、消すものが無いので何もしない
- 残課題: KP_Delete は入力中も変換中も扱っていない (アプリへ渡る)

### fcitx5 の辞書の通知を「見つからない」と「開けない」に分ける (T216) ✓ (2026-12-08)
- やったこと:
    - 辞書のファイルがあるのに読めないとき (壊れている、フォーマットが古い) も「Jamo: 辞書が見つかりません (パス)」と出ていて、そのパスに辞書がある人には原因が分からなかった
    - ファイルが無いときは今までどおり「辞書が見つかりません (探した場所)」、あるのに読めないときは「辞書を開けません (辞書のパス)」を出すようにした
    - E2E に、辞書でないファイルを指す `testjamo --bad-dict` (ctest の testjamo-baddict) を足した
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, jamo-fcitx5/test/CMakeLists.txt, README.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 辞書が無いときの E2E は出る文を引数で受け取るだけで、読めないときの確認にもそのまま使えた
- 判断: 読めない理由 (サイズ、マジック、バージョン) までは出さない。C API の `jamo_engine_open` は理由を返さず、対処はどれも辞書の作り直しで同じ
- 残課題: なし

### 候補を入力に取る小型変換モデルの作り方と実測 (T220) ✓ (2026-12-30)
- やったこと:
    - jamo の文節候補 (上位 4 つ) を読みの各文字に重ねて入力する、文字単位の変換モデルを学習して測った。AJIMEE-Bench 136/200 (jamo 単体 101)、IME-bench v1 802/1000 (同 670)、全体を 8 bit にして 135 / 798
    - データの取得から学習、C での実行と採点までのスクリプトを `scripts/neural/` に、結果・手順・学習データのライセンスを doc/neural.md に置いた
- 変更したファイル: scripts/neural/ (fetch_corpus.sh, bench_guard.py, prep_data.py, jamo_candidates.py, pack_candidates.py, bench_candidates.py, model.py, train.py, export.py, infer.c, score.py), doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 候補の文字を入力と同じ文字表から引いて順位ごとの行列を通すだけで、読み 1 文字あたり 4·d² の積和しか増えない
    - ハッシュ n-gram 表は表の有無だけを変えた学習で比べ、IME-bench が 24〜25 問増えた。計算は 1 トークンあたり約 6 千回の積和しか増えない
    - C の実行が PyTorch の出力と 1200 問のうち 1199 問で一致することを確かめてから 8 bit 化を測ったので、8 bit での差を量子化の差として読めた
- 判断:
    - 重みは配らず、作り方だけを置く。学習データは Wikipedia (CC BY-SA 4.0) と Common Crawl 由来の Web 文 (ODC-BY 1.0) で、条件が学習済みの重みに及ぶかが決着していない
    - モデルの出力と jamo の第 1 候補のどちらかを選ぶ仕組みは入れない。n-gram 表なしのモデルで試すと IME-bench が 8〜9 問増えるだけで、計算は約 1.2 倍になる
    - 大きさは DM250 (Cortex-A7 408 MHz、1 スレッド) で 1 変換 0.5 秒に収まる見積もりから決めた
- 残課題: 実機での速さは測っていない (見積もりだけ)。jamo 本体への組み込み (Rust の推論) は無い。seed を変えた繰り返しと、同じ大きさで候補を入力しないモデルとの比較をしていない。2 つのベンチマークは学習中の採点に繰り返し使ったので、どちらにも無い文での確認が要る

### SDOT の無い ARM 向けの 8 bit 実行と、命令数での速さの確認 (T221) ✓ (2026-12-31)
- やったこと:
    - 小型変換モデルの 8 bit の実行を、内積命令 (SDOT) の無い ARM 向けに速くした `scripts/neural/infer_neon.c` を足した。重みを 4 行ずつ 32 列ごとに交互に並べ、プロンプトを層ごとにまとめて通し、丸めと exp と GELU を C ライブラリを呼ばずに計算する。32 bit ARM の内積は NEON を手で書いた
    - Cortex-A7 向けのビルドを qemu-arm で動かして命令を数えた。1 変換の平均は `infer.c` の 180.0M から 53.2M に減った。Apple M4 の SDOT を使わないビルドで、1 変換の中央値は 4.6 ms から 1.9 ms になった
    - doc/neural.md の速さの段落を、公表ベンチマークからの見積もり (0.23〜0.46 秒) から、数えた命令数と 408 MHz のサイクル数の関係に書き直した
- 変更したファイル: scripts/neural/infer_neon.c, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 関数ごとの命令数を先に数えたので、直す場所が決まった。`infer.c` は内積が 81% (積和 1 回に約 1 命令) で、残りの多くは丸めと erf と exp の C ライブラリ呼び出しだった
    - 3 つの計算を `infer.c` と同じに戻すビルド (`-DREF_MATH`) を残したので、重みの並べ替えとまとめ計算の正しさを、出力が 1200 問すべて一致することで確かめられた
- 判断:
    - 32 bit ARM の内積だけインラインアセンブラにした。ベクトルレジスタが 16 本しか無く、intrinsics では 4 行分の累算がスタックに出て、内積の命令数が約 2 倍になる
    - 8 bit 同士の積を 2 つまで 16 bit のまま足してから 32 bit に広げる。重みも入力も ±127 に収めているので溢れない
    - `infer.c` は書き換えず、別のファイルにした。`infer.c` は f32 と 8 bit を同じ素直な計算で比べるためのもので、PyTorch の出力との一致を確かめる基準になっている
    - 前の見積もり (毎秒 0.31G〜0.61G 積和) は doc から消した。調整済みのライブラリの速さを `infer.c` に当てはめたもので、`infer.c` の命令数 (0.5 秒に収まるのは 1 命令 1.1 サイクル以下のとき) と合わない
- 残課題: 実機 (DM250) での時間は測っていない。命令数は時間ではなく、Cortex-A7 で 1 命令に何サイクルかかるかは分からない。内積を呼ぶ前後の処理 (命令数の約 1 割) と、生成する 1 文字ごとに全部の文字を採点する出力表 (積和の 1 割強) には手を付けていない

### 文節境界ペナルティの無い辞書を作らない・開かない (T217) ✓ (2026-12-31)
- やったこと:
    - `boundary.def` を取るようになる前に取得した mozc の辞書ソースから作った辞書は、文節境界ペナルティの表が空のまま読み込まれて動いていた。文頭の助詞が勝ち、とみ が と|見 の 2 文節に割れて 富 が候補に出なかった
    - mozc 形式の辞書ソースに `boundary.def` が無ければ `jamo dict build` を失敗させ、`scripts/fetch-mozc.sh` での取り直しを伝える。CLI は辞書ソースの読み込み失敗を panic ではなくエラー文と終了コード 1 で返す
    - 辞書フォーマットを v4 に上げ、boundary セクションを必須にした (IPAdic は全て 0 の表)。v3 の辞書は開かず、エラー文が `jamo dict build` での作り直しを伝える
    - 精度テスト、逆変換テスト、ベンチは、辞書ファイルや辞書ソースがあるのに開けないとき、skip せずに失敗する
    - `jamo dict info` は辞書フォーマットの実際のバージョンを出す
- 変更したファイル: jamo-core/src/bindict/ (format.rs, build.rs, mod.rs, charcode.rs, tests.rs), jamo-core/src/mozc.rs, jamo-core/src/ipadic.rs, jamo-core/tests/accuracy_test.rs, jamo-core/tests/reverse_test.rs, jamo-core/benches/convert_bench.rs, jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, README.md, doc/dict-format.md, doc/bench.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 動く辞書と動かない辞書を `jamo dict info` で並べると、大きさの違う節が boundary だけで、原因を 1 つの節に絞れた
    - 同じ辞書ソースから全て 0 の表で辞書を作ると とみ が と見 になり、原因と回帰テストの効きを同じ手順で確かめられた
- 判断:
    - ビルドをエラーにするだけでなく、辞書フォーマットも上げた。すでに置かれている表の無い辞書は、ビルドを直しても黙って動き続ける
    - IPAdic にも全て 0 の表を持たせ、「表が無い」という状態を無くした。読み込み側の分岐が消え、辞書は約 5 KB 増えるだけ
    - C API の `jamo_engine_open` は今までどおり理由を返さない。fcitx5 は「辞書を開けません」を出し、対処は辞書の作り直しで同じ
- 残課題: 既存の辞書バイナリは全て作り直しが要る

### jamo-core の 8 bit 推論とモデルファイル (T222) ✓ (2026-12-31)
- やったこと:
    - 候補を入力に取る小型変換モデルの推論を jamo-core の `neural` モジュールに Rust で書いた。重みは行ごとの倍率つきの 8 bit、行列に入れるベクトルもそのつど 8 bit にし、4 行ずつ 32 列ごとに並べた重みとの整数の内積で計算する。プロンプトは層ごとにまとめて通し、生成は 1 文字ずつ進める
    - モデルファイル (`JAMN` v1) を決めた。文字表と 8 bit の重みを推論で読む並びのまま持ち、mmap で開く。`jamo model build` が学習スクリプトの重みと文字表から作る
    - `jamo model info` (形と大きさ)、`jamo model run` (学習スクリプトのプロンプトファイルを通し、C ランナーと同じ形の出力と時間を出す) を足した
    - C ランナー `infer_neon.c` に `-DJAMO_MATH` を足した。exp と GELU と f32 の内積を jamo-core と同じ式で計算し、出力を突き合わせられる
    - 辞書の mmap を `storage.rs` に移し、モデルファイルと同じものを使う
    - `*.model` を git の管理から外した (重みは配らない)
- 変更したファイル: jamo-core/src/neural/ (mod.rs, format.rs, build.rs, kernel.rs, tests.rs), jamo-core/src/storage.rs, jamo-core/src/bindict/mod.rs, jamo-core/src/lib.rs, jamo-cli/src/model.rs, jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, scripts/neural/infer_neon.c, .gitignore, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 浮動小数の演算の順序をコードで決め、exp と GELU を四則演算だけで書くと、x86-64 と Cortex-A7 向けのビルドで出力が 1 ビットも違わなかった。C ランナーも同じ式にすると 1200 問すべて一致し、数問のずれが移植の誤りでないことを切り分けられた
    - 「プロンプトをまとめて通す」と「1 位置ずつ通す」が全ビット一致することをテストにすると、重みの無い CI でもまとめ処理の誤りを検出できる
    - 行列に入れるベクトルを 16 bit で持つと、x86-64 では手書きの SIMD なしで C ランナーと同じ命令数になった (8 bit のまま渡す形は 6 倍遅かった)
- 判断:
    - C ランナーを呼ぶのではなく Rust で書き直した。jamo-core は C コンパイラなしでビルドでき、クロスビルドの手順が変わらない
    - 出力を C ランナーの既定のビルドと同じにはしなかった。C ライブラリの exp と erf は実装ごとに最後の桁が違い、同じ値を全ての環境で出せない
    - GELU の表はモデルファイルに入れず、開くときに計算する。ファイルは重みと文字表だけを持つ
    - 壊れたモデルファイルは開くときに形と大きさで断る。重みの値が壊れていても、答えが壊れるだけで panic しない
- 残課題: 32 bit ARM では内積がベクトル命令にならず、Cortex-A7 向けのビルドは 1 変換に約 4 億命令かかる (T223)。変換への組み込み (T224)

### 32 bit ARM (NEON) 向けの内積 (T223) ✓ (2026-12-31)
- やったこと:
    - 8 bit の内積 (4 行 × 32 列ずつ) と、注意で使う f32 の内積と重みつきの和を、NEON の命令列で手で書いた (`kernel_arm.rs`)。cargo の `neon` feature で選ぶ。行列に入れるベクトルは、このビルドでは 8 bit のまま持つ
    - 内積は整数の和を f32 にして返す形にした。行列積は行ごとの倍率を 4 行ぶんまとめて読む
    - 注意の重みつきの和と GELU の表引きを、コンパイラが短い命令列にできる形に書き直した
    - CI に `arm` ジョブを足した。ARMv7 向けに `neon` ありとなしでビルドし、`qemu-arm` の上で推論のテストを走らせる
    - f32 の内積と重みつきの和を、1 要素ずつの計算と全ビット比べるテストを足した
- 変更したファイル: jamo-core/src/neural/kernel_arm.rs, jamo-core/src/neural/kernel.rs, jamo-core/src/neural/mod.rs, jamo-core/src/neural/tests.rs, jamo-core/Cargo.toml, .github/workflows/ci.yml, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - QEMU のプラグインで命令数を基本ブロックごとに数えると、どのループが重いかがそのまま出る。行ごとの倍率を 1 バイトずつ読んでいた箇所は、内積そのものの 3 割ぶんの命令を使っていた
    - 「どの環境でも同じ出力」のテスト (出力のビットのハッシュ) が、手書きの命令列が壊すレジスタの申告漏れを捕まえた。NEON を使う指定の無いビルドでは `q` の名前の clobber が捨てられる。`d` の名前で挙げると、どのビルドでも効く
    - Cortex-A7 向けのビルドの出力は、x86-64 のビルドと 1200 問すべて一致した
- 判断:
    - `unsafe` を `kernel_arm.rs` の 1 ファイルに置いた。32 bit ARM の NEON の組み込み関数は安定版の Rust で使えず、コンパイラは 8 bit の内積も f32 のループもベクトル命令にしない (安全な Rust だけでは Cortex-A7 で 8 倍の命令がかかる)。リポジトリの決まり (`unsafe` は C API だけ) の、この 1 件に限った例外
    - NEON の有無は cargo の feature で選ぶ。安定版の Rust では 32 bit ARM の `target_feature = "neon"` を `cfg` で見られない。`neon` を付けて NEON の無い CPU 向けにビルドすると、アセンブルで止まる
    - 命令列の中でアセンブラの `.fpu` 指定は使わない。Rust が `asm!` で保証している指定の一覧に無い
    - 丸め、GELU、正規化は手で書かなかった。内積ではないので、`unsafe` を広げる判断を分けた (T226)
- 残課題: Cortex-A7 向けのビルドは 1 変換に平均 73.8M 命令で、C ランナーの 53.2M に届いていない。差は f32 のまま 1 要素ずつ計算している部分 (T226)。実機での時間は測っていない

### 小型変換モデルを変換に組み込む (T224) ✓ (2027-01-01)
- やったこと:
    - `Session::convert` が「読み全体の変換結果を出す関数」を受け取るようにした (引数が 1 つ増えた)。出力があれば、その文節分けで文節ごとの候補を作り、出力の該当部分を各文節の第 1 候補にする (学習済みの表層はさらにその前)。文節の伸縮と部分確定のあとも、両端が出力の語の切れ目に合う文節では出力が先頭に来る
    - モデルの出力を読みに位置合わせする `neural::align` を足した。読みと出力を同時に端まで読む道のうち、辞書の語とかなのままの文字で説明できない部分が最も少ないものを探し、その道の上の語だけのラティスを変換と同じコストで解く
    - `neural::Converter` を足した。jamo の変換の文節ごとの上位候補から学習のときと同じ形のプロンプトを作り、生成し、位置合わせして返す
    - Session が左文脈 (確定してきた文字列の末尾 64 文字) を持つようにした。`set_left_context` で置き換えられ、`reset` で空に戻る
    - C API に `jamo_engine_load_model` と `jamo_session_set_left_context` を足した。モデルを読んだエンジンの `jamo_session_convert` はモデルを使う
    - `jamo convert` と `jamo candidates` に `--model FILE` と `--context TEXT` を足した
    - `scripts/neural/bench_session.py` を足した。2 つのベンチマークを IME と同じ経路で変換する
- 変更したファイル: jamo-core/src/neural/align.rs, jamo-core/src/neural/mod.rs, jamo-core/src/neural/tests.rs, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/lattice.rs, jamo-core/src/capi.rs, jamo-core/src/capi/tests.rs, jamo-core/include/jamo.h, jamo-cli/src/main.rs, jamo-cli/tests/cli_test.rs, scripts/neural/bench_session.py, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - Session がモデルではなく関数を受け取る形にすると、Session のテストは決まった文字列を返す関数で書け、重みの無い CI で全部走る
    - 1200 問を IME と同じ経路で変換して文節の切れ方を jamo 単体と比べると、位置合わせの誤りが一覧で見えた (説明できない語が 2 つ以上あると、そのあいだ全部が 1 文節になる。数字が 1 桁ずつに割れる。読みを書き落とした出力がそのまま第 1 候補になる)。どれも正解数には出ない
    - 説明できない部分のコストを読みの長さに比例させないと、辞書の語をつないだ道より、全体を 1 語にした道が安くなる。実際の辞書は語のコストが正で、テスト用の辞書のコストを同じ符号にすると再現した
- 判断:
    - モデルの出力は、文節分けごと採用する。jamo の文節分けのままでは、文節の切れ目が合わない文でモデルの出力を置けない
    - 位置合わせは、出力の文字と辞書の語の一致だけで決める。モデルに位置を出させる形 (学習のやり直し) にはしない
    - 左文脈が無く 1 文節だけの読みには、モデルを使わない。単語だけを打つと、モデルは「とみ」をかなのままに、「きょう」を「京」にする
    - 読みの一部を書き落とした出力は使わない。打った内容が確定した文字列から消えるのは、変換の誤りより悪い
    - 出力の数字の並びと英字の並びの途中では切らない。変換のラティスが入力の数字列と英字列を 1 語にするのと同じ
    - 学習済みの表層をモデルの出力より前に置く順序は変えなかった。選び直した結果が次も先頭に出る、という今の約束を保つ
- 残課題: 学習は確定した文節を全て記録するので、モデルの出力をそのまま確定した読みも学習に入り、次からは左文脈によらずその表層が先頭に出る (T227)。fcitx5 はまだモデルを読まない (T225)。Windows IME (`jamo-ime`) は Session を使っておらず、モデルを使わない。語をつないだ結果が出力と合わないとき (1200 問中 1 問) は全体が 1 文節になる

### 変換モデルまわりのコメントを文の途中で折らない ✓ (2027-01-01)
- やったこと: `jamo-core/src/neural/` と `storage.rs`、`bindict/mod.rs` の変換モデルに関わるコメント、`Cargo.toml` の `neon` feature の説明で、日本語の文の途中にあった改行を無くし、1 文を 1 行にした。動作は変わらない
- 変更したファイル: jamo-core/src/neural/ (mod.rs, format.rs, build.rs, kernel.rs, kernel_arm.rs), jamo-core/src/storage.rs, jamo-core/src/bindict/mod.rs, jamo-core/Cargo.toml, doc/done.md
- よかったこと: 差分の全ての行がコメント行であることと、doc コメントから作る C API のヘッダが変わらないことで、コメントだけを変えたと確かめられた
- 判断: 1 行の長さはそろえない。文の途中で折ると、文を直したときに差分が前後の行へ広がり、検索でも文がつながらない
- 残課題: 変換モデルより前からあるファイルのコメントには、文の途中で折れているものが残っている

### 学習は、変換が出した第 1 候補をそのまま確定したときは記録しない (T227) ✓ (2027-01-01)
- やったこと:
    - `Session::commit` と `commit_prefix` が学習に記録する文節を絞った。記録するのは、利用者が候補を選び直した文節、学習済みの表層が先頭に出ていてそのまま確定した文節 (その学習を新しくする)、文字種の変換 (カタカナなど) を確定した文節。変換やモデルが出した先頭の候補をそのまま確定した文節は記録しない
    - `SessionClause` に `suggested` (先頭の候補が、変換が自分で出したものか) を足した
- 変更したファイル: jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/learning.rs, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 「選び直していない文節は記録しない」をテストにすると、部分確定の文脈の記録 (前の文節の表層を文脈に持つ) が、前の文節そのものの記録に頼っていないことも確かめられた
- 判断:
    - 全ての確定を記録するのをやめた。そのまま確定した候補は利用者が何も教えていないのに、記録すると、次からは文脈が違っても同じ表層が先頭に出る。変換モデルは左文脈を見て同音語を選ぶので、いちど確定した読みでその選択が効かなくなっていた
    - 学習の容量 (1024 件) は、選び直した結果だけで埋まるようになる。全ての確定を記録していたときは、選び直した結果も 1024 文節ぶんの確定で消えていた
    - 学習済みの表層がモデルの出力より前に出る順序は変えなかった。選び直した結果は、文脈が違う所でもモデルより優先する。「文脈が同じ学習だけをモデルより前に置く」形は、名前や好みの表記を文脈ごとに教え直すことになるので採らなかった
    - 既にある学習データ (全ての確定を記録したもの) は読み替えない。古い記録は、容量を超えたぶんから消える
- 残課題: 選び直した同音語 (あめを → 飴を) は、別の文脈でもモデルより前に出る。文脈で使い分けるには、その文脈でもう一度選び直す

### fcitx5 から変換モデルを使う (T225) ✓ (2027-01-01)
- やったこと:
    - fcitx5 のアドオンが、辞書と同じ場所にある同じ名前の `.model` (`mozc.dict` なら `mozc.model`) を読む。無ければ今までどおり。あるのに読めないときは、Jamo に切り替えたときに補助テキストで知らせ、モデルなしで変換する
    - 変換の前に、アプリが教える周辺テキストのカーソルの前 (選択範囲があればその前) を左文脈として渡す
    - 周辺テキストを教えないアプリでは、Session が覚えている確定してきた文字列が左文脈になる。キーをアプリへ渡したとき (修飾キーだけの押下は除く)、アプリが入力のやり直しを求めたとき (`reset`)、入力メソッドを切り替えたとき、フォーカスが移ったときに捨てる
    - `Session::reset` (C API の `jamo_session_reset`) が左文脈を残すようにした。左文脈を空にするのは `set_left_context("")`
    - E2E テストに、読めないモデルの通知 (`testjamo-badmodel`) と、左文脈がモデルに渡ることの確認 (`testjamo-model`。`data/mozc.model` があるときだけ) を足した
- 変更したファイル: jamo-fcitx5/src/engine.cpp, jamo-fcitx5/test/testjamo.cpp, jamo-fcitx5/test/CMakeLists.txt, jamo-fcitx5/test/testdir.h.in, jamo-core/src/session.rs, jamo-core/src/session/tests.rs, jamo-core/src/capi.rs, jamo-core/include/jamo.h, README.md, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - モデルつきの E2E は、期待する変換結果をテストの中で C API から直接求める (左文脈あり / なしで結果が変わる読みを 3 組から探す)。重みごとの変換結果をテストに書かずに済み、左文脈で結果が変わらないモデルでは skip になる
    - アドオンをわざと壊して E2E を走らせると、確認になっていない行が 2 つ見つかった。左 Shift は fcitx5 が入力メソッドの切り替え用に取り、アドオンまで来ない (右 Shift で確かめる)。選択範囲の確認は、選択した文字が左文脈に混ざっても結果が変わらなかった (全体を選択して「左文脈なし」になることを確かめる)
- 判断:
    - `Session::reset` が左文脈を捨てるのをやめた。入力を捨てる (Escape) のと、カーソルの前が変わるのは別のことで、前者で左文脈が消えると、打ち直した同じ読みの変換結果が変わる。カーソルの前が変わったことはホストしか知らないので、ホストが `set_left_context` で伝える。`commit` が左文脈を退避して戻す処理も要らなくなった
    - モデルのファイル名は辞書に揃えた。モデルの入力には辞書の候補が入るので、学習のときと違う辞書とは組にしない。別の場所を指す環境変数は足していない (`$JAMO_DICT` で辞書を指せば、その隣を見る)
    - アプリへ渡したキーでは左文脈を捨てる。括弧のように文字が入るだけのキーなら左文脈に足せるが、アプリがそのキーで何をするかは分からない (端末やエディタではコマンドになる)。違う左文脈より、左文脈なしを選んだ
    - モデルつきの E2E は CI では skip になる (重みを配っていない)。CI が確かめるのは、モデル無しで変わらないことと、読めないモデルの通知
- 残課題: 実際のアプリでの確認はしていない (周辺テキストを教えるアプリが、確定の直後に古い文字列を返さないか、など)。合成を始めない文字 (丸括弧など) を打った直後は、周辺テキストを教えないアプリで左文脈が空になる

### 数文節ずつ変換する打ち方で 2 つのベンチマークを解く (T228) ✓ (2027-01-01)
- やったこと:
    - `scripts/neural/bench_chunked.py` を足した。読みを n 文節ごとに切り、順に `jamo candidates` で変換する。左文脈は、問題の左文脈に、それまでの変換の第 1 候補をつないだもの
    - n = 1、2、3 と全部を、モデルあり (n-gram 表ありのモデル) とモデルなしで測り、doc/neural.md に表を足した
- 変更したファイル: scripts/neural/bench_chunked.py, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: n を全部にすると `bench_session.py` の結果 (135 / 796) とモデルなしの結果 (101 / 670) をそのまま再現するので、スクリプトの確認になった
- 判断:
    - 測った理由。ベンチマークは文をまるごと変換するが、IME では数文節ずつ変換することが多い。CLI で短い読みを試すと、文脈に合わない出力 (「子供と遊ぶ」のあとの「こうえん」が 公演) があり、短く切るとモデルなしより悪くなるのではないかと疑った。測ると、どの切り方でもモデルありが上だった
    - 切る位置は、モデルを使った全体の変換の文節の切れ目にした。正解の文を読みに位置合わせして切る方が人の切り方に近いが、CLI に位置合わせの入口が無い。モデルなしの測定も同じ位置で切るので、2 つの比較にはなる
    - 前の変換の間違いは直さずに進む。直す人を真似るには、正解を文節ごとに切る必要がある
- 残課題: 人が実際に打ったときの当たり方は、これでは分からない

### 32 bit ARM の残りの f32 の計算を手で書く (T226) ✓ (2027-01-02)
- やったこと:
    - `kernel_arm.rs` に、行列の積 (`mul_packed`: 4 行の組、位置、32 列の 3 重のループと、内積のあとの倍率と bias)、8 bit への丸め (`quantize`)、正規化の掛け算と足し算 (`normalize`)、GELU (`gelu`)、最大値の位置 (`argmax`) を足した
    - どの CPU でも動く実装を `kernel_plain.rs` に分けた。`kernel.rs` には、どちらからも使う計算 (丸めの 1 要素、exp、GELU の表、正規化の平均と分散) が残る
    - 層の出力への足し込みは `add_scaled` (重み 1) を使う
    - Cortex-A7 向けビルドを `qemu-arm` で動かして数えた命令は、1200 問の 1 変換の平均で 73.8M → 51.8M (`infer_neon.c` は 53.2M)。1 問ずつ別のプロセスで `jamo candidates --model` に通すと 90.2M → 68.4M
- 変更したファイル: jamo-core/src/neural/kernel.rs, jamo-core/src/neural/kernel_arm.rs, jamo-core/src/neural/kernel_plain.rs, jamo-core/src/neural/mod.rs, jamo-core/src/neural/tests.rs, .github/workflows/ci.yml, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - テストは、関数ごとに式をそのまま書いた値と 1 ビットも違わないことを確かめる形にした。同じテストが NEON のビルドでも、NEON の無いビルドでも通るので、2 つの実装が同じ結果になることの確認になる
    - 命令列を 18 通りに 1 か所ずつ壊して、どれもテストが落ちることを確かめた。行列の積では、位置が 1 つのときと複数のとき、4 行の組が 1 つのときと複数のとき、bias のあるときと無いときを別に試す必要があった
    - 命令数は QEMU のプラグインで関数ごと、命令の並びごとに数えた。内積のループの外 (4 行ごとの段取り) が 1 割を占めていると分かったのは、この数え方のおかげ
- 判断:
    - 出力は変えない。NEON の命令列は、`kernel_plain.rs` の式と同じ順序で計算する。1200 問の出力は x86-64 のビルドと全て一致する
    - 行列の積は、4 行の組のループまで命令列に入れた。内積だけを命令列にすると、生成のとき (位置が 1 つ) に 4 行ごとの段取り (スライスの切り出し、倍率と bias の読み出し) が内積の 4 割ほどの命令になる
    - 正規化の平均と分散の和は、そのままにした。先頭から順に足すと決めてあり、4 つ並べて足すと全ての CPU で出力が変わる。命令数では全体の 2% ほど
    - 最大値の比較と GELU の下限は、`vmax` を使わず、比較の結果で選ぶ命令にした。`vmax` は NaN を残すので、`kernel_plain.rs` の「大きいときだけ入れ替える」と結果が変わる
    - 8 bit への丸めでは、-127 を下限にする命令を置かない。絶対値が 127 を僅かに超える値しか入らず、NaN は NEON の演算で正の NaN になるので、-128 にはならない
    - `unsafe` は `kernel_arm.rs` の中だけ
- 残課題:
    - 実機 (DM250) での時間は測り直していない
    - 注意の内積と重みつきの和は、位置ごとに命令列を呼ぶ。位置のループまで命令列に入れる余地がある

### 最後の層で、出力を使わない位置の計算を省く (T229) ✓ (2027-01-02)
- やったこと:
    - `Model::forward` は、最後の層ではプロンプトの最後以外の位置を key と value だけ計算する。query、注意、その後の 3 つの行列の積は、最後の位置だけ通す
    - `Mat::rows` を足した。行列の一部の行 (query だけ、key と value だけ) を 1 つの行列として扱う
    - 積和は 1 変換の平均で 142.5M → 130.1M 回。Cortex-A7 向けビルドの命令数は 1 変換の平均で 51.8M → 47.5M、x86-64 は 1200 問で 195.1G → 177.8G
- 変更したファイル: jamo-core/src/neural/mod.rs, jamo-core/src/neural/format.rs, jamo-core/src/neural/tests.rs, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: まとめて通した結果と 1 位置ずつ通した結果を比べるテストが、全ての位置の key と value を全ての層で比べていたので、省いてよいものだけを省いたことの確認にそのまま使えた
- 判断:
    - 出力は変わらない。最後の層の出力を読むのは次のトークンを選ぶ計算だけで、それはプロンプトの最後の位置と生成する位置でしか行わない。ほかの位置の最後の層の出力は、どこからも読まれない
    - key と value は全ての位置で計算する。後の位置の注意が読む
    - `forward` の約束を「最後の位置にだけ最後の層の出力を残す」に変えた。呼ぶ側はどちらも最後の位置しか読まない。テストは最後の位置の出力と、全ての位置の key と value を比べる
    - C ランナーには入れていない。積和の数と命令数の比較は、同じ計算をしていない前提で読む (doc/neural.md に書いた)
- 残課題: 左文脈の部分の計算は、読みを打つ前に済ませられる。左文脈の位置の key と value は、最後の 1 文字を除いて後ろの読みに依らない (注意は前の位置しか見ず、n-gram 表は 2 文字先までしか見ない)。変換キーを押す前の計算を変換の時間に数えるかどうかを決めてから

### 注意の計算を 32 bit ARM の命令列で書く (T230) ✓ (2027-01-02)
- やったこと:
    - `kernel_arm.rs` に、1 つの query と全ての位置の key の内積 (`dots`)、全ての位置の value の重みつきの和 (`mix`)、重みの exp (`exp_sub`) を手で書いた。`Model::forward` は head ごとにこの 3 つを 1 回ずつ呼ぶ。位置ごとに内積と足し込みを呼ぶ形をやめた
    - `kernel_plain.rs` に同じ名前の関数を足した。計算は 1 位置ずつの関数を順に呼ぶのと同じ
    - exp の定数 (入力の下限、2 つに分けた ln 2、多項式の係数) に名前を付けた。`exp_neg` と命令列が同じ値を読む
    - `dot_f` を名前で呼ぶのはテストだけになったので、`kernel.rs` からの公開をテストのときだけにした
    - Cortex-A7 向けビルドの命令数は 1 変換の平均で 47.5M → 43.8M。1 問ずつ別のプロセスで通すと 64.0M → 60.4M。x86-64 は 1200 問で 177.8G → 176.5G
- 変更したファイル: jamo-core/src/neural/kernel_arm.rs, jamo-core/src/neural/kernel_plain.rs, jamo-core/src/neural/kernel.rs, jamo-core/src/neural/mod.rs, jamo-core/src/neural/tests.rs, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと: 命令列を 1 か所ずつ壊してテストが落ちるかを見ると、内積の足す順を入れ替えた版を見逃した。テストの入力が 1/128 刻みの値で、積も和も丸めが起きず、足す順を変えても同じ結果になっていた。丸めが起きる値に変えると検出した
- 判断:
    - 出力は変わらない。内積は 4 つの和に 4 要素ずつ順に足し (`dot_f` と同じ足し方)、重みつきの和は位置の小さい順に足す。exp は `exp_neg` と同じ式を 4 つずつ計算する。x86-64 と Cortex-A7 向けのビルドで、1200 問の出力が変更の前と一致した
    - 内積と重みつきの和の命令列は、head の次元が 8 の倍数のときに使う。そうでなければ 1 位置ずつの関数を呼ぶ (結果は同じ)
    - exp の指数の下限 (-126) は、命令列では比べない。入力を -87 以上にしてあるので、丸めた指数は -126 より小さくならない
    - 重みの和は 1 要素ずつのまま。先頭から順に足すと決めてあり、並べて足すと結果が変わる
- 残課題: 注意の重みの倍率、最大値探し、割り算は 1 要素ずつのまま

### 行列の積で、先の重みを先読みする (T231) ✓ (2027-01-02)
- やったこと:
    - `kernel_arm.rs` の行列の積の内側のループに、3 かたまり (384 バイト) 先の重みの先読み (`pld` 2 つ) を入れた
    - DM250 (Cortex-A7、408 MHz、1 スレッド) で `jamo model run` の同じ 200 問を測ると、生成は 1 トークンあたり 10.19 ms → 8.69 ms、プロンプトは 1 トークンあたり 4.59 ms → 4.56 ms、1 変換の平均は 231 ms → 212 ms
    - Cortex-A7 向けビルドの命令数は、先読みの命令のぶん増える。1 変換の平均で 43.8M → 45.8M
- 変更したファイル: jamo-core/src/neural/kernel_arm.rs, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 実機で、同じ命令を 8 個並べたループの時間から命令ごとのサイクル数を測った。整数の命令は 1、NEON の 128 bit の演算は 2、`vpadal` と f32 の演算は 4、32 バイトの読み込みは 4。内側のループ (128 積和、29 命令) は、重みがキャッシュにあるとき 85 サイクルで、命令ごとの値の和と合う
    - 命令数は時間の目安にならなかった。命令の種類で 1 命令のサイクル数が 4 倍違い、`qemu-arm` で数えた命令数が 29% 減る 2 つの変更 (T226、T229) で、実機の時間は 17% しか減らなかった
- 判断:
    - 出力は変わらない。`pld` は読むだけの合図で、計算には関わらない
    - 先読みの距離は 384 バイトにした。1024 バイトと比べて差がなかった (同じ 200 問を 1 問 1 プロセスで測った平均が 0.393 秒と 0.395 秒。先読みなしは 0.420 秒)
    - 内側のループの並べ替えは入れていない。2 行ぶんを交互に並べて、結果を待つ命令の間を空ける形は実機で 3% 遅く、積和の命令 (`vmlal`) を使わずに掛け算と足し込みを分ける形は 27% 遅かった
    - 16 bit のレーンに 4 つの積を足してから 32 bit に広げる形 (`vpadal` が半分になる) は入れていない。あふれない保証には、同じレーンに入る 4 つの重みの絶対値の和が 258 以下であることが要る。実際のモデルでは 2.7% のレーンがこれを超え、4 行 × 32 列のかたまりの 56% が 1 つ以上含む
- 残課題: 実機では、積和 1 回あたり約 1 サイクルかかる。うち行列の積の内側のループが約 0.66 サイクルで、読み込み、掛け算、32 bit への足し込みがほぼ同じ重さ

### 実機 (DM250) で変換の時間を測る (T232) ✓ (2027-01-02)
- やったこと:
    - DM250 (Cortex-A7、408 MHz、1 スレッド) の実機で、2 つのベンチマーク 1200 問の変換の時間を測り、doc/neural.md の「実機での時間」に書いた。1 問 1 プロセスの `jamo candidates --model` と、プロセスの中の推論だけを測る `jamo model run` の 2 通り
    - 同じ実機で、命令ごとのサイクル数と、同時に走らせたときの時間も測って書いた
    - 同じ実機の IME の中でも 4 回変換して、キーを押してから候補が出るまでの時間を書いた (読み 8 文字で 0.16 秒、41 文字で 0.64 秒)
    - 数文節ずつ変換する打ち方の 1 回の変換の時間も測った。2 文節ずつで左文脈が 40 文字のとき、平均 0.32 秒で、605 回のうち 604 回が 0.5 秒に収まる
    - `jamo model run` の JSON の時間 (`prompt_ms`、`generation_ms`、`total_ms`) に合計 `sum` を足した。プロンプトと生成の 1 トークンあたりの時間を出すのに使う
    - 「確かめていないこと」から実機での速さを外し、実機の IME の中での時間を足した
- 変更したファイル: jamo-cli/src/model.rs, jamo-cli/tests/cli_test.rs, doc/neural.md, doc/tasks.md, doc/current.md, doc/done.md
- よかったこと:
    - 出力は実機でも x86-64 と 1200 問すべて一致した。浮動小数の演算の順序をコードで決めてあるので、速さだけを比べられた
    - 実機の時間を、プロンプトのトークン数と生成のトークン数に分けて見ると、どちらが重いかが分かった。生成は積和の回数の割に遅く、重みの先読みで縮んだ (T231)。プロンプトは積和の回数どおりだった
- 判断:
    - 1 問 1 プロセスの時間からは、辞書とモデルを開いて 1 文字を変換するだけの実行の時間を引いた。IME はプロセスが動き続けるので、開く時間は変換ごとにはかからない
    - 時間は `/proc/uptime` の差で測った。10 ms 刻みで、1 問ごとの値は粗いが、長さごとの平均には足りる
    - 実機には計測用の `jamo-cli`、辞書、モデルだけを置き、プロンプトのファイルは標準入力で渡した
- 残課題:
    - 左文脈は変換のたびに計算し直していて、40 文字で 0.19 秒かかる。前の変換で計算した結果を使い回す仕組みは無い
    - 読みが 30〜39 文字の 3 分の 2 と、40 文字以上の全てが 0.5 秒に収まらない。1 スレッドのまま出力を変えずに縮める余地は、行列の積の内側のループ (1 回の積和に約 0.66 サイクル) の外にしか残っていない
    - 4 コアを使うと、コアごとの計算は互いをほとんど邪魔しない (4 つ同時で 1 つあたり 10% 増)。推論を複数スレッドにするかは決めていない
    - 実機の IME の中での時間は測っていない
