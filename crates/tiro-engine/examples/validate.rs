//! Runs the real engines over the voice spike's recordings and compares the final pass with
//! the spike's timings. Needs the spike's data folder; run by `validations/voice/run.ps1`,
//! never by the tests.
//!
//! Usage: validate <spike-data-dir> [--polish] [--cpu]
//!
//! `--cpu` keeps Parakeet on the CPU, as the spike measured it; without it, it runs on the
//! first discrete GPU when there is one.

use tiro_engine::audio::{read_wav, BLOCK, RATE};
use tiro_engine::engine::{Streamer, Transcriber};
use tiro_engine::improve::{candidates, lang_of, split_pool, Lang};
use tiro_engine::llama::LlamaServer;
use tiro_engine::pipeline::{polish_guarded, rerun_language, PARAKEET_LANGUAGES};
use tiro_engine::transcribe::Runtime;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The glossary of the spike's polish run (`scripts/cleanup.py`).
const SPIKE_GLOSSARY: [&str; 41] = [
    "Argoz",
    "argozd",
    "Flutter",
    "Dart",
    "Rust",
    "cargo",
    "cargo clippy",
    "cargo fmt",
    "cargo test",
    "workspace",
    "worktree",
    "main",
    "commit",
    "merge",
    "rebase",
    "branch",
    "pull request",
    "settings.json",
    "CLAUDE.md",
    "PROTOCOL.md",
    "README.md",
    "AGENTS.md",
    "pubspec.yaml",
    "Cargo.toml",
    "hot reload",
    "file watcher",
    "session manager",
    "host",
    "endpoint",
    "payload",
    "JSON",
    "gRPC",
    "warnings",
    "clippy",
    "Claude Code",
    "MCP",
    "hook",
    "PowerShell",
    "Windows",
    "transcript",
    "check",
];

/// The spike's thread count for the figures compared here.
const THREADS: u32 = 8;
/// Runs per clip; the median is compared.
const RUNS: usize = 5;
/// How much slower than the spike the final pass may be (faster is fine).
const TOLERANCE: f64 = 0.20;

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// The hint the spike gave Parakeet (`bench.py`, `lang_for`).
fn spike_hint(stem: &str) -> Option<&'static str> {
    if stem.starts_with("es") || stem.starts_with("mix") {
        Some("es")
    } else if stem.starts_with("en") || stem == "jfk" {
        Some("en")
    } else {
        None
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(
        args.next()
            .expect("usage: validate <spike-data-dir> [--polish] [--cpu]"),
    );
    let rest: Vec<String> = args.collect();
    let polish = rest.iter().any(|a| a == "--polish");
    let gpu = !rest.iter().any(|a| a == "--cpu");
    match run(&data, polish, gpu) {
        Ok(0) => println!("\nvalidation passed"),
        Ok(failed) => {
            println!("\nvalidation FAILED: {failed} clip(s)");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("validate: {e}");
            std::process::exit(2);
        }
    }
}

/// Runs everything and returns how many clips failed: a final pass more than 20 % slower than
/// the spike's at 8 threads, or a text that differs from the spike's.
fn run(data: &Path, polish: bool, gpu: bool) -> Result<usize, String> {
    let runtime_dir = data.join("dl-transcribe/transcribe-native-windows-x86_64-cpu-vulkan");
    let models = data.join("models");
    let audio = data.join("audio");
    let results: serde_json::Value = serde_json::from_slice(
        &std::fs::read(data.join("results.json")).map_err(|e| format!("results.json: {e}"))?,
    )
    .map_err(|e| e.to_string())?;

    let mut wavs: Vec<PathBuf> = std::fs::read_dir(&audio)
        .map_err(|e| format!("{}: {e}", audio.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .collect();
    wavs.sort();
    if wavs.is_empty() {
        return Err(format!("no .wav files in {}", audio.display()));
    }

    let t = Instant::now();
    let runtime = Runtime::load(&runtime_dir, gpu).map_err(|e| e.to_string())?;
    let (mut streamer, mut nemotron) = runtime
        .nemotron(
            &models.join("nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf"),
            THREADS,
        )
        .map_err(|e| e.to_string())?;
    let mut parakeet = runtime
        .parakeet(&models.join("parakeet-tdt-0.6b-v3-Q8_0.gguf"), THREADS)
        .map_err(|e| e.to_string())?;
    println!(
        "loaded runtime and both models in {:.0} ms; {THREADS} threads; Parakeet languages: {}",
        ms(t.elapsed()),
        parakeet.languages().join(",")
    );
    println!("Nemotron languages: {}", nemotron.languages().join(","));

    // Warm both sessions as the spike did: 2 s of the first clip.
    let first = read_wav(&wavs[0]).map_err(|e| e.to_string())?;
    let warm = &first[..first.len().min(2 * RATE as usize)];
    nemotron
        .run(warm, Some("en-US"))
        .map_err(|e| e.to_string())?;
    parakeet.run(warm, None).map_err(|e| e.to_string())?;

    let mut finals = Vec::new();
    let mut failed = 0;
    println!();
    for wav in &wavs {
        let name = wav.file_name().unwrap().to_string_lossy().to_string();
        let stem = wav.file_stem().unwrap().to_string_lossy().to_string();
        let pcm = read_wav(wav).map_err(|e| e.to_string())?;
        let spike = results["runs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["file"] == name.as_str() && r["threads"] == THREADS);
        let reference = std::fs::read_to_string(wav.with_extension("txt"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        // 1. The spike's measurement: Parakeet offline with its hint.
        let hint = spike_hint(&stem);
        let mut times = Vec::new();
        let mut text = String::new();
        for _ in 0..RUNS {
            let t = Instant::now();
            text = parakeet.run(&pcm, hint).map_err(|e| e.to_string())?;
            times.push(ms(t.elapsed()));
        }
        let ours = median(times);
        println!(
            "== {name} ({:.1} s)  reference: {reference}",
            pcm.len() as f64 / RATE as f64
        );
        match spike.and_then(|r| r["parakeet_offline"]["ms"].as_f64()) {
            Some(theirs) => {
                let spike_text = spike.unwrap()["parakeet_offline"]["text"]
                    .as_str()
                    .unwrap_or("");
                let delta = (ours - theirs) / theirs;
                let slow = delta > TOLERANCE;
                let differs = text != spike_text;
                if slow || differs {
                    failed += 1;
                }
                let verdict = match (slow, differs) {
                    (false, false) => "ok",
                    (true, false) => "FAIL: more than 20 % slower",
                    (false, true) => "FAIL: text differs",
                    (true, true) => "FAIL: slower and text differs",
                };
                println!(
                    "   parakeet[{}] median {ours:.0} ms  spike {theirs:.0} ms  {:+.0} %  {verdict}",
                    hint.unwrap_or("auto"),
                    delta * 100.0,
                );
                println!("   parakeet text: {text}\n   spike text:    {spike_text}");
            }
            None => println!("   parakeet median {ours:.0} ms (not in the spike)\n   text: {text}"),
        }

        // 2. The pipeline's path: live text in 160 ms blocks, detected language, final pass.
        streamer.begin().map_err(|e| e.to_string())?;
        let mut feeds = Vec::new();
        for block in pcm.chunks(BLOCK) {
            let t = Instant::now();
            streamer.feed(block).map_err(|e| e.to_string())?;
            feeds.push(ms(t.elapsed()));
        }
        let t = Instant::now();
        let live = streamer.finish().map_err(|e| e.to_string())?;
        let finalize = ms(t.elapsed());
        let language = streamer.language();
        let european = language.as_deref().is_none_or(|l| {
            let p = l.split(['-', '_']).next().unwrap_or(l).to_ascii_lowercase();
            PARAKEET_LANGUAGES.contains(&p.as_str())
        });
        let t = Instant::now();
        // As the pipeline does: the language routes, Parakeet detects it itself, and runs
        // once more in the streamer's language when its text reads as another one.
        let live_text = format!("{}{}", live.committed, live.tentative);
        let mut rerun = None;
        let final_text = if european {
            let detected = parakeet.run(&pcm, None).map_err(|e| e.to_string())?;
            match rerun_language(language.as_deref(), &live_text, &detected) {
                Some(lang) => {
                    let code = if lang == Lang::Es { "es" } else { "en" };
                    let hinted = parakeet.run(&pcm, Some(code)).map_err(|e| e.to_string())?;
                    let kept = lang_of(&hinted) == lang;
                    rerun = Some((code, kept));
                    if kept {
                        hinted
                    } else {
                        detected
                    }
                }
                None => detected,
            }
        } else {
            nemotron
                .run(&pcm, language.as_deref())
                .map_err(|e| e.to_string())?
        };
        let final_ms = ms(t.elapsed());
        let feed_mean = feeds.iter().sum::<f64>() / feeds.len().max(1) as f64;
        println!(
            "   live: feed mean {feed_mean:.1} ms (spike R=3 {}), finalize {finalize:.0} ms; detected {:?}",
            spike
                .and_then(|r| r["stream"].as_array())
                .and_then(|s| s.iter().find(|x| x["att_right"] == 3))
                .and_then(|x| x["feed_mean_ms"].as_f64())
                .map_or("-".to_string(), |v| format!("{v:.1} ms")),
            language
        );
        println!("   live text:  {}", live.committed);
        println!(
            "   final ({}, {final_ms:.0} ms): {final_text}",
            if european { "parakeet" } else { "nemotron" }
        );
        if let Some((code, kept)) = rerun {
            println!(
                "   ran again in {code}: {}",
                if kept { "kept" } else { "discarded" }
            );
        }

        // 3. What the offline passes detect on their own, without a hint.
        let t = Instant::now();
        let nemo_auto = nemotron.run(&pcm, None).map_err(|e| e.to_string())?;
        println!(
            "   nemotron offline, no hint ({:.0} ms), detected {:?}: {nemo_auto}",
            ms(t.elapsed()),
            nemotron.detected_language()
        );
        parakeet.run(&pcm, None).map_err(|e| e.to_string())?;
        println!(
            "   parakeet, no hint, detected {:?}",
            parakeet.detected_language()
        );
        finals.push((name, final_text));
    }
    println!("\nfinal pass vs spike: {failed} clip(s) failed");

    if polish {
        let exe = data.join("dl-llama/x/llama-server.exe");
        let model = data.join("llm").join(tiro_engine::manifest::POLISH_MODEL);
        let draft = data.join("llm").join(tiro_engine::manifest::POLISH_DRAFT);
        let t = Instant::now();
        let mut server =
            LlamaServer::start(&exe, &model, Some(&draft), THREADS).map_err(|e| e.to_string())?;
        println!(
            "\nllama-server (pid {}) ready in {:.0} ms",
            server.pid(),
            ms(t.elapsed())
        );
        // The spike's glossary (`cleanup.py`) as the project's pool, and the pipeline's own
        // choice of terms from it; the terms ride in the system message.
        let pool: Vec<String> = SPIKE_GLOSSARY.iter().map(|s| s.to_string()).collect();
        let interrupt = std::sync::atomic::AtomicBool::new(false);
        let warm = "hola, esto es una prueba";
        let _ = polish_guarded(&mut server, warm, &pool, false, true, &interrupt, &|| false);
        // The spike's fixes: the clip and the text the fix produces.
        let fixes = [("mix2.wav", "settings.json"), ("mix3.wav", "PROTOCOL.md")];
        for (name, text) in &finals {
            let terms = candidates(&split_pool(&pool).0, text, false);
            let t = Instant::now();
            let improved = polish_guarded(&mut server, text, &pool, false, true, &interrupt, &|| false);
            let took = ms(t.elapsed());
            let fix = fixes.iter().find(|(clip, _)| clip == name).map(|(_, f)| *f);
            let shown = improved.as_deref().unwrap_or(text);
            let landed = fix.map(|f| {
                let word = if shown.contains(f) {
                    "lands"
                } else {
                    "MISSING"
                };
                format!("; fix {f:?} {word}")
            });
            println!(
                "   {name} [{}] {took:.0} ms {}: {}{}",
                terms.join(", "),
                if improved.is_some() {
                    "improved"
                } else {
                    "STANDS"
                },
                shown.replace('\n', " / "),
                landed.unwrap_or_default()
            );
        }
    }
    Ok(failed)
}
