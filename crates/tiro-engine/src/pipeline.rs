//! One dictation, start to end: live text from the streaming engine while the owner speaks, a
//! final pass over the whole audio on stop, and an optional polish, sent
//! once accepted.
//! The pipeline owns no thread and no timer: its methods run in the caller's thread, and the cap
//! is counted in audio received.

use crate::audio::{BLOCK, RATE};
use crate::engine::{EngineError, Polisher, Streamer, Transcriber};
use crate::improve::{self, Lang};
use crate::polish;
use crate::wire::Event;
use crate::types::{VoiceFailure, VoicePhase, VoiceState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The languages Parakeet transcribes (ISO 639-1 prefixes of the streamer's locale).
pub const PARAKEET_LANGUAGES: [&str; 25] = [
    "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt",
    "pl", "pt", "ro", "ru", "sk", "sl", "es", "sv", "uk",
];

/// The longest utterance, in audio received.
pub const MAX_UTTERANCE: Duration = Duration::from_secs(600);

/// How long the polisher has to answer before the final text is kept as it is: a base for
/// loading the prompt, and time for every token it may write at a slow CPU's pace, capped.
const POLISH_BASE: Duration = Duration::from_secs(4);
const POLISH_PER_TOKEN: Duration = Duration::from_millis(100);
const POLISH_CAP: Duration = Duration::from_secs(60);

/// The longest the whole improvement of one text may take: every piece asked twice.
const POLISH_TOTAL_CAP: Duration = Duration::from_secs(300);

/// The polisher's time for one answer of at most `max_tokens`.
pub fn answer_timeout(max_tokens: u32) -> Duration {
    (POLISH_BASE + POLISH_PER_TOKEN * max_tokens).min(POLISH_CAP)
}

/// The polisher's time for `text`: that of each of its pieces, twice, since a piece is
/// asked again when its answer lost a constraint.
pub fn polish_timeout(text: &str) -> Duration {
    improve::pieces(text)
        .iter()
        .map(|piece| answer_timeout(polish::max_tokens(piece)) * 2)
        .sum::<Duration>()
        .min(POLISH_TOTAL_CAP)
}

/// How long whoever asked for a polish waits for it (the service's `voice_polish`): the
/// polisher's time for `text`, and room for the polish server's start (up to 30 s). A
/// text said elsewhere that waited longer than this in the worker is answered without a
/// polish: nobody reads it any more.
pub fn polish_wait(text: &str) -> Duration {
    polish_timeout(text) + POLISH_WAIT_ROOM
}

const POLISH_WAIT_ROOM: Duration = Duration::from_secs(40);

/// Improves `text` with `polisher` ([`improve::improve`]): shown the terms of `pool` that
/// sound like what was said, with the owner's `name=heard as` entries replaced first.
/// Gives the text when the model was asked and at least one of its answers was accepted;
/// `None` when the text stands (too short to ask, every answer refused, the model failed
/// or was too slow, or `cut` true while it wrote). `typed` is a text written by hand.
/// `interrupt` is cleared first: the caller knows that what raised it before is handled. A
/// dictation's final text and a text from elsewhere (`Command::Polish`) go through this
/// one path.
pub fn polish_guarded(
    polisher: &mut dyn Polisher,
    text: &str,
    pool: &[String],
    typed: bool,
    format: bool,
    interrupt: &AtomicBool,
    cut: &dyn Fn() -> bool,
) -> Option<String> {
    let (terms, heard) = improve::split_pool(pool);
    interrupt.store(false, Ordering::SeqCst);
    let mut partial = |_: &str| !cut();
    let mut ask =
        |ask: &improve::Ask| polisher.polish(ask, answer_timeout(ask.max_tokens), &mut partial);
    match improve::improve(text, &terms, &heard, typed, format, &mut ask) {
        Ok(done) => {
            // Counts only: what was said stays out of the log.
            if !done.refused.is_empty() || !done.vetoed.is_empty() || done.repaired {
                eprintln!(
                    "tiro-engine: improved {} chars asking {} times; refused {:?}, {} substitutions undone, repaired {}",
                    text.chars().count(),
                    done.asked,
                    done.refused,
                    done.vetoed.len(),
                    done.repaired
                );
            }
            let stands = done.asked == 0 || done.refused.len() == done.pieces;
            (!stands || done.text != text).then_some(done.text)
        }
        Err(e) => {
            eprintln!("tiro-engine: no polish ({}); the text stands", e.message);
            None
        }
    }
}

/// The language part of a locale such as `es-US`, in lowercase.
fn locale_prefix(locale: &str) -> String {
    locale
        .split(['-', '_'])
        .next()
        .unwrap_or(locale)
        .to_ascii_lowercase()
}

fn lang_code(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "es",
        Lang::En => "en",
    }
}

/// The shortest live text whose language is trusted, in characters: the same floor as the
/// polish's language guard ([`improve::accept`]).
const RERUN_MIN_CHARS: usize = 20;

/// The language to run Parakeet's final pass again in, when its `detected` text (no hint)
/// is in another language than the streamer heard: the streamer's `locale` says Spanish or
/// English, and its `live` text, long enough, reads as that language too. `None` keeps the
/// detected text: the two agree, the live text is short, the streamer's locale and its own
/// words disagree, or the language is one the check cannot tell (neither Spanish nor
/// English).
pub fn rerun_language(locale: Option<&str>, live: &str, detected: &str) -> Option<Lang> {
    let lang = match locale_prefix(locale?).as_str() {
        "es" => Lang::Es,
        "en" => Lang::En,
        _ => return None,
    };
    let long = live.trim().chars().count() >= RERUN_MIN_CHARS;
    (long && improve::lang_of(live) == lang && improve::lang_of(detected) != lang).then_some(lang)
}

/// The samples at which an utterance is cut.
const MAX_SAMPLES: usize = MAX_UTTERANCE.as_secs() as usize * RATE as usize;

/// The RMS of a block of audio at or past which it may hold speech (about -40 dBFS): a quiet
/// room stays well under it, a voice at the microphone well over it. A dictation whose every
/// block stayed under it and whose streamer wrote nothing ends with nothing said, without a
/// final pass.
pub const SPEECH_RMS: f32 = 0.01;

pub struct Engines {
    pub streamer: Box<dyn Streamer>,
    pub parakeet: Box<dyn Transcriber>,
    pub nemotron: Box<dyn Transcriber>,
    pub polisher: Option<Box<dyn Polisher>>,
}

pub struct Pipeline {
    engines: Engines,
    sink: Box<dyn FnMut(Event) + Send>,
    active: bool,
    utterance: u64,
    pool: Vec<String>,
    audio: Vec<f32>,
    last_live: (String, String),
    /// The streamer wrote some text, or a block was loud enough to hold speech.
    heard: bool,
    interrupt: Arc<AtomicBool>,
    /// The polish may write lists and paragraphs.
    format: bool,
}

impl Pipeline {
    pub fn new(engines: Engines, sink: Box<dyn FnMut(Event) + Send>) -> Self {
        Self {
            engines,
            sink,
            active: false,
            utterance: 0,
            pool: Vec::new(),
            audio: Vec::new(),
            last_live: Default::default(),
            heard: false,
            interrupt: Arc::default(),
            format: true,
        }
    }

    /// The flag that, once raised while a polish is written, stops it and keeps the final
    /// text: the worker's stdin reader raises it for a command that arrives meanwhile (a
    /// second stop, a cancel). It is lowered as each polish begins.
    pub fn set_interrupt(&mut self, interrupt: Arc<AtomicBool>) {
        self.interrupt = interrupt;
    }

    /// Begins an utterance; `terms` is the project's whole pool of terms. A utterance still
    /// running is dropped without a word.
    pub fn start(&mut self, utterance: u64, terms: Vec<String>) {
        self.reset();
        self.utterance = utterance;
        self.pool = terms;
        if let Err(e) = self.engines.streamer.begin() {
            self.fail(e);
            return;
        }
        self.active = true;
        self.state(VoiceState::Listening);
    }

    /// Takes one block of audio while listening; anything else is ignored.
    pub fn audio(&mut self, block: &[f32]) {
        if !self.active {
            return;
        }
        self.audio.extend_from_slice(block);
        if !self.heard && rms(block) >= SPEECH_RMS {
            self.heard = true;
        }
        match self.engines.streamer.feed(block) {
            Ok(live) => {
                let now = (live.committed, live.tentative);
                if now != self.last_live {
                    if !now.0.trim().is_empty() || !now.1.trim().is_empty() {
                        self.heard = true;
                    }
                    self.text(VoicePhase::Live, now.0.clone(), now.1.clone());
                    self.last_live = now;
                }
            }
            Err(e) => {
                self.fail(e);
                return;
            }
        }
        if self.audio.len() >= MAX_SAMPLES {
            self.finish(true);
        }
    }

    /// Ends the utterance: final pass, polish, done.
    pub fn stop(&mut self) {
        if self.active {
            self.finish(false);
        }
    }

    /// Throws the utterance away.
    pub fn cancel(&mut self) {
        if self.active {
            self.reset();
            self.state(VoiceState::Cancelled);
        }
    }

    /// Ends a listening utterance with `e`, for a failure outside the engines (the microphone
    /// lost). Anything else is left alone.
    pub fn abort(&mut self, e: EngineError) {
        if self.active {
            self.fail(e);
        }
    }

    pub fn listening(&self) -> bool {
        self.active
    }

    /// Whether the next polish may write lists and paragraphs.
    pub fn set_format(&mut self, format: bool) {
        self.format = format;
    }

    /// Puts `polisher` in place for the next final pass and returns the one there was.
    pub fn set_polisher(
        &mut self,
        polisher: Option<Box<dyn Polisher>>,
    ) -> Option<Box<dyn Polisher>> {
        std::mem::replace(&mut self.engines.polisher, polisher)
    }

    fn finish(&mut self, capped: bool) {
        if !self.heard {
            self.reset();
            self.no_speech();
            return;
        }
        self.active = false;
        self.state(VoiceState::Transcribing);
        let text = match self.final_pass() {
            Ok(text) => text,
            Err(mut e) => {
                if capped {
                    e.failure = VoiceFailure::TooLong;
                }
                self.fail(e);
                return;
            }
        };
        let pool = std::mem::take(&mut self.pool);
        self.reset();
        if !text.chars().any(char::is_alphanumeric) {
            self.no_speech();
            return;
        }
        self.text(VoicePhase::Final, text.clone(), String::new());
        if self.engines.polisher.is_some() {
            self.state(VoiceState::Polishing);
            self.polish(&text, &pool);
        }
        self.state(VoiceState::Done);
    }

    /// Polishes `text` and settles on the answer when the guards accept it. Nothing is shown
    /// while it is written: the client draws the final text as busy until the answer is
    /// accepted (sent once, whole) or the final text stands (refused, failed, too slow,
    /// interrupted). The answer is still read as it streams, so that an interrupt ends it.
    fn polish(&mut self, text: &str, pool: &[String]) {
        let interrupt = self.interrupt.clone();
        let Some(polisher) = self.engines.polisher.as_mut() else {
            return;
        };
        let cut = || interrupt.load(Ordering::SeqCst);
        if let Some(accepted) =
            polish_guarded(polisher.as_mut(), text, pool, false, self.format, &interrupt, &cut)
        {
            self.text(VoicePhase::Polished, accepted, String::new());
        }
    }

    fn final_pass(&mut self) -> Result<String, EngineError> {
        let live = self.engines.streamer.finish()?;
        let live = format!("{}{}", live.committed, live.tentative);
        let language = self.engines.streamer.language();
        let european = language
            .as_deref()
            .is_none_or(|l| PARAKEET_LANGUAGES.contains(&locale_prefix(l).as_str()));
        if !european {
            return self.engines.nemotron.run(&self.audio, language.as_deref());
        }
        // Parakeet detects the language itself, since a misheard locale named to it would
        // hurt more than help (`validations/voice`). But it sometimes hears Spanish mixed with
        // technical English as English and writes a word-for-word translation: when its text
        // disagrees with the streamer's, it runs once more in the streamer's language.
        let detected = self.engines.parakeet.run(&self.audio, None)?;
        let Some(lang) = rerun_language(language.as_deref(), &live, &detected) else {
            return Ok(detected);
        };
        let hinted = self
            .engines
            .parakeet
            .run(&self.audio, Some(lang_code(lang)))?;
        let kept = improve::lang_of(&hinted) == lang;
        // Languages only: what was said stays out of the log.
        eprintln!(
            "tiro-engine: the final pass disagreed with the live text's language; ran again in {}, {}",
            lang_code(lang),
            if kept { "kept" } else { "discarded" }
        );
        Ok(if kept { hinted } else { detected })
    }

    /// Frees the audio and forgets the utterance's live state.
    fn reset(&mut self) {
        self.active = false;
        self.audio = Vec::new();
        self.pool = Vec::new();
        self.last_live = Default::default();
        self.heard = false;
    }

    /// Ends the dictation as cancelled with nothing said.
    fn no_speech(&mut self) {
        (self.sink)(Event::State {
            state: VoiceState::Cancelled,
            reason: Some(VoiceFailure::NoSpeech),
            message: None,
        });
    }

    fn fail(&mut self, e: EngineError) {
        self.reset();
        (self.sink)(Event::State {
            state: VoiceState::Failed,
            reason: Some(e.failure),
            message: Some(e.message),
        });
    }

    fn state(&mut self, state: VoiceState) {
        (self.sink)(Event::State {
            state,
            reason: None,
            message: None,
        });
    }

    fn text(&mut self, phase: VoicePhase, committed: String, tentative: String) {
        (self.sink)(Event::Text {
            utterance: self.utterance,
            phase,
            committed,
            tentative,
        });
    }
}

/// The root mean square of `block`; 0 for none.
fn rms(block: &[f32]) -> f32 {
    if block.is_empty() {
        return 0.0;
    }
    (block.iter().map(|v| v * v).sum::<f32>() / block.len() as f32).sqrt()
}

const _: () = assert!(MAX_SAMPLES.is_multiple_of(BLOCK));
