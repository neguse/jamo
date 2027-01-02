use std::env;
use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use jamo_core::bindict::BinDict;
use jamo_core::ipadic::IpaDict;
use jamo_core::neural::Converter;
use jamo_core::session::Session;

mod bench;
mod ime_server;
mod model;
mod serve;

/// サブコマンドの名前と使い方 (1 行目が Usage: の続き。複数行は形ごとに 1 行)
const COMMANDS: &[(&str, &[&str])] = &[
    (
        "convert",
        &[
            "convert [--dict DIR] [--model FILE [--context TEXT]] [<text>...]  かな漢字変換 (<text> を省くと標準入力を 1 行ずつ)",
        ],
    ),
    (
        "candidates",
        &[
            "candidates [--dict DIR] [--model FILE [--context TEXT]] [-n N] <input>...  変換の文節と候補を JSON で (入力はローマ字かかな)",
        ],
    ),
    (
        "reading",
        &["reading [--dict DIR] [--json] <text>...  逆変換 (漢字かな交じり → 読み)"],
    ),
    (
        "serve",
        &[
            "serve [--dict DIR] [--port N]  HTTPサーバー起動",
            "serve --ime [--dict DIR]       IME IPCサーバー起動",
        ],
    ),
    (
        "dict",
        &[
            "dict build [--dict DIR] -o <output>  辞書バイナリ構築 (DIR に id.def があれば mozc 形式)",
            "dict merge --base <dir> --extra <path>... -o <output>  辞書マージ",
            "dict info <dict>               辞書バイナリのセクション別内訳",
        ],
    ),
    (
        "model",
        &[
            "model build <weights.bin> <vocab dir> -o <output>  変換モデルのファイルを作る (doc/neural.md)",
            "model info <model>             変換モデルの形と大きさ",
            "model run <model> <prompts.bin> <out ids.bin> [max items] [first item]  プロンプトを変換して時間を測る",
        ],
    ),
    (
        "bench",
        &["bench [--dict DIR] [--repeat N] <corpus.tsv>  精度・レイテンシ・メモリ計測"],
    ),
];

fn is_help_flag(arg: &str) -> bool {
    arg == "--help" || arg == "-h"
}

fn main() {
    let args: Vec<String> = env::args().collect();

    let Some(command) = args.get(1) else {
        eprint!("{}", usage());
        std::process::exit(1);
    };
    match command.as_str() {
        "-h" | "--help" => {
            print!("{}", usage());
            return;
        }
        "-V" | "--version" => {
            println!("jamo {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    let rest = &args[2..];
    // サブコマンドの --help は、文字列や辞書として読む前に見る
    if rest.iter().any(|a| is_help_flag(a))
        && let Some(text) = command_usage(command)
    {
        print!("{text}");
        return;
    }

    match command.as_str() {
        "convert" => cmd_convert(rest),
        "candidates" => cmd_candidates(rest),
        "reading" => cmd_reading(rest),
        "serve" => cmd_serve(rest),
        "dict" => cmd_dict(rest),
        "model" => cmd_model(rest),
        "bench" => cmd_bench(rest),
        _ => {
            eprintln!("Unknown command: {command}");
            eprint!("{}", usage());
            std::process::exit(1);
        }
    }
}

/// 全体の使い方
fn usage() -> String {
    let mut text = String::from("Usage: jamo <command> [args]\nCommands:\n");
    for line in COMMANDS.iter().flat_map(|(_, lines)| lines.iter()) {
        text.push_str(&format!("  {line}\n"));
    }
    text.push_str(
        "  -h, --help                     この使い方 (<command> --help でコマンドごと)\n",
    );
    text.push_str("  -V, --version                  バージョン\n");
    text
}

/// サブコマンドの使い方 (知らないコマンドは None)
fn command_usage(command: &str) -> Option<String> {
    let (_, lines) = COMMANDS.iter().find(|(name, _)| *name == command)?;
    let mut text = String::new();
    for (i, line) in lines.iter().enumerate() {
        let head = if i == 0 { "Usage:" } else { "      " };
        text.push_str(&format!("{head} jamo {line}\n"));
    }
    Some(text)
}

/// 引数が足りないとき: サブコマンドの使い方を標準エラーに出して失敗する
fn exit_with_usage(command: &str) -> ! {
    eprint!("{}", command_usage(command).unwrap_or_else(usage));
    std::process::exit(1);
}

/// 引数から --dict DIR を抽出。残りの引数も返す。
fn parse_dict_arg(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut dict_path = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--dict" && i + 1 < args.len() {
            dict_path = Some(args[i + 1].clone());
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    (dict_path, rest)
}

/// 引数から `flag VALUE` を抜き出す。残りの引数も返す
fn take_value(args: Vec<String>, flag: &str) -> (Option<String>, Vec<String>) {
    let mut value = None;
    let mut rest = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == flag {
            match args.next() {
                Some(v) => value = Some(v),
                None => rest.push(arg),
            }
        } else {
            rest.push(arg);
        }
    }
    (value, rest)
}

/// `--model FILE` と `--context TEXT` を抜き出して、変換モデルを開く。
/// 返す値は (モデル、左文脈、残りの引数)
fn parse_model_args(args: Vec<String>) -> (Option<Converter>, String, Vec<String>) {
    let (path, rest) = take_value(args, "--model");
    let (context, rest) = take_value(rest, "--context");
    let converter = path.map(|path| {
        Converter::open(Path::new(&path)).unwrap_or_else(|e| {
            eprintln!("Error: {path}: {e}");
            std::process::exit(1);
        })
    });
    (converter, context.unwrap_or_default(), rest)
}

/// 辞書ソースディレクトリをロードする (id.def があれば mozc、なければ IPAdic CSV)
fn load_source_dir(dir: &Path) -> IpaDict {
    let loaded = if dir.join("id.def").exists() {
        eprintln!("Loading mozc dictionary from {}...", dir.display());
        jamo_core::mozc::load_mozc(dir)
    } else {
        eprintln!("Loading IPAdic from {}...", dir.display());
        IpaDict::load(dir)
    };
    loaded.unwrap_or_else(|e| {
        eprintln!("Error: {}: {e}", dir.display());
        std::process::exit(1);
    })
}

/// ソースディレクトリを読んで辞書バイナリに構築し、変換用辞書として開く
fn build_source_dir(dir: &Path) -> BinDict {
    load_source_dir(dir)
        .into_bindict()
        .expect("failed to build dictionary")
}

fn open_binary(path: &Path) -> BinDict {
    eprintln!("Loading binary dict from {}...", path.display());
    BinDict::open(path).unwrap_or_else(|e| {
        eprintln!("Error: {}: {e}", path.display());
        std::process::exit(1);
    })
}

/// 指定された辞書 (--dict か $JAMO_DICT) を開く。ファイルならその辞書バイナリを、
/// 拡張子を .dict にしたバイナリがあればそれを、なければ辞書ソースのディレクトリとして読む。
/// どれも無ければ失敗する
fn open_named_dict(path: &str) -> BinDict {
    let path = Path::new(path);
    let bin_path = path.with_extension("dict");
    if path.is_file() {
        open_binary(path)
    } else if bin_path.exists() {
        open_binary(&bin_path)
    } else if path.is_dir() {
        build_source_dir(path)
    } else {
        eprintln!("Error: dictionary not found: {}", path.display());
        std::process::exit(1);
    }
}

/// インストールした辞書を置くディレクトリ (fcitx5 アドオンと同じ場所)
fn data_home() -> Option<PathBuf> {
    match env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(xdg) => Some(PathBuf::from(xdg).join("jamo")),
        None => env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|home| PathBuf::from(home).join(".local/share/jamo")),
    }
}

/// 辞書を探して開く。順に: --dict、$JAMO_DICT、カレントからの data/ のバイナリ、
/// データホームのバイナリ、カレントからの data/ の辞書ソース。
/// 同じ場所では mozc 辞書を IPAdic より先に見る
fn load_dict(dict_path: Option<&str>) -> Arc<BinDict> {
    let start = Instant::now();
    let dict = find_dict(dict_path);
    eprintln!("Loaded in {:.2}s", start.elapsed().as_secs_f64());
    Arc::new(dict)
}

fn find_dict(dict_path: Option<&str>) -> BinDict {
    let from_env = env::var("JAMO_DICT").ok().filter(|v| !v.is_empty());
    if let Some(path) = dict_path.or(from_env.as_deref()) {
        return open_named_dict(path);
    }

    const NAMES: [&str; 2] = ["mozc", "ipadic"];
    let local: Vec<PathBuf> = NAMES
        .iter()
        .flat_map(|name| [format!("data/{name}"), format!("../data/{name}")])
        .map(PathBuf::from)
        .collect();
    let installed: Vec<PathBuf> = data_home()
        .into_iter()
        .flat_map(|home| NAMES.map(|name| home.join(name)))
        .collect();
    let binaries: Vec<PathBuf> = local
        .iter()
        .chain(&installed)
        .map(|p| p.with_extension("dict"))
        .collect();
    if let Some(path) = binaries.iter().find(|p| p.exists()) {
        return open_binary(path);
    }
    if let Some(dir) = local.iter().find(|p| p.exists()) {
        return build_source_dir(dir);
    }

    eprintln!("Error: no dictionary available");
    eprintln!("Hint: pass --dict <path>, set $JAMO_DICT, or put a dictionary at one of:");
    for path in &binaries {
        eprintln!("  {}", path.display());
    }
    eprintln!(
        "Build one with: scripts/fetch-mozc.sh && jamo dict build --dict data/mozc -o data/mozc.dict"
    );
    std::process::exit(1);
}

/// 引数の文字列を順に変換して 1 行ずつ出す。引数が無く標準入力がパイプやファイルなら、
/// 標準入力を 1 行ずつ変換する (空行は空行のまま)
fn cmd_convert(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);
    let (mut converter, context, texts) = parse_model_args(rest);
    let from_stdin = texts.is_empty();
    if from_stdin && std::io::stdin().is_terminal() {
        exit_with_usage("convert");
    }

    let dict = load_dict(dict_path.as_deref());
    // モデルがあればその出力、使えなければ変換の最良の結果
    let mut convert = |input: &str| {
        let by_model = converter
            .as_mut()
            .and_then(|c| c.convert(&context, input, dict.as_ref(), dict.as_ref()));
        let text = match by_model {
            Some(aligned) => aligned.text().to_string(),
            None => jamo_core::convert_with_conn(input, dict.as_ref(), dict.as_ref())
                .segments
                .iter()
                .map(|s| s.surface.as_str())
                .collect(),
        };
        println!("{text}");
    };
    if !from_stdin {
        texts.iter().for_each(|text| convert(text));
        return;
    }
    for line in std::io::stdin().lock().lines() {
        match line {
            Ok(line) => convert(line.trim_end_matches('\r')),
            Err(e) => {
                eprintln!("Error: failed to read stdin: {e}");
                std::process::exit(1);
            }
        }
    }
}

/// 入力ごとに、IME のセッションで変換したときの文節と候補を 1 行の JSON で出す。
/// 入力はキーを打つのと同じくセッションに 1 文字ずつ入れる (ローマ字はかなになり、かなはそのまま)。
/// 候補の並びはセッションの変換と同じ (学習は使わない)。
/// `--model` を付けると、モデルの出力が各文節の候補の先頭に来る (`--context` は左文脈)
fn cmd_candidates(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);
    let (mut converter, context, rest) = parse_model_args(rest);
    let mut n = 9;
    let mut inputs = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "-n" && i + 1 < rest.len() {
            n = rest[i + 1].parse().unwrap_or(n);
            i += 2;
        } else {
            inputs.push(rest[i].clone());
            i += 1;
        }
    }
    if inputs.is_empty() {
        exit_with_usage("candidates");
    }

    let dict = load_dict(dict_path.as_deref());
    for input in &inputs {
        let mut session = Session::new();
        session.set_left_context(&context);
        for ch in input.chars() {
            // Input 状態の feed は失敗しない
            let _ = session.feed(ch);
        }
        let mut whole = |left: &str, kana: &str| {
            converter
                .as_mut()
                .and_then(|c| c.convert(left, kana, dict.as_ref(), dict.as_ref()))
        };
        let clauses: Vec<serde_json::Value> =
            match session.convert(dict.as_ref(), dict.as_ref(), n, None, Some(&mut whole)) {
                Ok(()) => session
                    .clauses()
                    .iter()
                    .map(|c| serde_json::json!({"yomi": c.yomi, "candidates": c.candidates}))
                    .collect(),
                Err(_) => Vec::new(),
            };
        println!(
            "{}",
            serde_json::json!({"input": input, "clauses": clauses})
        );
    }
}

/// 漢字かな交じりの文字列ごとに読みを出す。--json なら語の区切りと語ごとの読みも出す
fn cmd_reading(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);
    let json = rest.iter().any(|a| a == "--json");
    let texts: Vec<&String> = rest.iter().filter(|a| *a != "--json").collect();
    if texts.is_empty() {
        exit_with_usage("reading");
    }

    let dict = load_dict(dict_path.as_deref());
    let texts: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
    let all = jamo_core::reverse::readings(&texts, dict.as_ref(), dict.as_ref());
    for (text, words) in texts.iter().zip(all) {
        let reading: String = words.iter().map(|w| w.reading.as_str()).collect();
        if json {
            println!(
                "{}",
                serde_json::json!({"text": text, "reading": reading, "words": words})
            );
        } else {
            println!("{reading}");
        }
    }
}

fn cmd_bench(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);
    let mut repeat = 20;
    let mut corpus = None;
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "--repeat" && i + 1 < rest.len() {
            repeat = rest[i + 1].parse().unwrap_or(20);
            i += 2;
        } else {
            corpus = Some(rest[i].clone());
            i += 1;
        }
    }
    let Some(corpus) = corpus else {
        exit_with_usage("bench");
    };

    let start = Instant::now();
    let dict = load_dict(dict_path.as_deref());
    let load_us = start.elapsed().as_secs_f64() * 1e6;
    let dict_bytes = dict.len() as u64;
    let args = bench::BenchArgs {
        corpus: Path::new(&corpus),
        repeat,
    };
    if let Err(e) = bench::run(&dict, dict_bytes, load_us, &args) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn cmd_serve(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);

    // --ime モード: IME IPC サーバー
    if rest.iter().any(|a| a == "--ime") {
        let dict = load_dict(dict_path.as_deref());
        let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
        rt.block_on(ime_server::run(dict));
        return;
    }

    let mut port: u16 = 8080;
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "--port" && i + 1 < rest.len() {
            port = rest[i + 1].parse().unwrap_or(8080);
            i += 2;
        } else {
            i += 1;
        }
    }

    let dict = load_dict(dict_path.as_deref());

    let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    rt.block_on(serve::run(port, dict));
}

fn cmd_dict(args: &[String]) {
    if args.is_empty() {
        exit_with_usage("dict");
    }

    match args[0].as_str() {
        "build" => cmd_dict_build(&args[1..]),
        "merge" => cmd_dict_merge(&args[1..]),
        "info" => cmd_dict_info(&args[1..]),
        _ => {
            eprintln!("Unknown dict subcommand: {}", args[0]);
            exit_with_usage("dict");
        }
    }
}

fn cmd_model(args: &[String]) {
    let number = |i: usize| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0);
    let path = |i: usize| Path::new(&args[i]);
    let result = match (args.first().map(String::as_str), args.len()) {
        (Some("build"), 5) if args[3] == "-o" => model::build_file(path(1), path(2), path(4)),
        (Some("info"), 2) => model::info(path(1)),
        (Some("run"), 4..=6) => model::run(path(1), path(2), path(3), number(4), number(5)),
        _ => exit_with_usage("model"),
    };
    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn cmd_dict_info(args: &[String]) {
    let Some(path) = args.first() else {
        eprintln!("Usage: jamo dict info <dict>");
        std::process::exit(1);
    };
    let dict = BinDict::open(Path::new(path)).unwrap_or_else(|e| {
        eprintln!("Error: {path}: {e}");
        std::process::exit(1);
    });
    if let Err(e) = dict.verify() {
        eprintln!("Error: {path}: {e}");
        std::process::exit(1);
    }

    let total = dict.len() as f64;
    println!(
        "{path} (v{}, total {:.1} MB)",
        dict.format_version(),
        total / 1e6
    );
    for s in dict.sections() {
        println!(
            "{:<16} {:8.2} MB  {:5.1}%",
            s.name,
            s.bytes as f64 / 1e6,
            s.bytes as f64 / total * 100.0
        );
    }
    let (nodes, tokens, combos, surfaces, exceptions) = dict.counts();
    println!(
        "trie nodes {nodes}, tokens {tokens}, id combos {combos}, pool surfaces {surfaces}, \
         matrix {}x{} (exceptions {exceptions})",
        dict.pos_size(),
        dict.pos_size()
    );
    println!(
        "stats: vocab {}, readings {}",
        dict.vocab_size(),
        dict.reading_count()
    );
}

fn cmd_dict_merge(args: &[String]) {
    let mut base_dir = None;
    let mut extras = Vec::new();
    let mut output = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => {
                base_dir = Some(args[i + 1].clone());
                i += 2;
            }
            "--extra" if i + 1 < args.len() => {
                extras.push(args[i + 1].clone());
                i += 2;
            }
            "-o" if i + 1 < args.len() => {
                output = Some(args[i + 1].clone());
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let base_dir = base_dir.unwrap_or_else(|| {
        eprintln!("Usage: jamo dict merge --base <dir> --extra <path>... -o <output>");
        std::process::exit(1);
    });
    let output = output.unwrap_or_else(|| {
        eprintln!("Usage: jamo dict merge --base <dir> --extra <path>... -o <output>");
        std::process::exit(1);
    });
    if extras.is_empty() {
        eprintln!("Error: at least one --extra path required");
        std::process::exit(1);
    }

    let start = Instant::now();

    let extra_paths: Vec<&Path> = extras.iter().map(|s| Path::new(s.as_str())).collect();
    eprintln!(
        "Merging base={} + {} extra source(s)...",
        base_dir,
        extras.len()
    );
    let dict = IpaDict::load_merge(Path::new(&base_dir), &extra_paths)
        .expect("failed to merge dictionaries");
    let load_time = start.elapsed();

    eprintln!(
        "Merged {} vocab, {} readings in {:.2}s",
        dict.vocab_size(),
        dict.reading_count(),
        load_time.as_secs_f64()
    );

    let save_start = Instant::now();
    dict.save_binary(Path::new(&output))
        .expect("failed to save binary dict");
    let save_time = save_start.elapsed();

    let file_size = std::fs::metadata(&output).unwrap().len();
    eprintln!(
        "Saved to {output} ({:.1} MB) in {:.2}s",
        file_size as f64 / 1_048_576.0,
        save_time.as_secs_f64()
    );
}

fn cmd_dict_build(args: &[String]) {
    let (dict_path, rest) = parse_dict_arg(args);

    let mut output = None;
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "-o" && i + 1 < rest.len() {
            output = Some(rest[i + 1].clone());
            i += 2;
        } else {
            i += 1;
        }
    }

    let output = output.unwrap_or_else(|| {
        eprintln!("Usage: jamo dict build [--dict DIR] -o <output>");
        std::process::exit(1);
    });

    let start = Instant::now();

    // ソースロード (mozc / IPAdic 自動判別)
    let dict_dir = dict_path.as_deref().unwrap_or("data/ipadic");
    let dict = load_source_dir(Path::new(dict_dir));
    let load_time = start.elapsed();

    eprintln!(
        "Loaded {} vocab, {} readings in {:.2}s",
        dict.vocab_size(),
        dict.reading_count(),
        load_time.as_secs_f64()
    );

    // バイナリ書き出し
    let save_start = Instant::now();
    dict.save_binary(Path::new(&output))
        .expect("failed to save binary dict");
    let save_time = save_start.elapsed();

    let file_size = std::fs::metadata(&output).unwrap().len();
    eprintln!(
        "Saved to {output} ({:.1} MB) in {:.2}s",
        file_size as f64 / 1_048_576.0,
        save_time.as_secs_f64()
    );
}
