use std::process::Command;

fn jamo_convert(input: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(["convert", "--dict", "data/ipadic", input])
        .output()
        .expect("failed to execute jamo-cli");

    assert!(output.status.success(), "jamo-cli failed: {:?}", output);
    String::from_utf8(output.stdout)
        .expect("invalid utf8")
        .trim()
        .to_string()
}

fn ipadic_available() -> bool {
    std::path::Path::new("data/ipadic").exists()
}

#[test]
fn test_cli_convert_watashi() {
    if !ipadic_available() {
        return;
    }
    assert_eq!(jamo_convert("わたしはがくせいです"), "私は学生です");
}

#[test]
fn test_cli_convert_tokyo() {
    if !ipadic_available() {
        return;
    }
    assert_eq!(jamo_convert("とうきょうにいきたい"), "東京に行きたい");
}

#[test]
fn test_cli_convert_nihongo() {
    if !ipadic_available() {
        return;
    }
    assert_eq!(jamo_convert("にほんごをべんきょうする"), "日本語を勉強する");
}

#[test]
fn test_cli_dict_build_and_info() {
    let tmp_dir = std::env::temp_dir().join("jamo_cli_dict_info_test");
    let _ = std::fs::create_dir_all(&tmp_dir);
    std::fs::write(
        tmp_dir.join("mini.csv"),
        "今日,0,0,3000,名詞,一般,*,*,*,*,今日,キョウ,キョウ\n",
    )
    .unwrap();
    std::fs::write(tmp_dir.join("matrix.def"), "1 1\n0 0 0\n").unwrap();
    let dict_bin = tmp_dir.join("mini.dict");

    let build = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(["dict", "build", "--dict"])
        .arg(&tmp_dir)
        .arg("-o")
        .arg(&dict_bin)
        .output()
        .expect("failed to run dict build");
    assert!(build.status.success(), "dict build failed: {build:?}");

    let info = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(["dict", "info"])
        .arg(&dict_bin)
        .output()
        .expect("failed to run dict info");
    assert!(info.status.success(), "dict info failed: {info:?}");
    let stdout = String::from_utf8(info.stdout).expect("invalid utf8");
    assert!(stdout.contains("total"), "should print total: {stdout}");
    assert!(stdout.contains("tokens 1"), "should count tokens: {stdout}");
    assert!(
        stdout.contains("matrix 1x1"),
        "should show matrix size: {stdout}"
    );
    assert!(stdout.contains("vocab 1"), "should show vocab: {stdout}");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_cli_convert_covers_full_input() {
    if !ipadic_available() {
        return;
    }
    let result = jamo_convert("きょうはいいてんきですね");
    assert!(!result.is_empty());
    // 接続コスト付きで天気が出る
    assert!(result.contains("天気"), "天気が含まれるはず: {result}");
}

/// IPAdic の辞書 (テストの作業 dir は crate の dir なので、workspace の data/ も見る)
fn ipadic_dir() -> Option<&'static str> {
    ["data/ipadic", "../data/ipadic"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
}

fn jamo(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(args)
        .output()
        .expect("failed to execute jamo-cli");
    assert!(output.status.success(), "jamo-cli failed: {output:?}");
    String::from_utf8(output.stdout).expect("invalid utf8")
}

#[test]
fn test_cli_reading() {
    let Some(dict) = ipadic_dir() else {
        return;
    };
    let out = jamo(&["reading", "--dict", dict, "東京に行きたい", "私は学生です"]);
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        vec!["とうきょうにいきたい", "わたしはがくせいです"]
    );

    let out = jamo(&["reading", "--dict", dict, "--json", "東京に行きたい"]);
    let v: serde_json::Value = serde_json::from_str(out.trim()).expect("json");
    assert_eq!(v["text"], "東京に行きたい");
    assert_eq!(v["reading"], "とうきょうにいきたい");
    let words = v["words"].as_array().expect("words");
    let surface: String = words
        .iter()
        .map(|w| w["surface"].as_str().unwrap())
        .collect();
    let reading: String = words
        .iter()
        .map(|w| w["reading"].as_str().unwrap())
        .collect();
    assert_eq!(surface, "東京に行きたい");
    assert_eq!(reading, "とうきょうにいきたい");
}

#[test]
fn test_cli_candidates() {
    let Some(dict) = ipadic_dir() else {
        return;
    };
    // ローマ字はキーを打ったときと同じくかなになる。かなで渡しても同じ結果
    let out = jamo(&[
        "candidates",
        "--dict",
        dict,
        "-n",
        "5",
        "toukyouniikitai",
        "とうきょうにいきたい",
    ]);
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["input"], "toukyouniikitai");
    assert_eq!(lines[0]["clauses"], lines[1]["clauses"]);

    let clauses = lines[0]["clauses"].as_array().expect("clauses");
    let yomi: String = clauses
        .iter()
        .map(|c| c["yomi"].as_str().unwrap())
        .collect();
    assert_eq!(yomi, "とうきょうにいきたい");
    let first: String = clauses
        .iter()
        .map(|c| c["candidates"][0].as_str().unwrap())
        .collect();
    let converted = jamo(&["convert", "--dict", dict, "とうきょうにいきたい"]);
    assert_eq!(first, converted.trim(), "先頭の候補は convert と同じ");
    for c in clauses {
        let candidates = c["candidates"].as_array().unwrap();
        assert!(
            candidates.iter().any(|x| x == &c["yomi"]),
            "文節の候補にかながある: {c}"
        );
    }
}

/// 引数で jamo-cli を実行した (終了コード, 標準出力, 標準エラー)
fn run_jamo(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(args)
        .output()
        .expect("failed to execute jamo-cli");
    (
        output.status.code(),
        String::from_utf8(output.stdout).expect("invalid utf8"),
        String::from_utf8(output.stderr).expect("invalid utf8"),
    )
}

#[test]
fn test_cli_help() {
    for flag in ["--help", "-h"] {
        let (code, stdout, _) = run_jamo(&[flag]);
        assert_eq!(code, Some(0));
        assert!(
            stdout.starts_with("Usage: jamo <command> [args]"),
            "{stdout}"
        );
        for command in [
            "convert",
            "candidates",
            "reading",
            "serve",
            "dict",
            "model",
            "bench",
        ] {
            assert!(
                stdout.contains(&format!("\n  {command} ")),
                "{command}: {stdout}"
            );
        }
    }
    // 引数なしは使い方を標準エラーに出して失敗する
    let (code, stdout, stderr) = run_jamo(&[]);
    assert_eq!(code, Some(1));
    assert!(stdout.is_empty());
    assert!(
        stderr.starts_with("Usage: jamo <command> [args]"),
        "{stderr}"
    );
}

#[test]
fn test_cli_version() {
    for flag in ["--version", "-V"] {
        let (code, stdout, _) = run_jamo(&[flag]);
        assert_eq!(code, Some(0));
        assert_eq!(stdout, format!("jamo {}\n", env!("CARGO_PKG_VERSION")));
    }
}

#[test]
fn test_cli_subcommand_help() {
    // --help を変換する文字列や辞書の引数として扱わない (辞書も読まない)
    for command in [
        "convert",
        "candidates",
        "reading",
        "serve",
        "dict",
        "model",
        "bench",
    ] {
        for flag in ["--help", "-h"] {
            let (code, stdout, stderr) = run_jamo(&[command, flag]);
            assert_eq!(code, Some(0), "{command} {flag}: {stderr}");
            assert!(
                stdout.starts_with(&format!("Usage: jamo {command} ")),
                "{command} {flag}: {stdout}"
            );
            assert!(!stderr.contains("Loading"), "{command} {flag}: {stderr}");
        }
    }
    let (code, stdout, _) = run_jamo(&["dict", "build", "--help"]);
    assert_eq!(code, Some(0));
    assert!(stdout.contains("jamo dict build"), "{stdout}");
    let (code, stdout, _) = run_jamo(&["convert", "--dict", "nowhere", "--help"]);
    assert_eq!(code, Some(0));
    assert!(stdout.starts_with("Usage: jamo convert "), "{stdout}");
}

#[test]
fn test_cli_unknown_command_fails() {
    let (code, _, stderr) = run_jamo(&["nosuch"]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("Unknown command: nosuch"), "{stderr}");
}

/// 空の作業 dir を作り、今日 だけの辞書バイナリを `dict` (作業 dir からの相対パス) に置く
fn work_dir_with_mini_dict(name: &str, dict: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("jamo_cli_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("mini.csv"),
        "今日,0,0,3000,名詞,一般,*,*,*,*,今日,キョウ,キョウ\n",
    )
    .unwrap();
    std::fs::write(src.join("matrix.def"), "1 1\n0 0 0\n").unwrap();
    let out = dir.join(dict);
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
        .args(["dict", "build", "--dict"])
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("failed to run dict build");
    assert!(build.status.success(), "dict build failed: {build:?}");
    dir
}

/// リポジトリの外 (辞書の無い作業 dir) で、辞書に関わる環境変数を消して実行するコマンド
fn jamo_outside_repo(dir: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jamo-cli"));
    command
        .current_dir(dir.join("src"))
        .env_remove("JAMO_DICT")
        .env_remove("XDG_DATA_HOME")
        .env("HOME", dir.join("no-home"));
    command
}

fn stdout_of(command: &mut Command) -> String {
    let output = command.output().expect("failed to execute jamo-cli");
    assert!(output.status.success(), "jamo-cli failed: {output:?}");
    String::from_utf8(output.stdout).expect("invalid utf8")
}

#[test]
fn test_cli_dict_from_jamo_dict_env() {
    let dir = work_dir_with_mini_dict("env", "elsewhere/mini.dict");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("JAMO_DICT", dir.join("elsewhere/mini.dict"))
            .args(["convert", "きょう"]),
    );
    assert_eq!(out, "今日\n");

    // 無い辞書を指していたら、ほかを探さずに失敗する
    let output = jamo_outside_repo(&dir)
        .env("JAMO_DICT", dir.join("elsewhere/none.dict"))
        .env("XDG_DATA_HOME", dir.join("elsewhere"))
        .args(["convert", "きょう"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("none.dict"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_named_dict_file_is_opened_as_is() {
    // 拡張子が .dict でない辞書バイナリも、指したファイルをそのまま開く (fcitx5 アドオンと同じ)
    let dir = work_dir_with_mini_dict("asis", "elsewhere/mini.bin");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("JAMO_DICT", dir.join("elsewhere/mini.bin"))
            .args(["convert", "きょう"]),
    );
    assert_eq!(out, "今日\n");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .args(["convert", "--dict"])
            .arg(dir.join("elsewhere/mini.bin"))
            .arg("きょう"),
    );
    assert_eq!(out, "今日\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_dict_from_xdg_data_home() {
    let dir = work_dir_with_mini_dict("xdg", "xdg/jamo/mozc.dict");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("XDG_DATA_HOME", dir.join("xdg"))
            .args(["convert", "きょう"]),
    );
    assert_eq!(out, "今日\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_dict_from_home_local_share() {
    let dir = work_dir_with_mini_dict("home", "home/.local/share/jamo/ipadic.dict");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("HOME", dir.join("home"))
            .args(["convert", "きょう"]),
    );
    assert_eq!(out, "今日\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_dict_flag_wins_over_env() {
    let dir = work_dir_with_mini_dict("flag", "elsewhere/mini.dict");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("JAMO_DICT", dir.join("elsewhere/none.dict"))
            .args(["convert", "--dict"])
            .arg(dir.join("elsewhere/mini.dict"))
            .arg("きょう"),
    );
    assert_eq!(out, "今日\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_no_dict_hints_where_to_put_it() {
    let dir = work_dir_with_mini_dict("none", "unused/mini.dict");
    let output = jamo_outside_repo(&dir)
        .current_dir(dir.join("unused"))
        .args(["convert", "きょう"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("no dictionary available"), "{stderr}");
    for hint in ["--dict", "JAMO_DICT", "jamo/mozc.dict", "fetch-mozc.sh"] {
        assert!(stderr.contains(hint), "{hint}: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// boundary.def の無い mozc 形式の辞書ソースからは辞書を作らず、取り直し方を伝える
#[test]
fn test_cli_dict_build_fails_without_boundary_def() {
    let dir = std::env::temp_dir().join(format!("jamo_cli_no_boundary_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("id.def"),
        "0 BOS/EOS,*,*,*,*,*,*\n1 名詞,一般,*,*,*,*,*\n",
    )
    .unwrap();
    std::fs::write(dir.join("connection_single_column.txt"), "2\n0\n0\n0\n0\n").unwrap();
    std::fs::write(dir.join("dictionary00.txt"), "きょう\t1\t1\t3000\t今日\n").unwrap();
    let out = dir.join("out.dict");

    let build = |dir: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_jamo-cli"))
            .args(["dict", "build", "--dict"])
            .arg(dir)
            .arg("-o")
            .arg(&out)
            .output()
            .expect("failed to run dict build")
    };
    let failed = build(&dir);
    let stderr = String::from_utf8_lossy(&failed.stderr).to_string();
    assert_eq!(failed.status.code(), Some(1), "{stderr}");
    assert!(!out.exists(), "辞書を作ってはいけない");
    assert!(stderr.contains("boundary.def"), "{stderr}");
    assert!(stderr.contains("fetch-mozc.sh"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");

    std::fs::write(dir.join("boundary.def"), "PREFIX 名詞,一般 100\n").unwrap();
    let built = build(&dir);
    assert!(built.status.success(), "{built:?}");
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_convert_multiple_texts() {
    let dir = work_dir_with_mini_dict("multi", "mini.dict");
    let out = stdout_of(
        jamo_outside_repo(&dir)
            .env("JAMO_DICT", dir.join("mini.dict"))
            .args(["convert", "きょう", "きょうきょう"]),
    );
    assert_eq!(out, "今日\n今日今日\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_convert_reads_lines_from_piped_stdin() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = work_dir_with_mini_dict("stdin", "mini.dict");
    let mut child = jamo_outside_repo(&dir)
        .env("JAMO_DICT", dir.join("mini.dict"))
        .arg("convert")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to execute jamo-cli");
    // 空行は空行のまま返し、行の数を保つ。最後の行に改行が無くても変換する
    child
        .stdin
        .take()
        .unwrap()
        .write_all("きょう\n\nきょうきょう\r\nきょう".as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "jamo-cli failed: {output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "今日\n\n今日今日\n今日\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 学習スクリプトが書く形の小さな重みファイル、文字表、プロンプト 2 つを作業 dir に置く。
/// 文字表は特殊トークン 6 つと あ から 34 字、d は 32、位置は 128
fn work_dir_with_tiny_weights(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("jamo_cli_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("vocab")).unwrap();
    let (vocab, d, layers, heads, ratio, max_len, ranks) =
        (40usize, 32usize, 1usize, 4, 2usize, 128usize, 4usize);
    let floats = vocab * d
        + max_len * d
        + ranks * d * d
        + 3 * d
        + layers * (5 * d + ratio * d + 4 * d * d + 2 * ratio * d * d)
        + 2 * d;
    let mut weights = Vec::new();
    for v in [
        0x4B4B_4333,
        vocab,
        d,
        layers,
        heads,
        ratio,
        max_len,
        ranks,
        0,
        0,
    ] {
        weights.extend_from_slice(&(v as u32).to_le_bytes());
    }
    let mut seed = 1u32;
    for _ in 0..floats {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        weights.extend_from_slice(&((seed >> 8) as f32 / 16_777_216.0 - 0.5).to_le_bytes());
    }
    std::fs::write(dir.join("weights.bin"), weights).unwrap();
    let mut chars: Vec<String> = ["<pad>", "<eos>", "<ctx>", "<in>", "<out>", "<unk>"]
        .map(String::from)
        .to_vec();
    chars.extend(
        (0..vocab as u32 - 6).map(|i| char::from_u32('あ' as u32 + i).unwrap().to_string()),
    );
    std::fs::write(
        dir.join("vocab/vocab.json"),
        serde_json::to_string(&chars).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("vocab/meta.json"),
        r#"{"ctx_chars": 40, "examples": 1}"#,
    )
    .unwrap();

    // プロンプトファイル: 問題数、候補の順位数、問題ごとに (長さ、トークン、候補、文節の印、手本の長さ、手本)
    let u16s = |v: &[u16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let mut bench = Vec::new();
    bench.extend_from_slice(&2u32.to_le_bytes());
    bench.extend_from_slice(&(ranks as u32).to_le_bytes());
    for ids in [vec![2u16, 3, 10, 11, 4], vec![2, 20, 3, 12, 13, 14, 4]] {
        let reading = |t: usize| ids[t] > 5 && ids[..t].contains(&3);
        bench.extend_from_slice(&(ids.len() as u32).to_le_bytes());
        bench.extend(u16s(&ids));
        for t in 0..ids.len() {
            bench.extend(u16s(&[
                if reading(t) { 30 } else { 0 },
                0,
                if reading(t) { 31 } else { 0 },
                0,
            ]));
        }
        bench.extend(u16s(
            &(0..ids.len())
                .map(|t| reading(t) as u16)
                .collect::<Vec<_>>(),
        ));
        bench.extend_from_slice(&1u32.to_le_bytes());
        bench.extend(u16s(&[7]));
    }
    std::fs::write(dir.join("bench.bin"), bench).unwrap();
    dir
}

#[test]
fn test_cli_model_build_info_run() {
    let dir = work_dir_with_tiny_weights("model");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (code, _, stderr) = run_jamo(&[
        "model",
        "build",
        &path("weights.bin"),
        &path("vocab"),
        "-o",
        &path("tiny.model"),
    ]);
    assert_eq!(code, Some(0), "{stderr}");

    let (code, stdout, stderr) = run_jamo(&["model", "info", &path("tiny.model")]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("(v1, total"), "{stdout}");
    assert!(
        stdout.contains("vocab 40, d 32, layers 1, heads 4"),
        "{stdout}"
    );
    assert!(stdout.contains("left context 40"), "{stdout}");

    let (code, stdout, stderr) = run_jamo(&[
        "model",
        "run",
        &path("tiny.model"),
        &path("bench.bin"),
        &path("ids.bin"),
    ]);
    assert_eq!(code, Some(0), "{stderr}");
    let stats: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(stats["items"], 2);
    assert_eq!(stats["prompt_tokens"], 12);
    assert!(stats["total_ms"]["median"].is_number(), "{stdout}");
    // 時間の合計は、プロンプトと生成を足すと全体になる (表示は 0.001 ms に丸めてある)
    let sum = |key: &str| stats[key]["sum"].as_f64().unwrap();
    assert!(sum("total_ms") >= stats["total_ms"]["max"].as_f64().unwrap());
    assert!(
        (sum("prompt_ms") + sum("generation_ms") - sum("total_ms")).abs() < 0.01,
        "{stdout}"
    );
    // 出力は 問題数、問題ごとに (長さ、トークン)
    let ids = std::fs::read(dir.join("ids.bin")).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(ids[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(u32_at(0), 2);
    let first = u32_at(4);
    let second = u32_at(8 + 2 * first);
    assert_eq!(ids.len(), 12 + 2 * (first + second));
    assert_eq!(stats["generated_tokens"], first + second);
    assert!(first <= 100 && second <= 100);

    // 問題を 1 つだけ、2 問目から
    let (code, stdout, _) = run_jamo(&[
        "model",
        "run",
        &path("tiny.model"),
        &path("bench.bin"),
        &path("one.bin"),
        "1",
        "1",
    ]);
    assert_eq!(code, Some(0));
    let stats: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (&stats["items"], &stats["prompt_tokens"]),
        (&serde_json::json!(1), &serde_json::json!(7))
    );
    assert_eq!(
        std::fs::read(dir.join("one.bin")).unwrap()[4..],
        ids[8 + 2 * first..]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_model_reports_bad_input() {
    let dir = work_dir_with_tiny_weights("model_bad");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    // 引数が足りなければ使い方
    for args in [
        &["model"][..],
        &["model", "build", "x"],
        &["model", "info"],
        &["model", "run", "x", "y"],
        &["model", "nosuch"],
    ] {
        let (code, _, stderr) = run_jamo(args);
        assert_eq!(code, Some(1), "{args:?}");
        assert!(
            stderr.contains("Usage: jamo model build"),
            "{args:?}: {stderr}"
        );
    }
    // 重みファイルでないもの、文字表の数が合わないもの
    let (code, _, stderr) = run_jamo(&[
        "model",
        "build",
        &path("bench.bin"),
        &path("vocab"),
        "-o",
        &path("x.model"),
    ]);
    assert_eq!(code, Some(1));
    assert!(
        stderr.contains("export.py") && !stderr.contains("panicked"),
        "{stderr}"
    );
    std::fs::write(dir.join("vocab/vocab.json"), r#"["<pad>"]"#).unwrap();
    let (code, _, stderr) = run_jamo(&[
        "model",
        "build",
        &path("weights.bin"),
        &path("vocab"),
        "-o",
        &path("x.model"),
    ]);
    assert_eq!(code, Some(1));
    assert!(
        stderr.contains("vocabulary has 1 entries") && !dir.join("x.model").exists(),
        "{stderr}"
    );
    // モデルでないファイル、途中で切れたプロンプトファイル
    let (code, _, stderr) = run_jamo(&["model", "info", &path("bench.bin")]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("not a jamo model file"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_convert_and_candidates_take_a_model() {
    let Some(dict) = ipadic_dir() else { return };
    let dir = work_dir_with_tiny_weights("use_model");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let model = path("tiny.model");
    let (code, _, stderr) = run_jamo(&[
        "model",
        "build",
        &path("weights.bin"),
        &path("vocab"),
        "-o",
        &model,
    ]);
    assert_eq!(code, Some(0), "{stderr}");

    // 重みは乱数なので出力に意味は無い。モデルを通っても、文節は読み全体を覆う
    let (code, stdout, stderr) = run_jamo(&[
        "candidates",
        "--dict",
        dict,
        "--model",
        &model,
        "--context",
        "あ",
        "kyouhaiitenkidesune",
    ]);
    assert_eq!(code, Some(0), "{stderr}");
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    let yomi: String = v["clauses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["yomi"].as_str().unwrap())
        .collect();
    assert_eq!(yomi, "きょうはいいてんきですね");

    let (code, stdout, stderr) = run_jamo(&[
        "convert",
        "--dict",
        dict,
        "--model",
        &model,
        "きょうはいいてんきですね",
    ]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(!stdout.trim().is_empty());

    // 開けないモデルは、変換せずに理由を出して終わる
    let (code, _, stderr) = run_jamo(&[
        "convert",
        "--dict",
        dict,
        "--model",
        &path("missing.model"),
        "きょうは",
    ]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("missing.model"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
