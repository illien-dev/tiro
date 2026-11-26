//! The speech engines the pipeline drives, as traits, and fakes of them for tests.

use crate::improve::Ask;
use crate::types::VoiceFailure;
use std::time::Duration;

/// What a streaming engine has heard so far: `committed` will not change, `tentative` may.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveText {
    pub committed: String,
    pub tentative: String,
}

/// An engine failure, with the reason the owner is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
    pub failure: VoiceFailure,
    pub message: String,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.failure, self.message)
    }
}

impl std::error::Error for EngineError {}

/// The streaming model: live text while the owner speaks.
pub trait Streamer: Send {
    fn begin(&mut self) -> Result<(), EngineError>;
    fn feed(&mut self, block: &[f32]) -> Result<LiveText, EngineError>;
    fn finish(&mut self) -> Result<LiveText, EngineError>;
    /// The locale the speech was recognised as, such as `es-US`.
    fn language(&self) -> Option<String>;
}

/// An offline model: the final text of a whole utterance.
pub trait Transcriber: Send {
    fn run(&mut self, pcm: &[f32], language: Option<&str>) -> Result<String, EngineError>;
}

/// The language model that improves a text: it answers one question at a time, and what is
/// asked and what is done with the answer is [`crate::improve`]'s.
pub trait Polisher: Send {
    /// Answers `ask` within `timeout` and returns the whole answer. While it is written,
    /// `partial` is called with the answer so far, each time it grows; when it returns
    /// false, the answer stops there with an error.
    fn polish(
        &mut self,
        ask: &Ask,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError>;
}

#[cfg(any(test, feature = "testing"))]
pub use fakes::{FixedPolisher, FixedTranscriber, ScriptedStreamer};

#[cfg(any(test, feature = "testing"))]
mod fakes {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Returns the next entry per `feed`, repeating the last.
    pub struct ScriptedStreamer {
        script: Vec<LiveText>,
        next: usize,
        language: Option<String>,
    }

    impl ScriptedStreamer {
        pub fn new(script: Vec<LiveText>, language: Option<&str>) -> Self {
            Self {
                script,
                next: 0,
                language: language.map(str::to_string),
            }
        }
    }

    impl Streamer for ScriptedStreamer {
        fn begin(&mut self) -> Result<(), EngineError> {
            self.next = 0;
            Ok(())
        }

        fn feed(&mut self, _block: &[f32]) -> Result<LiveText, EngineError> {
            let at = self.next.min(self.script.len().saturating_sub(1));
            self.next += 1;
            Ok(self.script.get(at).cloned().unwrap_or_default())
        }

        fn finish(&mut self) -> Result<LiveText, EngineError> {
            let last = self.script.last().cloned().unwrap_or_default();
            Ok(LiveText {
                committed: format!("{}{}", last.committed, last.tentative),
                tentative: String::new(),
            })
        }

        fn language(&self) -> Option<String> {
            self.language.clone()
        }
    }

    /// Answers `text`, or `hinted`'s text when run in its language; records the language of
    /// each call.
    pub struct FixedTranscriber {
        text: String,
        hinted: Option<(String, String)>,
        languages: Arc<Mutex<Vec<Option<String>>>>,
    }

    impl FixedTranscriber {
        pub fn new(text: &str) -> Self {
            Self {
                text: text.to_string(),
                hinted: None,
                languages: Arc::default(),
            }
        }

        /// Answers `text` instead when run in `language`.
        pub fn hinted(mut self, language: &str, text: &str) -> Self {
            self.hinted = Some((language.to_string(), text.to_string()));
            self
        }

        /// The languages of the calls so far; stays valid after the transcriber is boxed.
        pub fn languages(&self) -> Arc<Mutex<Vec<Option<String>>>> {
            self.languages.clone()
        }
    }

    impl Transcriber for FixedTranscriber {
        fn run(&mut self, _pcm: &[f32], language: Option<&str>) -> Result<String, EngineError> {
            self.languages
                .lock()
                .unwrap()
                .push(language.map(str::to_string));
            match &self.hinted {
                Some((hint, text)) if language == Some(hint.as_str()) => Ok(text.clone()),
                _ => Ok(self.text.clone()),
            }
        }
    }

    /// Always answers `result`, after handing `partials` to the caller one by one; records
    /// each question.
    pub struct FixedPolisher {
        result: Result<String, EngineError>,
        partials: Vec<String>,
        calls: Arc<Mutex<Vec<Ask>>>,
    }

    impl FixedPolisher {
        pub fn new(result: Result<String, EngineError>) -> Self {
            Self {
                result,
                partials: Vec::new(),
                calls: Arc::default(),
            }
        }

        /// The answers so far it reports before its result.
        pub fn with_partials(mut self, partials: &[&str]) -> Self {
            self.partials = partials.iter().map(|p| p.to_string()).collect();
            self
        }

        /// The questions so far; stays valid after the polisher is boxed.
        pub fn calls(&self) -> Arc<Mutex<Vec<Ask>>> {
            self.calls.clone()
        }
    }

    impl Polisher for FixedPolisher {
        fn polish(
            &mut self,
            ask: &Ask,
            _timeout: Duration,
            partial: &mut dyn FnMut(&str) -> bool,
        ) -> Result<String, EngineError> {
            self.calls.lock().unwrap().push(ask.clone());
            for p in &self.partials {
                if !partial(p) {
                    return Err(EngineError {
                        failure: crate::types::VoiceFailure::Other,
                        message: "polish interrupted".into(),
                    });
                }
            }
            self.result.clone()
        }
    }
}
