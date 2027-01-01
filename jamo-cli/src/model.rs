//! `jamo model`: 変換モデルのファイルを作る、中身を見る、プロンプトを通す

use std::io;
use std::path::Path;
use std::time::Instant;

use jamo_core::neural::{BuildInput, Model, Prompt, VERSION, Work, build};

/// 1 回の変換で生成するトークンの上限
const MAX_NEW: usize = 100;

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// `path` の失敗は、ファイル名を付けて伝える
fn at<T>(path: &Path, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

pub fn build_file(weights: &Path, vocab_dir: &Path, output: &Path) -> io::Result<()> {
    let weights_bytes = at(weights, std::fs::read(weights))?;
    let vocab_path = vocab_dir.join("vocab.json");
    let vocab: Vec<String> = at(
        &vocab_path,
        std::fs::read(&vocab_path)
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| invalid(e.to_string()))),
    )?;
    let meta_path = vocab_dir.join("meta.json");
    let meta: serde_json::Value = at(
        &meta_path,
        std::fs::read(&meta_path)
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| invalid(e.to_string()))),
    )?;
    let ctx_chars = meta["ctx_chars"]
        .as_u64()
        .ok_or_else(|| invalid(format!("{}: no ctx_chars", meta_path.display())))?;
    let model = at(
        weights,
        build(BuildInput {
            weights: &weights_bytes,
            vocab: &vocab,
            ctx_chars: ctx_chars as usize,
        }),
    )?;
    at(output, std::fs::write(output, &model))?;
    eprintln!(
        "Saved to {} ({:.1} MB)",
        output.display(),
        model.len() as f64 / 1e6
    );
    Ok(())
}

pub fn info(path: &Path) -> io::Result<()> {
    let model = at(path, Model::open(path))?;
    let s = model.shape();
    println!(
        "{} (v{VERSION}, total {:.1} MB)",
        path.display(),
        model.file_len() as f64 / 1e6
    );
    println!(
        "vocab {}, d {}, layers {}, heads {}, ratio {}, positions {}",
        s.vocab, s.d, s.layers, s.heads, s.ratio, s.max_len
    );
    println!(
        "candidate ranks {}, n-gram table {} x {}, left context {} chars",
        s.ranks, s.ng_rows, s.ng_dim, s.ctx_chars
    );
    Ok(())
}

/// `export.py` のプロンプトファイルを読む。問題ごとの (プロンプト、手本のトークン)
fn read_prompts(bytes: &[u8], ranks: usize) -> io::Result<Vec<(Prompt, Vec<u16>)>> {
    let mut at = 0usize;
    let mut take = |n: usize| -> io::Result<&[u8]> {
        let part = bytes
            .get(at..at.saturating_add(n))
            .ok_or_else(|| invalid("prompt file is cut short"))?;
        at += n;
        Ok(part)
    };
    let u32_of = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let u16s = |b: &[u8]| -> Vec<u16> {
        let pairs = b.as_chunks::<2>().0;
        pairs.iter().map(|&c| u16::from_le_bytes(c)).collect()
    };
    let count = u32_of(take(4)?);
    if u32_of(take(4)?) != ranks {
        return Err(invalid("prompt file and model disagree on candidate ranks"));
    }
    let mut items = Vec::new();
    for _ in 0..count {
        let n = u32_of(take(4)?);
        let two = n.saturating_mul(2);
        let prompt = Prompt {
            ids: u16s(take(two)?),
            cand: u16s(take(two.saturating_mul(ranks))?),
            mark: u16s(take(two)?),
        };
        let reference = u32_of(take(4)?);
        items.push((prompt, u16s(take(reference.saturating_mul(2))?)));
    }
    Ok(items)
}

/// 中央値、90% 点、最大、合計 (ミリ秒) の JSON
fn quantiles(mut ms: Vec<f64>) -> serde_json::Value {
    ms.sort_by(f64::total_cmp);
    let at = |f: f64| ms[((ms.len() - 1) as f64 * f) as usize];
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    serde_json::json!({
        "median": round(at(0.5)), "p90": round(at(0.9)), "max": round(at(1.0)),
        "sum": round(ms.iter().sum()),
    })
}

/// プロンプトファイルの問題を順に変換し、生成したトークンを書く。
/// 出力は 問題数 (i32)、問題ごとに 長さ (i32) とトークン (u16)。`scripts/neural/score.py` が読む
pub fn run(
    model_path: &Path,
    prompts_path: &Path,
    output: &Path,
    limit: usize,
    first: usize,
) -> io::Result<()> {
    let model = at(model_path, Model::open(model_path))?;
    let bytes = at(prompts_path, std::fs::read(prompts_path))?;
    let items = at(prompts_path, read_prompts(&bytes, model.shape().ranks))?;
    let mut work = Work::new(&model);
    let mut out = vec![0u8; 4];
    let (mut prompt_ms, mut generation_ms, mut total_ms) = (Vec::new(), Vec::new(), Vec::new());
    let (mut same, mut prompt_tokens, mut generated_tokens) = (0usize, 0usize, 0usize);
    let positions = model.shape().max_len - 1 - MAX_NEW.min(model.shape().max_len - 2);
    let start = Instant::now();
    for (prompt, reference) in items.iter().skip(first) {
        if limit > 0 && total_ms.len() >= limit {
            break;
        }
        let t0 = Instant::now();
        let generation = at(prompts_path, model.begin(&mut work, prompt, MAX_NEW))?;
        let t1 = Instant::now();
        let ids: Vec<u16> = generation.collect();
        let t2 = Instant::now();
        prompt_ms.push((t1 - t0).as_secs_f64() * 1e3);
        generation_ms.push((t2 - t1).as_secs_f64() * 1e3);
        total_ms.push((t2 - t0).as_secs_f64() * 1e3);
        prompt_tokens += prompt.ids.len().min(positions);
        generated_tokens += ids.len();
        same += (ids == *reference) as usize;
        out.extend_from_slice(&(ids.len() as u32).to_le_bytes());
        out.extend(ids.iter().flat_map(|t| t.to_le_bytes()));
    }
    let wall = start.elapsed().as_secs_f64();
    let done = total_ms.len();
    if done == 0 {
        return Err(invalid("no items run"));
    }
    out[..4].copy_from_slice(&(done as u32).to_le_bytes());
    at(output, std::fs::write(output, &out))?;
    let s = model.shape();
    println!(
        "{}",
        serde_json::json!({
            "mode": "i8", "vocab": s.vocab, "d": s.d, "layers": s.layers, "items": done,
            "same_as_reference": same, "prompt_tokens": prompt_tokens, "generated_tokens": generated_tokens,
            "wall_s": (wall * 100.0).round() / 100.0,
            "prompt_ms": quantiles(prompt_ms), "generation_ms": quantiles(generation_ms), "total_ms": quantiles(total_ms),
        })
    );
    Ok(())
}
