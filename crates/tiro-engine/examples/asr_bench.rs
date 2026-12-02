//! Measures the speech engines over a folder of recordings with their texts (`refs.json`:
//! `{"clip.wav": {"lang": "es", "text": "..."}}`): the final pass (time, word error rate
//! with no language named and with the recording's own named) and, unless `--final-only`,
//! the live stream (time per block, its end, the language it hears, its own error rate) and
//! the offline pass of the live model. Any model transcribe.cpp loads can stand as the final
//! pass (`--final`), on the CPU or on the discrete GPU (`--gpu`).
//!
//! ```text
//! cargo run --release -p tiro-engine --example asr_bench -- <transcribe dir> <models dir>
//!     <audio dir> [--threads N] [--runs N] [--final <file.gguf>] [--segment <seconds>]
//!     [--live <file.gguf>] [--gpu] [--final-only] [--limit N] [--out <file.json>]
//! ```

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tiro_engine::audio::{read_wav, BLOCK, RATE};
use tiro_engine::engine::{EngineError, Streamer, Transcriber};
use tiro_engine::transcribe::Runtime;

/// The words of `text`, lowercase, without punctuation.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The word edits between `said` and `heard`.
fn edits(said: &[String], heard: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, a) in said.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, b) in heard.iter().enumerate() {
            let now = (last + usize::from(a != b)).min(row[j] + 1).min(row[j + 1] + 1);
            last = row[j + 1];
            row[j + 1] = now;
        }
    }
    row[heard.len()]
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// The final text of `pcm`: whole, or in pieces of at most `segment` seconds, each cut at the
/// quietest block of its last five seconds.
fn final_text(
    model: &mut dyn Transcriber,
    pcm: &[f32],
    segment: Option<usize>,
    hint: Option<&str>,
) -> Result<String, EngineError> {
    let Some(most) = segment else {
        return model.run(pcm, hint);
    };
    let (mut from, mut parts) = (0, Vec::new());
    while from < pcm.len() {
        let most = from + most * RATE as usize;
        let to = if most >= pcm.len() {
            pcm.len()
        } else {
            let search = most - 5 * RATE as usize;
            let quietest = pcm[search..most]
                .chunks(BLOCK)
                .enumerate()
                .map(|(i, b)| (i, b.iter().map(|v| v * v).sum::<f32>()))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(i, _)| i);
            search + quietest * BLOCK + BLOCK / 2
        };
        parts.push(model.run(&pcm[from..to], hint)?);
        from = to;
    }
    Ok(parts.join(" "))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [runtime, models, audio, flags @ ..] = args.as_slice() else {
        return Err("usage: asr_bench <transcribe dir> <models dir> <audio dir> [--threads N] [--runs N] [--final <file.gguf>] [--segment <seconds>] [--gpu] [--final-only] [--limit N] [--out <file.json>]".into());
    };
    let flag = |name: &str| {
        flags
            .iter()
            .position(|f| f == name)
            .and_then(|i| flags.get(i + 1))
    };
    let has = |name: &str| flags.iter().any(|f| f == name);
    let threads: u32 = flag("--threads").and_then(|v| v.parse().ok()).unwrap_or(8);
    let runs: usize = flag("--runs").and_then(|v| v.parse().ok()).unwrap_or(3);
    let limit: usize = flag("--limit").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let segment: Option<usize> = flag("--segment").and_then(|v| v.parse().ok());
    let models = Path::new(models);
    let final_file = flag("--final")
        .map(PathBuf::from)
        .unwrap_or_else(|| models.join("parakeet-ultra-Q5_K_M.gguf"));
    let live_file = flag("--live")
        .map(PathBuf::from)
        .unwrap_or_else(|| models.join("nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf"));
    let refs: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(audio).join("refs.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let e = |e: EngineError| e.message;

    let runtime = Runtime::load(Path::new(runtime), has("--gpu")).map_err(e)?;
    let mut live = if has("--final-only") {
        None
    } else {
        let loading = Instant::now();
        let pair = runtime
            .nemotron(&live_file, threads)
            .map_err(e)?;
        println!("live model loaded in {:.0} ms", ms(loading));
        Some(pair)
    };
    let loading = Instant::now();
    let mut model = runtime.parakeet(&final_file, threads).map_err(e)?;
    let load_ms = ms(loading);
    println!(
        "final model loaded in {load_ms:.0} ms; {threads} threads; it takes as a hint: {}",
        model.languages().join(",")
    );

    let mut rows = Vec::new();
    // Per language: audio seconds, final ms, word edits of the final text with no hint, with
    // the recording's language named and of the live text, and the words said.
    let mut sums: std::collections::BTreeMap<String, [f64; 6]> = Default::default();
    let (mut clips, mut first) = (0, true);
    let (mut feed_total, mut feed_n, mut feed_worst, mut finish_total) = (0.0, 0usize, 0.0f64, 0.0);
    let mut names: Vec<&String> = refs.as_object().ok_or("refs.json is not an object")?.keys().collect();
    names.sort();
    for name in names.into_iter().take(limit) {
        let pcm = read_wav(&Path::new(audio).join(name)).map_err(|e| e.to_string())?;
        let seconds = pcm.len() as f64 / RATE as f64;
        let lang = refs[name]["lang"].as_str().unwrap_or("").to_string();
        let said = words(refs[name]["text"].as_str().unwrap_or(""));
        if first {
            let cold = Instant::now();
            final_text(&mut model, &pcm, segment, None).map_err(e)?;
            println!("first pass, cold: {:.0} ms for {seconds:.1} s", ms(cold));
            first = false;
        }
        let mut times = Vec::new();
        let mut text = String::new();
        for _ in 0..runs {
            let started = Instant::now();
            text = final_text(&mut model, &pcm, segment, None).map_err(e)?;
            times.push(ms(started));
        }
        times.sort_by(f64::total_cmp);
        let final_ms = times[times.len() / 2];
        let hinted = final_text(&mut model, &pcm, segment, Some(&lang)).map_err(e)?;

        let mut row = json!({
            "clip": name, "lang": lang, "seconds": seconds, "final_ms": final_ms, "final": text,
            "hinted": hinted, "words": said.len(),
        });
        let (mut live_edits, mut live_note) = (0, String::new());
        if let Some((streamer, nemotron)) = &mut live {
            streamer.begin().map_err(e)?;
            let (mut total, mut worst, mut n) = (0.0, 0.0f64, 0usize);
            for block in pcm.chunks(BLOCK) {
                let mut padded = block.to_vec();
                padded.resize(BLOCK, 0.0);
                let started = Instant::now();
                streamer.feed(&padded).map_err(e)?;
                let took = ms(started);
                total += took;
                worst = worst.max(took);
                n += 1;
            }
            let started = Instant::now();
            let heard = streamer.finish().map_err(e)?;
            let finish_ms = ms(started);
            let heard = format!("{}{}", heard.committed, heard.tentative);
            let heard_as = streamer.language().unwrap_or_default();
            let started = Instant::now();
            let offline = nemotron.run(&pcm, None).map_err(e)?;
            let offline_ms = ms(started);
            live_edits = edits(&said, &words(&heard));
            feed_total += total;
            feed_n += n;
            feed_worst = feed_worst.max(worst);
            finish_total += finish_ms;
            live_note = format!(
                "  feed {:5.1} ms (worst {worst:4.0})  end {finish_ms:4.0} ms  heard {heard_as:6}  live wer {:5.1} %  offline {offline_ms:5.0} ms",
                total / n.max(1) as f64,
                100.0 * live_edits as f64 / said.len().max(1) as f64,
            );
            row["live"] = json!(heard);
            row["heard_as"] = json!(heard_as);
            row["offline"] = json!(offline);
            row["offline_ms"] = json!(offline_ms);
        }

        let (final_edits, hinted_edits) = (edits(&said, &words(&text)), edits(&said, &words(&hinted)));
        let sum = sums.entry(lang.clone()).or_default();
        for (at, more) in [seconds, final_ms, final_edits as f64, hinted_edits as f64, live_edits as f64, said.len() as f64]
            .into_iter()
            .enumerate()
        {
            sum[at] += more;
        }
        clips += 1;
        println!(
            "{name:18} {seconds:5.1} s  final {final_ms:6.0} ms  wer {:5.1} %  named {:5.1} %{live_note}",
            100.0 * final_edits as f64 / said.len().max(1) as f64,
            100.0 * hinted_edits as f64 / said.len().max(1) as f64,
        );
        row["final_edits"] = json!(final_edits);
        row["hinted_edits"] = json!(hinted_edits);
        rows.push(row);
    }
    let mut summary = serde_json::Map::new();
    for (lang, [seconds, final_ms, final_edits, hinted_edits, live_edits, said]) in &sums {
        println!(
            "{lang}: {seconds:.0} s of audio, final pass {final_ms:.0} ms ({:.1}x real time), wer {:.2} %, with the language named {:.2} %, live wer {:.2} %",
            seconds * 1000.0 / final_ms,
            100.0 * final_edits / said,
            100.0 * hinted_edits / said,
            100.0 * live_edits / said
        );
        summary.insert(
            lang.clone(),
            json!({
                "seconds": seconds, "final_ms": final_ms, "speed": seconds * 1000.0 / final_ms,
                "wer": 100.0 * final_edits / said, "hinted_wer": 100.0 * hinted_edits / said,
                "live_wer": 100.0 * live_edits / said,
            }),
        );
    }
    if live.is_some() {
        println!(
            "feed {:.1} ms mean, {feed_worst:.0} ms worst; stream end {:.0} ms mean",
            feed_total / feed_n.max(1) as f64,
            finish_total / clips.max(1) as f64,
        );
    }
    if let Some(out) = flag("--out") {
        let report = json!({
            "threads": threads, "final_model": final_file, "load_ms": load_ms,
            "feed_ms": feed_total / feed_n.max(1) as f64, "feed_worst_ms": feed_worst,
            "finish_ms": finish_total / clips.max(1) as f64, "by_language": summary, "clips": rows,
        });
        std::fs::write(out, serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
