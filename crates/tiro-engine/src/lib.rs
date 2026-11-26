//! The dictation worker: owns the microphone and the speech-to-text engine, and talks to
//! `argozd` over stdin/stdout, one JSON object per line.

pub mod audio;
pub mod bands;
pub mod capture;
pub mod engine;
pub mod glossary;
pub mod improve;
pub mod install;
pub mod llama;
pub mod manifest;
pub mod pipeline;
pub mod polish;
pub mod transcribe;
pub mod types;
pub mod wire;
pub mod worker;

/// Runs the worker with its command-line arguments and returns the exit code.
pub fn run(args: impl Iterator<Item = String>) -> i32 {
    match worker::parse(args) {
        Ok(options) => worker::run(options),
        Err(e) => {
            eprintln!(
                "tiro-engine: {e}
{}",
                worker::USAGE
            );
            2
        }
    }
}
