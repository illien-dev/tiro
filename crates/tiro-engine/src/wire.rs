//! The worker's line protocol: `argozd` writes [`Command`]s to its stdin, the worker writes
//! [`Event`]s to its stdout. One JSON object per line, tagged by `"type"` in snake_case.
//!
//! The worker's side is written by hand here ([`read_command`], [`write_event`]); the app's
//! is serde's, from the same types (the `serde` feature). The tests hold the two together.

use crate::json::{quote, Json};
use crate::types::{VoiceFailure, VoicePhase, VoiceState};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Write as _};
use std::io::{self, Write};
use std::path::PathBuf;

/// How many frequency bands (bars) `Bands` carries.
pub const BANDS: usize = 7;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(tag = "type", rename_all = "snake_case"))]
pub enum Command {
    /// Load the models (and the project's vocabulary) ahead of the first utterance.
    Prepare {
        project: Option<PathBuf>,
        /// Start the polish server too: the dictations that follow will be polished.
        #[cfg_attr(feature = "serde", serde(default))]
        polish: bool,
    },
    Start {
        utterance: u64,
        project: Option<PathBuf>,
        polish: bool,
        /// The polish may write lists and paragraphs.
        #[cfg_attr(feature = "serde", serde(default = "yes"))]
        format: bool,
        /// More terms for this dictation alone: the owner's dictionary, the words of the
        /// window the text goes to.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Vec::is_empty"))]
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
        #[cfg_attr(feature = "serde", serde(default))]
        typed: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(tag = "type", rename_all = "snake_case"))]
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
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Option::is_none"))]
        path: Option<PathBuf>,
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "String::is_empty"))]
        page: String,
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Option::is_none"))]
        message: Option<String>,
    },
    /// The answer to `Polish`: the polished text, or `None` when the text stands (no polish
    /// model, the polisher failed or was too slow, or the guard threw its answer out).
    Polished {
        request: u64,
        text: Option<String>,
    },
}

#[cfg(feature = "serde")]
fn yes() -> bool {
    true
}

/// Parses one line of the worker's stdin.
pub fn read_command(line: &str) -> Result<Command, String> {
    let j = Json::parse(line.trim())?;
    let bad = |key: &str| format!("a command without a `{key}` it can use");
    // A field that may be left out.
    let flag = |key: &str, default: bool| match j.get(key) {
        Json::Null => Ok(default),
        v => v.bool().ok_or_else(|| bad(key)),
    };
    let project = || j.get("project").maybe_text().map(|p| p.map(PathBuf::from)).map_err(|()| bad("project"));
    let number = |key: &str| j.get(key).u64().ok_or_else(|| bad(key));
    Ok(match j.get("type").text() {
        Some("prepare") => Command::Prepare { project: project()?, polish: flag("polish", false)? },
        Some("start") => Command::Start {
            utterance: number("utterance")?,
            project: project()?,
            polish: j.get("polish").bool().ok_or_else(|| bad("polish"))?,
            format: flag("format", true)?,
            terms: match j.get("terms") {
                Json::Null => Vec::new(),
                v => v
                    .list()
                    .and_then(|l| l.iter().map(|t| t.text().map(str::to_string)).collect())
                    .ok_or_else(|| bad("terms"))?,
            },
        },
        Some("stop") => Command::Stop,
        Some("cancel") => Command::Cancel,
        Some("shutdown") => Command::Shutdown,
        Some("polish") => Command::Polish {
            request: number("request")?,
            text: j.get("text").text().ok_or_else(|| bad("text"))?.to_string(),
            project: project()?,
            typed: flag("typed", false)?,
        },
        _ => return Err("a command of no known `type`".into()),
    })
}

/// The name of a state or a reason as the line says it: `NoMicrophone` is `no_microphone`.
fn name(variant: &impl Debug) -> String {
    let mut out = String::new();
    for c in format!("{variant:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Adds a text that may not be there: `null` then.
fn maybe(line: &mut String, text: Option<&str>) {
    match text {
        Some(text) => quote(line, text),
        None => line.push_str("null"),
    }
}

/// Adds a number: `null` when it is not one, as serde writes it.
fn number(line: &mut String, n: f32) {
    if n.is_finite() {
        let _ = write!(line, "{n}");
    } else {
        line.push_str("null");
    }
}

/// Writes `e` as one line and flushes, so the reader sees it at once.
pub fn write_event(out: &mut impl Write, e: &Event) -> io::Result<()> {
    let mut line = String::new();
    // Writing into a `String` cannot fail.
    let _ = match e {
        Event::Ready => write!(line, r#"{{"type":"ready""#),
        Event::State { state, reason, message } => {
            let _ = write!(line, r#"{{"type":"state","state":"{}","reason":"#, name(state));
            maybe(&mut line, reason.as_ref().map(name).as_deref());
            line.push_str(r#","message":"#);
            maybe(&mut line, message.as_deref());
            Ok(())
        }
        Event::Text { utterance, phase, committed, tentative } => {
            let _ = write!(line, r#"{{"type":"text","utterance":{utterance},"phase":"{}","committed":"#, name(phase));
            quote(&mut line, committed);
            line.push_str(r#","tentative":"#);
            quote(&mut line, tentative);
            Ok(())
        }
        Event::Level { level } => {
            line.push_str(r#"{"type":"level","level":"#);
            number(&mut line, *level);
            Ok(())
        }
        Event::Bands { bands } => {
            line.push_str(r#"{"type":"bands","bands":"#);
            for (i, band) in bands.iter().enumerate() {
                line.push(if i == 0 { '[' } else { ',' });
                number(&mut line, *band);
            }
            line.push(']');
            Ok(())
        }
        Event::Install { part, state, done, total } => {
            write!(line, r#"{{"type":"install","part":"{}","state":"{}","done":{done},"total":{total}"#, name(part), name(state))
        }
        Event::Update { state, version, done, total, path, page, message } => {
            let _ = write!(line, r#"{{"type":"update","state":"{}","version":"#, name(state));
            quote(&mut line, version);
            let _ = write!(line, r#","done":{done},"total":{total}"#);
            let path = path.as_ref().map(|p| p.to_string_lossy());
            for (key, text) in [("path", path.as_deref()), ("page", Some(page.as_str()).filter(|p| !p.is_empty())), ("message", message.as_deref())] {
                if let Some(text) = text {
                    let _ = write!(line, r#","{key}":"#);
                    quote(&mut line, text);
                }
            }
            Ok(())
        }
        Event::Polished { request, text } => {
            let _ = write!(line, r#"{{"type":"polished","request":{request},"text":"#);
            maybe(&mut line, text.as_deref());
            Ok(())
        }
    };
    line.push_str("}\n");
    out.write_all(line.as_bytes())?;
    out.flush()
}
