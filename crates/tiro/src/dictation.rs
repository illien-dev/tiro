//! One dictation, from the shortcut to the review: what the app sends the engine and what it
//! makes of the engine's events. Pure, so the tests drive it with events by hand.

use crate::lang::tr;
use crate::engine::Msg;
use crate::settings::Polish;
use tiro_engine::types::{VoicePhase, VoiceState};
use tiro_engine::wire::{Command, Event};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// The microphone is open (or opening while the models load).
    Recording,
    /// Stopped: the final pass and the polish run. The shortcut is ignored meanwhile.
    Finishing,
    /// The text waits for Insert, Copy or Discard.
    Review,
}

/// How a dictation ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Ready {
        heard: String,
        polished: Option<String>,
    },
    /// Nothing was said.
    Nothing,
    Failed {
        message: String,
        /// What had been heard live, kept in the history.
        partial: String,
    },
}

#[derive(Debug)]
pub struct Session {
    pub phase: Phase,
    /// The dictation runs in the dashboard's sandbox: its text is shown there, not inserted.
    pub sandbox: bool,
    utterance: u64,
    committed: String,
    tentative: String,
    heard: String,
    polished: Option<String>,
    /// What the engine says it is doing (`Preparing` while models load).
    pub state: Option<VoiceState>,
    /// The terms the next dictation is started with ([`crate::voice::terms`]).
    pub terms: Vec<String>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            phase: Phase::Idle,
            sandbox: false,
            utterance: 0,
            committed: String::new(),
            tentative: String::new(),
            heard: String::new(),
            polished: None,
            state: None,
            terms: Vec::new(),
        }
    }
}

impl Session {
    /// The shortcut: starts a dictation when idle, stops the one recording; otherwise nothing.
    pub fn toggle(&mut self, polish: Polish, sandbox: bool) -> Option<Command> {
        match self.phase {
            Phase::Idle => {
                self.utterance += 1;
                self.phase = Phase::Recording;
                self.sandbox = sandbox;
                self.committed.clear();
                self.tentative.clear();
                self.heard.clear();
                self.polished = None;
                self.state = None;
                let (polish, format) = polish.flags();
                Some(Command::Start {
                    utterance: self.utterance,
                    project: None,
                    polish,
                    format,
                    terms: std::mem::take(&mut self.terms),
                })
            }
            Phase::Recording => {
                self.phase = Phase::Finishing;
                Some(Command::Stop)
            }
            Phase::Finishing | Phase::Review => None,
        }
    }

    /// Escape while recording or finishing: the engine drops it; what was heard so far is
    /// given back to be kept in the history.
    pub fn cancel(&mut self) -> Option<(Command, String)> {
        match self.phase {
            Phase::Recording | Phase::Finishing => {
                self.phase = Phase::Idle;
                Some((Command::Cancel, self.live()))
            }
            _ => None,
        }
    }

    /// The review closed (inserted, copied or discarded).
    pub fn reviewed(&mut self) {
        if self.phase == Phase::Review {
            self.phase = Phase::Idle;
        }
    }

    /// Opens the review on a text that was not dictated (the selection of another app), or
    /// again after a change dictated over it came to nothing.
    pub fn open_review(&mut self) {
        if self.phase == Phase::Idle {
            self.phase = Phase::Review;
        }
    }

    /// The live text: what is settled and what may still change.
    pub fn live(&self) -> String {
        join(&self.committed, &self.tentative)
    }

    /// The live text in its two parts, for the widget to tell them apart: what is settled,
    /// and what may still change.
    pub fn live_parts(&self) -> (String, String) {
        (self.committed.trim().to_string(), self.tentative.trim().to_string())
    }

    /// Takes an engine message; the outcome when it ends the dictation.
    pub fn on(&mut self, msg: &Msg) -> Option<Outcome> {
        let active = matches!(self.phase, Phase::Recording | Phase::Finishing);
        match msg {
            Msg::Exited(_) if active => Some(self.end(Outcome::Failed {
                message: tr("El motor de voz se detuvo.").into(),
                partial: self.live(),
            })),
            Msg::Exited(_) => None,
            Msg::Event(Event::Text {
                utterance,
                phase,
                committed,
                tentative,
            }) if *utterance == self.utterance && active => {
                match phase {
                    VoicePhase::Live => {
                        self.committed.clone_from(committed);
                        self.tentative.clone_from(tentative);
                    }
                    VoicePhase::Final => self.heard = join(committed, tentative),
                    VoicePhase::Polished => self.polished = Some(join(committed, tentative)),
                }
                None
            }
            Msg::Event(Event::State {
                state,
                reason,
                message,
            }) if active => {
                self.state = Some(*state);
                match state {
                    VoiceState::Done if self.heard.trim().is_empty() => {
                        Some(self.end(Outcome::Nothing))
                    }
                    VoiceState::Done => {
                        let polished = self.polished.take().filter(|p| !p.trim().is_empty());
                        let heard = std::mem::take(&mut self.heard);
                        Some(self.end(Outcome::Ready { heard, polished }))
                    }
                    VoiceState::Cancelled if *reason == Some(tiro_engine::types::VoiceFailure::SilentMicrophone) => {
                        Some(self.end(Outcome::Failed {
                            message: failure_text(*reason, None),
                            partial: String::new(),
                        }))
                    }
                    VoiceState::Cancelled => Some(self.end(Outcome::Nothing)),
                    VoiceState::Failed => Some(self.end(Outcome::Failed {
                        message: failure_text(*reason, message.as_deref()),
                        partial: self.live(),
                    })),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn end(&mut self, outcome: Outcome) -> Outcome {
        self.phase = match (&outcome, self.sandbox) {
            (Outcome::Ready { .. }, false) => Phase::Review,
            _ => Phase::Idle,
        };
        outcome
    }
}

/// The changes dictated over a text under review, to step back and forth through: each holds
/// the text as it was before it. A new change after stepping back drops what was ahead.
#[derive(Debug, Default)]
pub struct Changes {
    back: Vec<String>,
    ahead: Vec<String>,
}

impl Changes {
    /// A change was made over `before`.
    pub fn made(&mut self, before: String) {
        self.back.push(before);
        self.ahead.clear();
    }

    /// The text before the last change, given the one shown now (`None`: nothing to undo).
    pub fn undo(&mut self, shown: String) -> Option<String> {
        let before = self.back.pop()?;
        self.ahead.push(shown);
        Some(before)
    }

    /// The text of the change undone last, given the one shown now (`None`: nothing to redo).
    pub fn redo(&mut self, shown: String) -> Option<String> {
        let after = self.ahead.pop()?;
        self.back.push(shown);
        Some(after)
    }

    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.ahead.is_empty()
    }

    /// A new text under review: its changes start from none.
    pub fn clear(&mut self) {
        self.back.clear();
        self.ahead.clear();
    }
}

fn join(a: &str, b: &str) -> String {
    match (a.trim().is_empty(), b.trim().is_empty()) {
        (true, _) => b.trim().to_string(),
        (_, true) => a.trim().to_string(),
        _ => format!("{} {}", a.trim(), b.trim()),
    }
}

/// The end of `text` that fits in about `max` characters, cut at a word.
pub fn tail(text: &str, max: usize) -> &str {
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let start = text
        .char_indices()
        .nth(count - max)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let rest = &text[start..];
    rest.find(' ').map(|i| &rest[i + 1..]).unwrap_or(rest)
}

fn failure_text(reason: Option<tiro_engine::types::VoiceFailure>, message: Option<&str>) -> String {
    use tiro_engine::types::VoiceFailure as F;
    match reason {
        Some(F::NoMicrophone) => tr("No hay micrófono.").into(),
        Some(F::SilentMicrophone) => tr("El micrófono no envía sonido: ¿está silenciado o es otro?").into(),
        Some(F::MicrophoneDenied) => {
            tr("El sistema no deja usar el micrófono: revisa la privacidad del micrófono.").into()
        }
        Some(F::ModelsMissing) => tr("Faltan los modelos: ábrelos en Tiro para descargarlos.").into(),
        Some(F::TooLong) => tr("La grabación pasó de 10 minutos.").into(),
        Some(F::WorkerCrashed) => tr("El motor de voz se detuvo.").into(),
        _ => message.unwrap_or(tr("Algo falló al dictar.")).to_string(),
    }
}
