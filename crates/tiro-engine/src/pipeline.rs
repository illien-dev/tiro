//! One dictation, start to end: live text from the streaming engine while the owner speaks, a
//! final pass over the audio, and an optional polish, sent once accepted.
//! The final pass is made in pieces of twenty seconds at most, on a thread of its own, each as
//! soon as it is whole: a stop waits for the last piece alone. Everything else runs in the
//! caller's thread; there is no timer, and the cap is counted in audio received.

use crate::audio::{BLOCK, RATE};
use crate::engine::{EngineError, Polisher, Streamer, Transcriber};
use crate::improve::{self, Lang};
use crate::polish;
use crate::wire::Event;
use crate::types::{VoiceFailure, VoicePhase, VoiceState};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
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

/// Changes `text` as `instruction` says, with `polisher` ([`polish::EDIT`]): the new text, or
/// `None` when the text stands (the model failed, was cut, or answered nothing usable). No
/// guard compares the answer with the text, since a change is what was asked for: the owner
/// sees it before it is used and can take it back.
pub fn edit_guarded(
    polisher: &mut dyn Polisher,
    text: &str,
    instruction: &str,
    interrupt: &AtomicBool,
    cut: &dyn Fn() -> bool,
) -> Option<String> {
    interrupt.store(false, Ordering::SeqCst);
    let message = polish::edit_message(text, instruction);
    let ask = improve::Ask {
        system: polish::EDIT.to_string(),
        turns: vec![(improve::Role::User, message)],
        max_tokens: polish::max_tokens(text) * 2 + polish::max_tokens(instruction),
        fixed: polish::EDIT.len(),
    };
    let mut partial = |_: &str| !cut();
    match polisher.polish(&ask, answer_timeout(ask.max_tokens), &mut partial) {
        Ok(answer) => {
            let answer = answer.trim();
            let answer = answer.strip_prefix("<texto>").unwrap_or(answer);
            let answer = answer.strip_suffix("</texto>").unwrap_or(answer).trim();
            // The model sometimes writes what was dictated in place of the text: that is no
            // change to it.
            let parrots = improve::words(answer) == improve::words(instruction);
            (!answer.is_empty() && answer != text.trim() && !parrots).then(|| answer.to_string())
        }
        Err(e) => {
            eprintln!("tiro-engine: no edit ({}); the text stands", e.message);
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

/// The samples at which an utterance is cut.
const MAX_SAMPLES: usize = MAX_UTTERANCE.as_secs() as usize * RATE as usize;

/// The RMS of a block of audio at or past which it may hold speech (about -40 dBFS): a quiet
/// room stays well under it, a voice at the microphone well over it. A dictation whose every
/// block stayed under it and whose streamer wrote nothing ends with nothing said, without a
/// final pass.
pub const SPEECH_RMS: f32 = 0.01;

/// A dictation whose every sample stayed under this (-80 dBFS) came from a microphone that
/// sends nothing: the quietest room still moves a live one more.
const DEAD_PEAK: f32 = 0.0001;

/// The longest piece of an utterance the final pass is given at once. Parakeet over a longer
/// stretch drifts into English and drops what was said: 38 to 55 % of the words wrong on
/// Spanish recordings of 100 to 180 s given whole, 27 to 34 % in pieces of 30 s, 7 to 9 % in
/// pieces of 20 s (`examples/asr_bench.rs`).
pub const PIECE_MAX: usize = 20 * RATE as usize;
/// The shortest live text whose language is trusted, in characters: the same floor as the
/// polish's language guard ([`improve::accept`]).
const NAMED_MIN_CHARS: usize = 20;
/// A piece ends at the quietest block of its last five seconds: most often a pause.
const PIECE_SEARCH: usize = 5 * RATE as usize;
/// The audio that must follow a piece before it is cut, so that a stop right after it does
/// not leave a last piece of a syllable.
const PIECE_TAIL: usize = 2 * RATE as usize;

/// The middle of the quietest block of `audio[from..to]`.
fn quietest(audio: &[f32], from: usize, to: usize) -> usize {
    let block = audio[from..to]
        .chunks(BLOCK)
        .enumerate()
        .map(|(i, block)| (i, block.iter().map(|v| v * v).sum::<f32>()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i);
    (from + block * BLOCK + BLOCK / 2).min(to)
}

/// Where the piece of `audio` that starts at `from` ends, once enough audio follows it.
fn piece_end(audio: &[f32], from: usize) -> Option<usize> {
    (audio.len() - from >= PIECE_MAX + PIECE_TAIL)
        .then(|| quietest(audio, from + PIECE_MAX - PIECE_SEARCH, from + PIECE_MAX))
}

/// Where the audio left from `from` is cut when the utterance has ended: nowhere when it is
/// a piece, else near its middle, where it is quietest.
fn last_cut(audio: &[f32], from: usize) -> Option<usize> {
    let left = audio.len() - from;
    let middle = from + left / 2;
    (left > PIECE_MAX).then(|| quietest(audio, middle - PIECE_SEARCH / 2, middle + PIECE_SEARCH / 2))
}

/// The texts of an utterance's pieces as one text.
fn joined(parts: Vec<String>) -> String {
    let parts: Vec<&str> = parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    parts.join(" ")
}

/// The text of a whole recording, piece by piece as a dictation's final pass makes it.
pub fn transcribe(model: &mut dyn Transcriber, audio: &[f32]) -> Result<String, EngineError> {
    let (mut from, mut parts) = (0, Vec::new());
    while let Some(end) = piece_end(audio, from).or_else(|| last_cut(audio, from)) {
        parts.push(model.run(&audio[from..end], None)?);
        from = end;
    }
    parts.push(model.run(&audio[from..], None)?);
    Ok(joined(parts))
}

/// The final pass's model on a thread of its own: it is given the pieces of an utterance as
/// they end and answers in that order. Pieces of an utterance that is no longer the current
/// one (cancelled, failed) are passed over.
struct FinalPass {
    jobs: Option<mpsc::Sender<(u64, Vec<f32>, Option<&'static str>)>>,
    done: mpsc::Receiver<(u64, Result<String, EngineError>)>,
    /// The utterance whose pieces count, as a number that never repeats.
    current: Arc<AtomicU64>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FinalPass {
    fn new(mut model: Box<dyn Transcriber>) -> Self {
        let (jobs, todo) = mpsc::channel::<(u64, Vec<f32>, Option<&'static str>)>();
        let (answers, done) = mpsc::channel();
        let current = Arc::new(AtomicU64::new(0));
        let now = current.clone();
        let thread = std::thread::spawn(move || {
            for (of, piece, language) in todo {
                if of != now.load(Ordering::SeqCst) {
                    continue;
                }
                if answers.send((of, model.run(&piece, language))).is_err() {
                    return;
                }
            }
        });
        Self {
            jobs: Some(jobs),
            done,
            current,
            thread: Some(thread),
        }
    }

    /// From now on the pieces of another utterance count.
    fn next_utterance(&self) {
        self.current.fetch_add(1, Ordering::SeqCst);
    }

    fn give(&self, piece: &[f32], language: Option<&'static str>) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send((self.current.load(Ordering::SeqCst), piece.to_vec(), language));
        }
    }

    /// The texts of the current utterance's `pieces`, in order; waits for those not made yet.
    fn take(&self, pieces: usize) -> Result<Vec<String>, EngineError> {
        let current = self.current.load(Ordering::SeqCst);
        let mut parts = Vec::new();
        while parts.len() < pieces {
            match self.done.recv() {
                Ok((of, text)) if of == current => parts.push(text?),
                Ok(_) => {}
                Err(_) => {
                    return Err(EngineError {
                        failure: VoiceFailure::Other,
                        message: "the final pass ended".into(),
                    })
                }
            }
        }
        Ok(parts)
    }
}

impl Drop for FinalPass {
    fn drop(&mut self) {
        // No more pieces: the thread ends after the one it is at.
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Engines {
    pub streamer: Box<dyn Streamer>,
    pub parakeet: Box<dyn Transcriber>,
    pub nemotron: Box<dyn Transcriber>,
    pub polisher: Option<Box<dyn Polisher>>,
}

pub struct Pipeline {
    streamer: Box<dyn Streamer>,
    final_pass: FinalPass,
    nemotron: Box<dyn Transcriber>,
    polisher: Option<Box<dyn Polisher>>,
    /// Where the piece of the audio not yet given to the final pass starts.
    cut: usize,
    /// How many pieces of this utterance the final pass was given.
    given: usize,
    /// A piece was not given, since the streamer heard a language that is not Parakeet's.
    skipped: bool,
    /// The final model writes better when it is named the language ([`Self::name_language`]).
    name_language: bool,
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
    /// Where an utterance's audio is kept while its final pass runs.
    keep: Option<std::path::PathBuf>,
    /// A final text and its terms, while the polisher it is to be polished with starts.
    waiting: Option<(String, Vec<String>)>,
}

impl Pipeline {
    pub fn new(engines: Engines, sink: Box<dyn FnMut(Event) + Send>) -> Self {
        Self {
            streamer: engines.streamer,
            final_pass: FinalPass::new(engines.parakeet),
            nemotron: engines.nemotron,
            polisher: engines.polisher,
            cut: 0,
            given: 0,
            skipped: false,
            name_language: false,
            sink,
            active: false,
            utterance: 0,
            pool: Vec::new(),
            audio: Vec::new(),
            last_live: Default::default(),
            heard: false,
            interrupt: Arc::default(),
            format: true,
            keep: None,
            waiting: None,
        }
    }

    /// Keeps each utterance's audio at `path` from its stop until its text is made, so that
    /// a final pass that fails, or a process that dies in it, loses no dictation: the file
    /// stays, to be transcribed again (`tiro-engine --transcribe`).
    pub fn keep_audio(&mut self, path: std::path::PathBuf) {
        self.keep = Some(path);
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
        if let Some(path) = &self.keep {
            let _ = std::fs::remove_file(path);
        }
        self.utterance = utterance;
        self.pool = terms;
        if let Err(e) = self.streamer.begin() {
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
        match self.streamer.feed(block) {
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
        if let Some(end) = piece_end(&self.audio, self.cut) {
            self.give(end);
        }
        if self.audio.len() >= MAX_SAMPLES {
            self.finish(true, false);
        }
    }

    /// Whether the final pass is Parakeet's: the streamer heard one of its languages, or
    /// none yet.
    fn european(&self) -> bool {
        self.streamer
            .language()
            .is_none_or(|l| PARAKEET_LANGUAGES.contains(&locale_prefix(&l).as_str()))
    }

    /// Whether the final model is named the language of what it is given. Parakeet is not:
    /// it finds the language alone and a name changes nothing. Cohere Transcribe, the final
    /// model of the quality level, is: 3.6 % of the words wrong in Spanish against 4.2 %.
    pub fn name_language(&mut self, on: bool) {
        self.name_language = on;
    }

    /// The language to name: the streamer's, when it is Spanish or English and the words of
    /// its live text, long enough to tell, read as that language too. A language named wrong
    /// is worse than none, so anything else names none.
    fn named(&self) -> Option<&'static str> {
        if !self.name_language {
            return None;
        }
        let (lang, code) = match locale_prefix(&self.streamer.language()?).as_str() {
            "es" => (Lang::Es, "es"),
            "en" => (Lang::En, "en"),
            _ => return None,
        };
        let live = format!("{}{}", self.last_live.0, self.last_live.1);
        (live.trim().chars().count() >= NAMED_MIN_CHARS && improve::lang_of(&live) == lang)
            .then_some(code)
    }

    /// Gives the audio from the last cut to `end` to the final pass, when it is Parakeet's.
    fn give(&mut self, end: usize) {
        if !self.skipped && self.european() {
            self.final_pass.give(&self.audio[self.cut..end], self.named());
            self.given += 1;
        } else {
            self.skipped = true;
        }
        self.cut = end;
    }

    /// Ends the utterance: final pass, polish, done.
    pub fn stop(&mut self) {
        if self.active {
            self.finish(false, false);
        }
    }

    /// Ends the utterance while its polisher is still starting: the final pass runs now,
    /// since it needs the speech models alone, and its text waits for
    /// [`polisher_ready`](Self::polisher_ready).
    pub fn stop_awaiting_polisher(&mut self) {
        if self.active {
            self.finish(false, true);
        }
    }

    /// The polisher's start has ended: the text that waited for it is polished, when the
    /// polisher is in place ([`set_polisher`](Self::set_polisher)), and the dictation is done.
    pub fn polisher_ready(&mut self) {
        let Some((text, pool)) = self.waiting.take() else {
            return;
        };
        if self.polisher.is_some() {
            self.polish(&text, &pool);
        }
        self.state(VoiceState::Done);
    }

    /// Throws the utterance away.
    pub fn cancel(&mut self) {
        if self.active || self.waiting.is_some() {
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
        std::mem::replace(&mut self.polisher, polisher)
    }

    fn finish(&mut self, capped: bool, await_polisher: bool) {
        if !self.heard {
            let dead = !self.audio.is_empty() && self.audio.iter().all(|v| v.abs() < DEAD_PEAK);
            self.reset();
            self.nothing_said(if dead { VoiceFailure::SilentMicrophone } else { VoiceFailure::NoSpeech });
            return;
        }
        self.active = false;
        self.state(VoiceState::Transcribing);
        if let Some(path) = &self.keep {
            if let Err(e) = crate::audio::write_wav(path, &self.audio) {
                eprintln!("tiro-engine: the audio was not kept: {e}");
            }
        }
        let text = match self.final_pass() {
            Ok(text) => {
                if let Some(path) = &self.keep {
                    let _ = std::fs::remove_file(path);
                }
                text
            }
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
            self.nothing_said(VoiceFailure::NoSpeech);
            return;
        }
        self.text(VoicePhase::Final, text.clone(), String::new());
        if await_polisher {
            self.state(VoiceState::Polishing);
            self.waiting = Some((text, pool));
            return;
        }
        if self.polisher.is_some() {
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
        let Some(polisher) = self.polisher.as_mut() else {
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
        self.streamer.finish()?;
        if !self.european() {
            let language = self.streamer.language();
            return self.nemotron.run(&self.audio, language.as_deref());
        }
        // Parakeet detects the language itself, and naming one to it changes nothing: on 24
        // recordings in Spanish and English, its text with "es" or "en" named was the text
        // without (`examples/asr_bench.rs`). So each piece runs once.
        if self.skipped {
            // The streamer took the language for another one while pieces ended: all of
            // them are made now.
            self.final_pass.next_utterance();
            (self.cut, self.given, self.skipped) = (0, 0, false);
        }
        while let Some(end) = piece_end(&self.audio, self.cut).or_else(|| last_cut(&self.audio, self.cut)) {
            self.give(end);
        }
        self.give(self.audio.len());
        self.final_pass.take(self.given).map(joined)
    }

    /// Frees the audio and forgets the utterance's live state.
    fn reset(&mut self) {
        self.active = false;
        self.audio = Vec::new();
        self.pool = Vec::new();
        self.last_live = Default::default();
        self.heard = false;
        self.waiting = None;
        self.final_pass.next_utterance();
        (self.cut, self.given, self.skipped) = (0, 0, false);
    }

    /// Ends the dictation as cancelled with nothing said, for `reason`.
    fn nothing_said(&mut self, reason: VoiceFailure) {
        (self.sink)(Event::State {
            state: VoiceState::Cancelled,
            reason: Some(reason),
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
