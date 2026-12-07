//! The dictation worker: owns the microphone and the speech-to-text engine, and talks to
//! the Tiro app over stdin/stdout, one JSON object per line.
//!
//! Without the `engine` feature only the protocol ([`wire`], [`types`]), the list of model
//! files ([`manifest`]) and the release notes kept on disk ([`notes`]) are built: what the app
//! needs to talk to the worker.

pub mod json;
pub mod manifest;
pub mod notes;
pub mod types;
pub mod wire;

#[cfg(feature = "engine")]
pub mod audio;
#[cfg(feature = "engine")]
pub mod bands;
#[cfg(feature = "engine")]
pub mod capture;
#[cfg(feature = "engine")]
pub mod devices;
#[cfg(feature = "engine")]
pub mod engine;
#[cfg(feature = "engine")]
pub mod glossary;
#[cfg(feature = "engine")]
pub mod http;
#[cfg(feature = "engine")]
pub mod improve;
#[cfg(feature = "engine")]
pub mod install;
#[cfg(feature = "engine")]
pub mod llama;
#[cfg(feature = "engine")]
pub mod pipeline;
#[cfg(feature = "engine")]
pub mod polish;
#[cfg(feature = "engine")]
pub mod system;
#[cfg(feature = "engine")]
pub mod transcribe;
#[cfg(feature = "engine")]
pub mod update;
#[cfg(feature = "engine")]
pub mod worker;

/// Runs the worker with its command-line arguments and returns the exit code.
#[cfg(feature = "engine")]
pub fn run(args: impl Iterator<Item = String>) -> i32 {
    match worker::parse(args) {
        Ok(options) => worker::run(options),
        Err(e) => {
            eprintln!("tiro-engine: {e}
{}", worker::USAGE);
            2
        }
    }
}
