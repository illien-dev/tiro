//! Runs the cases of the improve benchmark through the improver as the product runs it: a
//! real `llama-server`, `pipeline::polish_guarded`, nothing scripted. The server is started
//! here with the arguments after `--`, so that a model, a thread count or a flag can be
//! compared without a build. Writes a results file `score.py` of
//! `docs/reports/improve-bench-data` reads, with the server's own timings per case, and the
//! server's log beside it (`<out>.log`).
//!
//! ```text
//! cargo run --release -p tiro-engine --example improve_bench -- <llama-server.exe> <cases.json>
//!     <out.json> [--only id,id] [--cats cat,cat] [--keep <dir>] -- -m <model.gguf> -t 4 -c 8192 -np 1
//!     --device none --spec-type draft-mtp -md <draft.gguf>
//! ```

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tiro_engine::improve::{count_words, tier_of, Tier};
use tiro_engine::llama::LlamaClient;
use tiro_engine::pipeline::polish_guarded;
use tiro_engine::polish;

/// The time and the tokens of the `prompt eval time` and `eval time` lines of `log`.
fn timings(log: &str) -> (f64, u64, f64, u64, u64) {
    let (mut prompt_ms, mut prompt_n, mut gen_ms, mut gen_n, mut asks) = (0.0, 0, 0.0, 0, 0);
    for line in log.lines() {
        let Some((head, rest)) = line.split_once("eval time =") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let ms: f64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let n: u64 = parts.nth(2).and_then(|v| v.parse().ok()).unwrap_or(0);
        if head.trim_end().ends_with("prompt") {
            prompt_ms += ms;
            prompt_n += n;
            asks += 1;
        } else {
            gen_ms += ms;
            gen_n += n;
        }
    }
    (prompt_ms, prompt_n, gen_ms, gen_n, asks)
}

fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let (ours, server_args) = (&args[..split], &args[(split + 1).min(args.len())..]);
    let [exe, cases, out, flags @ ..] = ours else {
        return Err("usage: improve_bench <llama-server.exe> <cases.json> <out.json> [--only id,id] [--cats cat,cat] -- <server arguments>".into());
    };
    let flag = |name: &str| -> Vec<String> {
        flags
            .iter()
            .position(|f| f == name)
            .and_then(|i| flags.get(i + 1))
            .map(|v| v.split(',').map(str::to_string).collect())
            .unwrap_or_default()
    };
    let (only, cats) = (flag("--only"), flag("--cats"));
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(cases).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    // `--only` keeps its own order, so that a run can alternate short and long texts.
    let cases: Vec<&Value> = if only.is_empty() {
        cases
            .iter()
            .filter(|c| cats.is_empty() || cats.iter().any(|cat| c["cat"] == cat.as_str()))
            .collect()
    } else {
        only.iter()
            .filter_map(|id| cases.iter().find(|c| c["id"] == id.as_str()))
            .collect()
    };

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let log_path = Path::new(out).with_extension("log");
    let log = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut child = Command::new(exe)
        .args(["--port", &port.to_string(), "--no-webui"])
        .args(server_args)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| e.to_string())?;
    let base = format!("http://127.0.0.1:{port}");
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("llama-server exited: {status}; see {}", log_path.display()));
        }
        let up = tiro_engine::http::Request::local(&format!("{base}/health"), Duration::from_secs(1))
            .get()
            .is_ok_and(|r| r.status == 200);
        if up {
            break;
        }
        if started.elapsed() > Duration::from_secs(180) {
            let _ = child.kill();
            return Err("llama-server did not answer within 180 s".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let load_ms = started.elapsed().as_millis() as u64;
    // `--keep <dir>`: the folder the server was given as its `--slot-save-path`, where the
    // instructions it reads are kept, as the worker does on a CPU.
    let mut server = match flags.iter().position(|f| f == "--keep").and_then(|i| flags.get(i + 1)) {
        Some(dir) => LlamaClient::new(&base).keeping(Path::new(dir), "bench"),
        None => LlamaClient::new(&base),
    };

    // The worker's own warm-up: the instructions are read once, before the first text.
    let warming = Instant::now();
    let warmed = server.prepare(
        &polish::system_fixed(Tier::Short, false, true),
        Duration::from_secs(300),
    );
    let warm_ms = warming.elapsed().as_millis() as u64;
    if let Err(e) = warmed {
        println!("no warm-up: {}", e.message);
    }
    println!("load {load_ms} ms, instructions read in {warm_ms} ms");

    let interrupt = AtomicBool::new(false);
    let read_log = || std::fs::read_to_string(&log_path).unwrap_or_default();
    let mut seen = read_log().len();
    let mut rows = Vec::new();
    let mut walls: [Vec<u64>; 4] = Default::default();
    let mut totals = (0.0, 0u64, 0.0, 0u64, 0u64);
    for case in &cases {
        let text = case["text"].as_str().unwrap_or_default();
        // The pool as the worker holds it: the project's terms, and the owner's
        // `name=heard as|heard as` entries.
        let mut pool: Vec<String> = case["terms"]
            .as_array()
            .map(|terms| {
                terms
                    .iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(aliases) = case["aliases"].as_object() {
            for (term, heard) in aliases {
                let heard: Vec<&str> = heard
                    .as_array()
                    .map(|h| h.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                pool.push(format!("{term}={}", heard.join("|")));
            }
        }
        let typed = case["mode"] == "typed";
        let started = Instant::now();
        let improved = polish_guarded(&mut server, text, &pool, typed, true, &interrupt, &|| false);
        let wall = started.elapsed().as_millis() as u64;
        // The server writes a request's timings as it ends: a moment for them to land.
        std::thread::sleep(Duration::from_millis(30));
        let whole = read_log();
        let (prompt_ms, prompt_n, gen_ms, gen_n, asks) =
            timings(whole.get(seen..).unwrap_or_default());
        seen = whole.len();
        let tier = match tier_of(text) {
            Tier::Skip => 0,
            Tier::Short => 1,
            Tier::Medium => 2,
            Tier::Long => 3,
        };
        walls[tier].push(wall);
        totals.0 += prompt_ms;
        totals.1 += prompt_n;
        totals.2 += gen_ms;
        totals.3 += gen_n;
        totals.4 += asks;
        println!(
            "{:6} t{tier} {:4} words {wall:6} ms  prompt {prompt_n:4} tok {prompt_ms:6.0} ms  gen {gen_n:4} tok {gen_ms:6.0} ms  {}",
            case["id"].as_str().unwrap_or_default(),
            count_words(text),
            if improved.is_some() {
                "improved"
            } else {
                "stands"
            }
        );
        rows.push(json!({
            "id": case["id"], "tier": tier, "raw": "", "wall_ms": wall,
            "prompt_n": prompt_n, "prompt_ms": prompt_ms, "gen_n": gen_n, "gen_ms": gen_ms,
            "asks": asks,
            "reason": if improved.is_some() || tier == 0 { "" } else { "stands" },
            "final": improved.as_deref().unwrap_or(text),
        }));
    }
    // The server's memory at its end: the most it held in RAM, and what is its own.
    let memory = Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg(format!(
            "$p = Get-Process -Id {}; [int]($p.PeakWorkingSet64 / 1MB); [int]($p.PrivateMemorySize64 / 1MB)",
            child.id()
        ))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut memory = memory.split_whitespace().map(|v| v.parse::<u64>().unwrap_or(0));
    let (rss_mb, private_mb) = (memory.next().unwrap_or(0), memory.next().unwrap_or(0));
    let wall_total: u64 = walls.iter().flatten().sum();
    let [_, short, medium, long] = walls;
    let summary = json!({
        "load_ms": load_ms, "warm_ms": warm_ms, "wall_ms": wall_total,
        "rss_mb": rss_mb, "private_mb": private_mb,
        "median_ms": [median(short), median(medium), median(long)],
        "prompt_ms": totals.0, "prompt_n": totals.1, "gen_ms": totals.2, "gen_n": totals.3,
        "asks": totals.4,
        "prompt_tok_s": totals.1 as f64 * 1000.0 / totals.0.max(1.0),
        "gen_tok_s": totals.3 as f64 * 1000.0 / totals.2.max(1.0),
    });
    println!("{summary}");
    let _ = child.kill();
    let _ = child.wait();
    let report = json!({
        "variant": "rust", "server_args": server_args, "summary": summary, "results": rows,
    });
    std::fs::write(
        out,
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
