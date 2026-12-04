//! The worker's line protocol: `argozd` writes [`Command`]s to its stdin, the worker writes
//! [`Event`]s to its stdout. One JSON object per line, tagged by `"type"` in snake_case.

use crate::types::{VoiceFailure, VoicePhase, VoiceState};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::PathBuf;

/// How many frequency bands (bars) `Bands` carries.
pub const BANDS: usize = 7;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Load the models (and the project's vocabulary) ahead of the first utterance.
    Prepare {
        project: Option<PathBuf>,
        /// Start the polish server too: the dictations that follow will be polished.
        #[serde(default)]
        polish: bool,
    },
    Start {
        utterance: u64,
        project: Option<PathBuf>,
        polish: bool,
        /// The polish may write lists and paragraphs.
        #[serde(default = "yes")]
        format: bool,
        /// More terms for this dictation alone: the owner's dictionary, the words of the
        /// window the text goes to.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        terms: Vec<String>,
    },
    Stop,
    Cancel,
    Shutdown,
    /// Polish `text`, said elsewhere (a phone), as a dictation's final text is polished:
    /// with the terms of `project`, behind the same guard. Answered with `Polished` of the
    /// same `request`.
    /// `typed` says the text was written by hand: nobody misheard it, so only the project's
    /// own terms are candidates.
    Polish {
        request: u64,
        text: String,
        project: Option<PathBuf>,
        #[serde(default)]
        typed: bool,
        /// Instead of polishing `text`, change it as this says ("hazlo más corto"): a
        /// correction dictated over a text already written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instruction: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Ready,
    State {
        state: VoiceState,
        reason: Option<VoiceFailure>,
        message: Option<String>,
    },
    Text {
        utterance: u64,
        phase: VoicePhase,
        committed: String,
        tentative: String,
    },
    Level {
        level: f32,
    },
    /// The loudness of each frequency band of the last 20 ms heard, 0 to 1, low to high
    /// (`bands.rs`).
    Bands {
        bands: [f32; BANDS],
    },
    /// Progress of `tiro-engine --install`: bytes done of the part's total.
    Install {
        part: crate::types::VoicePart,
        state: crate::types::VoiceInstallState,
        done: u64,
        total: u64,
    },
    /// A step of `tiro-engine --update`: the newer `version` (empty when there is none),
    /// the bytes done of its installer's total, with `ready` what to install (`path`), the
    /// release's `page`, and with `failed` why (`message`).
    Update {
        state: crate::types::UpdateState,
        version: String,
        done: u64,
        total: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        page: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// The answer to `Polish`: the polished text, or `None` when the text stands (no polish
    /// model, the polisher failed or was too slow, or the guard threw its answer out).
    Polished {
        request: u64,
        text: Option<String>,
    },
}

fn yes() -> bool {
    true
}

/// Parses one line of the worker's stdin.
pub fn read_command(line: &str) -> Result<Command, String> {
    serde_json::from_str(line.trim()).map_err(|e| e.to_string())
}

/// Writes `e` as one line and flushes, so the reader sees it at once.
pub fn write_event(out: &mut impl Write, e: &Event) -> io::Result<()> {
    let mut line = serde_json::to_vec(e).map_err(io::Error::other)?;
    line.push(b'\n');
    out.write_all(&line)?;
    out.flush()
}
