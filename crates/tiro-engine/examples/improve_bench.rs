//! Runs the cases of the improve benchmark through the improver as the product runs it: the
//! real `llama-server` on the polish model, `pipeline::polish_guarded`, nothing scripted.
//! Writes a results file `score.py` of `docs/reports/improve-bench-data` reads, so that the
//! Rust is scored on the same cases as the Python it was settled in.
//!
//! ```text
//! cargo run --release -p tiro-engine --example improve_bench -- <llama-server.exe> <model.gguf>
//!     <draft.gguf> <cases.json> <out.json>
//! ```

use tiro_engine::improve::{count_words, tier_of, Tier};
use tiro_engine::llama::LlamaServer;
use tiro_engine::pipeline::polish_guarded;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [exe, model, draft, cases, out] = args.as_slice() else {
        return Err("usage: improve_bench <llama-server.exe> <model.gguf> <draft.gguf> <cases.json> <out.json>".into());
    };
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(cases).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut server =
        LlamaServer::start(Path::new(exe), Path::new(model), Some(Path::new(draft)), 8)
            .map_err(|e| e.message)?;
    let interrupt = AtomicBool::new(false);
    let warm = "hola, esto es una prueba";
    let _ = polish_guarded(&mut server, warm, &[], false, true, &interrupt, &|| false);
    let mut rows = Vec::new();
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
        let tier = match tier_of(text) {
            Tier::Skip => 0,
            Tier::Short => 1,
            Tier::Medium => 2,
            Tier::Long => 3,
        };
        println!(
            "{:6} t{tier} {:4} words {wall:6} ms  {}",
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
            "reason": if improved.is_some() || tier == 0 { "" } else { "stands" },
            "final": improved.as_deref().unwrap_or(text),
        }));
    }
    let report = json!({"variant": "rust", "results": rows});
    std::fs::write(
        out,
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
