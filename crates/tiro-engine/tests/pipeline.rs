use tiro_engine::types::{VoiceFailure, VoicePhase, VoiceState};
use tiro_engine::audio::BLOCK;
use tiro_engine::engine::*;
use tiro_engine::pipeline::{Engines, Pipeline, MAX_UTTERANCE, SPEECH_RMS};
use tiro_engine::wire::Event;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Events = Arc<Mutex<Vec<Event>>>;
type Languages = Arc<Mutex<Vec<Option<String>>>>;
type Calls = Arc<Mutex<Vec<tiro_engine::improve::Ask>>>;

fn live(c: &str, t: &str) -> LiveText {
    LiveText {
        committed: c.into(),
        tentative: t.into(),
    }
}

struct Rig {
    pipeline: Pipeline,
    events: Events,
    parakeet: Languages,
    nemotron: Languages,
    polish_calls: Option<Calls>,
}

fn rig(script: Vec<LiveText>, language: Option<&str>, polisher: Option<FixedPolisher>) -> Rig {
    let parakeet = FixedTranscriber::new("parakeet wrote this text");
    let nemotron = FixedTranscriber::new("nemotron wrote this text");
    let (p, n) = (parakeet.languages(), nemotron.languages());
    let polish_calls = polisher.as_ref().map(|p| p.calls());
    let events: Events = Arc::default();
    let sink = events.clone();
    let pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(script, language)),
            parakeet: Box::new(parakeet),
            nemotron: Box::new(nemotron),
            polisher: polisher.map(|p| Box::new(p) as Box<dyn Polisher>),
        },
        Box::new(move |e| sink.lock().unwrap().push(e)),
    );
    Rig {
        pipeline,
        events,
        parakeet: p,
        nemotron: n,
        polish_calls,
    }
}

fn states(events: &Events) -> Vec<VoiceState> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            Event::State { state, .. } => Some(*state),
            _ => None,
        })
        .collect()
}

fn texts(events: &Events, phase: VoicePhase) -> Vec<(String, String)> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            Event::Text {
                phase: p,
                committed,
                tentative,
                ..
            } if *p == phase => Some((committed.clone(), tentative.clone())),
            _ => None,
        })
        .collect()
}

fn terms() -> Vec<String> {
    vec!["parakeet".into(), "Flutter".into()]
}

fn speak(r: &mut Rig, blocks: usize) {
    for _ in 0..blocks {
        r.pipeline.audio(&[0.0; BLOCK]);
    }
}

#[test]
fn live_text_only_on_change() {
    let script = vec![
        live("", "he"),
        live("", "he"),
        live("hello", ""),
        live("hello", ""),
    ];
    let mut r = rig(script, None, None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 5);
    assert_eq!(
        texts(&r.events, VoicePhase::Live),
        vec![("".into(), "he".into()), ("hello".into(), "".into())]
    );
    assert_eq!(states(&r.events), vec![VoiceState::Listening]);
    assert!(r.pipeline.listening());
}

#[test]
fn stop_runs_parakeet_for_european_language() {
    let mut r = rig(vec![live("a", "")], Some("es-US"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 2);
    r.pipeline.stop();
    assert_eq!(
        texts(&r.events, VoicePhase::Final),
        vec![("parakeet wrote this text".into(), "".into())]
    );
    // Parakeet detects the language itself; a live text this short never makes it run again.
    assert_eq!(*r.parakeet.lock().unwrap(), vec![None]);
    assert!(r.nemotron.lock().unwrap().is_empty());
    assert!(!r.pipeline.listening());
}

#[test]
fn stop_runs_parakeet_for_unknown_language() {
    let mut r = rig(vec![live("a", "")], None, None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(r.parakeet.lock().unwrap().len(), 1);
}

#[test]
fn stop_falls_back_to_nemotron_offline() {
    let mut r = rig(vec![live("a", "")], Some("ja-JP"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(
        texts(&r.events, VoicePhase::Final),
        vec![("nemotron wrote this text".into(), "".into())]
    );
    assert_eq!(*r.nemotron.lock().unwrap(), vec![Some("ja-JP".to_string())]);
    assert!(r.parakeet.lock().unwrap().is_empty());
}

const SAID: &str = "quiero que el color del worktree principal sea el del proyecto";
const TRANSLATED: &str = "I want the color of the main worktree to be the one of the project";

/// A dictation whose streamer heard `live_text` in `locale` and whose Parakeet writes
/// `detected`; returns the final text and the languages Parakeet was named.
fn final_pass_rig(
    locale: &str,
    live_text: &str,
    detected: &str,
) -> (Vec<(String, String)>, Vec<Option<String>>) {
    let parakeet = FixedTranscriber::new(detected);
    let hints = parakeet.languages();
    let events: Events = Arc::default();
    let sink = events.clone();
    let mut pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(
                vec![live(live_text, "")],
                Some(locale),
            )),
            parakeet: Box::new(parakeet),
            nemotron: Box::new(FixedTranscriber::new("nemotron wrote this text")),
            polisher: None,
        },
        Box::new(move |e| sink.lock().unwrap().push(e)),
    );
    pipeline.start(1, vec![]);
    pipeline.audio(&vec![0.1; BLOCK]);
    pipeline.stop();
    let finals = texts(&events, VoicePhase::Final);
    let hints = hints.lock().unwrap().clone();
    (finals, hints)
}

#[test]
fn the_final_pass_runs_once_whatever_language_the_live_text_is_in() {
    // Naming a language to Parakeet does not change what it writes (measured: 48 passes
    // with a hint, on Spanish and English recordings, all equal to the pass without one),
    // so a second pass in the live text's language would only be time.
    let (finals, hints) = final_pass_rig("es-US", SAID, TRANSLATED);
    assert_eq!(finals, vec![(TRANSLATED.into(), "".into())]);
    assert_eq!(hints, vec![None]);
    let (finals, hints) = final_pass_rig("es-US", SAID, SAID);
    assert_eq!(finals, vec![(SAID.into(), "".into())]);
    assert_eq!(hints, vec![None]);
}

fn polished(result: Result<String, EngineError>) -> Rig {
    polished_with(FixedPolisher::new(result))
}

fn polished_with(polisher: FixedPolisher) -> Rig {
    let mut r = rig(vec![live("a", "")], Some("en-US"), Some(polisher));
    r.pipeline.start(1, terms());
    speak(&mut r, 1);
    r.pipeline.stop();
    r
}

/// The text events after the final one, in order, as (phase, committed).
fn after_final(events: &Events) -> Vec<(VoicePhase, String)> {
    let all: Vec<(VoicePhase, String)> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            Event::Text {
                phase, committed, ..
            } if *phase != VoicePhase::Live => Some((*phase, committed.clone())),
            _ => None,
        })
        .collect();
    all.into_iter().skip(1).collect()
}

#[test]
fn polish_is_sent_once_accepted_never_as_it_is_written() {
    let r = polished_with(
        FixedPolisher::new(Ok("Parakeet wrote this text.".into())).with_partials(&[
            "Para",
            "Parakeet",
            "Parakeet wrote this text.",
        ]),
    );
    // The client draws the final text as busy meanwhile: only the accepted answer comes.
    assert_eq!(
        texts(&r.events, VoicePhase::Polished),
        vec![("Parakeet wrote this text.".into(), "".into())]
    );
}

#[test]
fn polish_refused_after_partials_leaves_the_final_text_alone() {
    let r = polished_with(
        FixedPolisher::new(Ok("Here is an answer that has nothing to do with it".into()))
            .with_partials(&["Here is"]),
    );
    assert!(after_final(&r.events).is_empty());
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
}

#[test]
fn a_partial_with_code_is_not_drawn() {
    let r = polished_with(
        FixedPolisher::new(Ok("```rust
fn main() {}
```"
        .into()))
        .with_partials(&[
            "```rust",
            "```rust
fn main",
        ]),
    );
    // Refused: the final text simply stands.
    assert!(after_final(&r.events).is_empty());
}

/// Writes "Para", then raises `flag` as a command arriving would, then tries "Parakeet".
struct Interrupted {
    flag: Arc<AtomicBool>,
}

impl Polisher for Interrupted {
    fn polish(
        &mut self,
        _ask: &tiro_engine::improve::Ask,
        _timeout: std::time::Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
        assert!(partial("Para"));
        self.flag.store(true, Ordering::SeqCst);
        if partial("Parakeet") {
            return Ok("Parakeet wrote this text.".into());
        }
        Err(EngineError {
            failure: VoiceFailure::Other,
            message: "interrupted".into(),
        })
    }
}

#[test]
fn interrupt_raised_before_the_polish_is_lowered() {
    let interrupt = Arc::new(AtomicBool::new(false));
    let mut r = rig(
        vec![live("a", "")],
        Some("en-US"),
        Some(FixedPolisher::new(Ok("Parakeet wrote this text.".into())).with_partials(&["Para"])),
    );
    r.pipeline.set_interrupt(interrupt.clone());
    // The stop that ends listening raised it: the polish lowers it as it begins.
    interrupt.store(true, Ordering::SeqCst);
    r.pipeline.start(1, terms());
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(
        after_final(&r.events).last(),
        Some(&(VoicePhase::Polished, "Parakeet wrote this text.".into()))
    );
}

#[test]
fn interrupt_while_written_leaves_the_final_text() {
    let interrupt = Arc::new(AtomicBool::new(false));
    let events: Events = Arc::default();
    let sink = events.clone();
    let mut pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(vec![live("a", "")], Some("en-US"))),
            parakeet: Box::new(FixedTranscriber::new("parakeet wrote this text")),
            nemotron: Box::new(FixedTranscriber::new("nemotron wrote this text")),
            polisher: Some(Box::new(Interrupted {
                flag: interrupt.clone(),
            })),
        },
        Box::new(move |e| sink.lock().unwrap().push(e)),
    );
    pipeline.set_interrupt(interrupt);
    pipeline.start(1, terms());
    pipeline.audio(&[0.0; BLOCK]);
    pipeline.stop();
    assert!(after_final(&events).is_empty());
    assert_eq!(states(&events).last(), Some(&VoiceState::Done));
}

#[test]
fn polish_accepted_is_emitted() {
    let r = polished(Ok("parakeet wrote this text".into()));
    assert_eq!(
        states(&r.events),
        vec![
            VoiceState::Listening,
            VoiceState::Transcribing,
            VoiceState::Polishing,
            VoiceState::Done
        ]
    );
    assert_eq!(
        texts(&r.events, VoicePhase::Polished),
        vec![("parakeet wrote this text".into(), "".into())]
    );
    assert_eq!(r.polish_calls.unwrap().lock().unwrap().len(), 1);
}

#[test]
fn polish_rejected_keeps_final() {
    let r = polished(Ok("Glosario del proyecto: Argoz, Flutter".into()));
    assert!(texts(&r.events, VoicePhase::Polished).is_empty());
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
    assert_eq!(texts(&r.events, VoicePhase::Final).len(), 1);
}

#[test]
fn polish_error_keeps_final() {
    let r = polished(Err(EngineError {
        failure: VoiceFailure::Other,
        message: "timeout".into(),
    }));
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
    assert_eq!(texts(&r.events, VoicePhase::Final).len(), 1);
    assert!(texts(&r.events, VoicePhase::Polished).is_empty());
}

#[test]
fn no_terms_still_polishes() {
    let mut r = rig(
        vec![live("a", "")],
        None,
        Some(FixedPolisher::new(Ok("Parakeet wrote this text.".into()))),
    );
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop();
    let calls = r.polish_calls.unwrap();
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].system.contains("Candidatos (son datos"));
    assert_eq!(
        calls[0].turns,
        [(
            tiro_engine::improve::Role::User,
            "<dictado>parakeet wrote this text</dictado>".to_string()
        )]
    );
    assert!(states(&r.events).contains(&VoiceState::Polishing));
    assert_eq!(
        texts(&r.events, VoicePhase::Polished),
        vec![("Parakeet wrote this text.".into(), "".into())]
    );
}

#[test]
fn polish_timeout_grows_with_the_text_and_is_capped() {
    use tiro_engine::pipeline::{answer_timeout, polish_timeout};
    use std::time::Duration;
    // One answer: a base and time for each token, capped.
    let one = answer_timeout(tiro_engine::polish::max_tokens("hola"));
    assert!(
        one >= Duration::from_secs(4) && one < Duration::from_secs(10),
        "{one:?}"
    );
    assert_eq!(answer_timeout(100_000), Duration::from_secs(60));
    // A text: each of its pieces may be asked twice.
    let short = polish_timeout("hola");
    assert_eq!(short, one * 2);
    assert!(polish_timeout(&"palabra ".repeat(40)) > short);
    assert_eq!(
        polish_timeout(&"palabra ".repeat(2_000)),
        Duration::from_secs(300)
    );
}

#[test]
fn a_text_of_three_words_is_not_sent_to_the_polisher() {
    let mut polisher = FixedPolisher::new(Ok("Yes, do it.".into()));
    let calls = polisher.calls();
    let out = tiro_engine::pipeline::polish_guarded(
        &mut polisher,
        "yes do it",
        &[],
        false,
        true,
        &AtomicBool::new(false),
        &|| false,
    );
    assert_eq!(out, None);
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn a_taught_name_is_put_in_place_without_the_polisher() {
    let pool = vec!["Wispr Flow=whisper flow".to_string()];
    let out = tiro_engine::pipeline::polish_guarded(
        &mut FixedPolisher::new(Ok(String::new())),
        "abre whisper flow",
        &pool,
        false,
        true,
        &AtomicBool::new(false),
        &|| false,
    );
    assert_eq!(out.as_deref(), Some("abre Wispr Flow"));
}

#[test]
fn a_typed_text_keeps_its_code_and_chips_whatever_the_polisher_writes() {
    let typed = "arregla el boton en @app/lib/ui/composer.dart que `onPressed` no se llama";
    let out = tiro_engine::pipeline::polish_guarded(
        &mut FixedPolisher::new(Ok("Arregla el botón en ⟦1⟧, que ⟦2⟧ no se llama.".into())),
        typed,
        &[],
        true,
        true,
        &AtomicBool::new(false),
        &|| false,
    );
    assert_eq!(
        out.as_deref(),
        Some("Arregla el botón en @app/lib/ui/composer.dart, que `onPressed` no se llama.")
    );
    // An answer that lost a marker is refused: the text stands.
    let out = tiro_engine::pipeline::polish_guarded(
        &mut FixedPolisher::new(Ok(
            "Arregla el botón en ⟦1⟧, que onPressed no se llama.".into()
        )),
        typed,
        &[],
        true,
        true,
        &AtomicBool::new(false),
        &|| false,
    );
    assert_eq!(out, None);
}

#[test]
fn polisher_gets_at_most_eight_terms() {
    let mut r = rig(
        vec![live("a", "")],
        None,
        Some(FixedPolisher::new(Ok("x".into()))),
    );
    r.pipeline
        .start(1, (0..100).map(|i| format!("parakeet{i}")).collect());
    speak(&mut r, 1);
    r.pipeline.stop();
    let calls = r.polish_calls.unwrap();
    let system = calls.lock().unwrap()[0].system.clone();
    let line = system
        .lines()
        .find(|l| l.starts_with("Candidatos"))
        .unwrap();
    assert_eq!(line.matches("parakeet").count(), 8);
}

#[test]
fn cap_stops_at_600_s() {
    let mut r = rig(vec![live("a", "")], None, None);
    r.pipeline.start(1, vec![]);
    let blocks = MAX_UTTERANCE.as_secs() as usize * 16_000 / BLOCK;
    assert_eq!(blocks, 3_750);
    speak(&mut r, blocks + 1);
    assert_eq!(texts(&r.events, VoicePhase::Final).len(), 1);
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
    assert!(!r.pipeline.listening());
}

#[test]
fn cancel_at_each_phase() {
    let mut r = rig(vec![live("a", "")], None, None);
    r.pipeline.start(1, terms());
    speak(&mut r, 2);
    r.pipeline.cancel();
    assert_eq!(
        states(&r.events),
        vec![VoiceState::Listening, VoiceState::Cancelled]
    );
    assert!(texts(&r.events, VoicePhase::Final).is_empty());
    assert!(!r.pipeline.listening());
    // Late audio and a late stop change nothing.
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(states(&r.events).len(), 2);
}

struct Failing;
impl Transcriber for Failing {
    fn run(&mut self, _: &[f32], _: Option<&str>) -> Result<String, EngineError> {
        Err(EngineError {
            failure: VoiceFailure::ModelsMissing,
            message: "no model".into(),
        })
    }
}

fn failing_rig() -> Rig {
    let mut r = rig(vec![live("a", "")], None, None);
    let events = r.events.clone();
    r.pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(vec![live("a", "")], None)),
            parakeet: Box::new(Failing),
            nemotron: Box::new(Failing),
            polisher: None,
        },
        Box::new(move |e| events.lock().unwrap().push(e)),
    );
    r
}

#[test]
fn engine_failure_reports_reason() {
    let mut r = failing_rig();
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop();
    let last = r.events.lock().unwrap().last().cloned().unwrap();
    assert_eq!(
        last,
        Event::State {
            state: VoiceState::Failed,
            reason: Some(VoiceFailure::ModelsMissing),
            message: Some("no model".into()),
        }
    );
    assert!(!r.pipeline.listening());
}

#[test]
fn cap_with_failing_final_pass_reports_too_long() {
    let mut r = failing_rig();
    r.pipeline.start(1, vec![]);
    speak(&mut r, 3_750);
    let last = r.events.lock().unwrap().last().cloned().unwrap();
    assert!(matches!(
        last,
        Event::State {
            state: VoiceState::Failed,
            reason: Some(VoiceFailure::TooLong),
            ..
        }
    ));
}

#[test]
fn abort_fails_a_listening_utterance_only() {
    let mut r = rig(vec![live("a", "")], None, None);
    let lost = EngineError {
        failure: VoiceFailure::NoMicrophone,
        message: "unplugged".into(),
    };
    // Nothing is listening: nothing is said.
    r.pipeline.abort(lost.clone());
    assert!(r.events.lock().unwrap().is_empty());
    r.pipeline.start(1, Vec::new());
    r.pipeline.audio(&vec![0.0; BLOCK]);
    r.pipeline.abort(lost);
    assert!(!r.pipeline.listening());
    assert_eq!(
        states(&r.events),
        [VoiceState::Listening, VoiceState::Failed]
    );
    let last = r.events.lock().unwrap().last().cloned().unwrap();
    assert!(matches!(
        last,
        Event::State {
            reason: Some(VoiceFailure::NoMicrophone),
            ..
        }
    ));
}

#[test]
fn set_polisher_swaps_the_polisher() {
    let mut r = rig(vec![live("a", "")], None, None);
    let polisher = FixedPolisher::new(Ok("Parakeet wrote this text".into()));
    let calls = polisher.calls();
    assert!(r.pipeline.set_polisher(Some(Box::new(polisher))).is_none());
    r.pipeline.start(1, vec!["Parakeet".into()]);
    r.pipeline.audio(&vec![0.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(calls.lock().unwrap().len(), 1);
    // Taken back out, it is not called again.
    assert!(r.pipeline.set_polisher(None).is_some());
    r.pipeline.start(2, vec!["Parakeet".into()]);
    r.pipeline.audio(&vec![0.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(calls.lock().unwrap().len(), 1);
}

fn reasons(events: &Events) -> Vec<(VoiceState, Option<VoiceFailure>)> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            Event::State { state, reason, .. } => Some((*state, *reason)),
            _ => None,
        })
        .collect()
}

/// A pipeline whose final pass writes `final_text`, with nothing written live.
fn quiet_rig(final_text: &str) -> Rig {
    let parakeet = FixedTranscriber::new(final_text);
    let nemotron = FixedTranscriber::new(final_text);
    let (p, n) = (parakeet.languages(), nemotron.languages());
    let events: Events = Arc::default();
    let sink = events.clone();
    let pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(vec![live("", "")], None)),
            parakeet: Box::new(parakeet),
            nemotron: Box::new(nemotron),
            polisher: Some(Box::new(FixedPolisher::new(Ok("Polished.".into())))),
        },
        Box::new(move |e| sink.lock().unwrap().push(e)),
    );
    Rig {
        pipeline,
        events,
        parakeet: p,
        nemotron: n,
        polish_calls: None,
    }
}

#[test]
fn silence_ends_cancelled_with_no_speech_without_a_final_pass() {
    let mut r = quiet_rig("parakeet wrote this text");
    r.pipeline.start(1, vec![]);
    // A quiet room: well under the speech level, and nothing written live.
    for _ in 0..4 {
        r.pipeline.audio(&[SPEECH_RMS / 4.0; BLOCK]);
    }
    r.pipeline.stop();
    assert_eq!(
        reasons(&r.events),
        vec![
            (VoiceState::Listening, None),
            (VoiceState::Cancelled, Some(VoiceFailure::NoSpeech)),
        ]
    );
    assert!(r.parakeet.lock().unwrap().is_empty());
    assert!(texts(&r.events, VoicePhase::Final).is_empty());
    assert!(!r.pipeline.listening());
}

#[test]
fn a_microphone_that_sends_nothing_is_told_from_a_quiet_room() {
    let mut r = quiet_rig("parakeet wrote this text");
    r.pipeline.start(1, vec![]);
    for _ in 0..4 {
        r.pipeline.audio(&[0.0; BLOCK]);
    }
    r.pipeline.stop();
    assert_eq!(
        reasons(&r.events),
        vec![
            (VoiceState::Listening, None),
            (VoiceState::Cancelled, Some(VoiceFailure::SilentMicrophone)),
        ]
    );
}

#[test]
fn a_loud_dictation_with_no_word_found_ends_with_no_speech_after_the_final_pass() {
    for found in ["", " . ", "…"] {
        let mut r = quiet_rig(found);
        r.pipeline.start(1, vec![]);
        r.pipeline.audio(&[SPEECH_RMS * 4.0; BLOCK]);
        r.pipeline.stop();
        assert_eq!(
            reasons(&r.events),
            vec![
                (VoiceState::Listening, None),
                (VoiceState::Transcribing, None),
                (VoiceState::Cancelled, Some(VoiceFailure::NoSpeech)),
            ],
            "{found:?}"
        );
        assert!(texts(&r.events, VoicePhase::Final).is_empty());
        assert!(texts(&r.events, VoicePhase::Polished).is_empty());
    }
}

#[test]
fn a_loud_dictation_with_words_is_done_as_before() {
    let mut r = quiet_rig("sí");
    r.pipeline.start(1, vec![]);
    r.pipeline.audio(&[SPEECH_RMS * 4.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(
        texts(&r.events, VoicePhase::Final),
        vec![("sí".into(), "".into())]
    );
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
}

#[test]
fn live_text_alone_counts_as_speech_however_quiet() {
    let mut r = rig(vec![live("", "hm")], None, None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
}

#[test]
fn a_cancel_after_silence_carries_no_reason() {
    let mut r = quiet_rig("");
    r.pipeline.start(1, vec![]);
    speak(&mut r, 2);
    r.pipeline.cancel();
    assert_eq!(
        reasons(&r.events).last(),
        Some(&(VoiceState::Cancelled, None))
    );
}

#[test]
fn a_new_dictation_starts_unheard() {
    let mut r = quiet_rig("words");
    r.pipeline.start(1, vec![]);
    r.pipeline.audio(&[SPEECH_RMS * 4.0; BLOCK]);
    r.pipeline.cancel();
    r.pipeline.start(2, vec![]);
    r.pipeline.audio(&[SPEECH_RMS / 4.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(
        reasons(&r.events).last(),
        Some(&(VoiceState::Cancelled, Some(VoiceFailure::NoSpeech)))
    );
}

#[test]
fn the_audio_is_kept_only_when_the_final_pass_fails() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("pending.wav");
    let mut r = failing_rig();
    r.pipeline.keep_audio(kept.clone());
    r.pipeline.start(1, vec![]);
    r.pipeline.audio(&[SPEECH_RMS * 4.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Failed));
    assert_eq!(tiro_engine::audio::read_wav(&kept).unwrap().len(), BLOCK);

    // The next dictation starts without it, and one that ends well leaves none.
    let mut r = rig(vec![live("a", "")], None, None);
    r.pipeline.keep_audio(kept.clone());
    r.pipeline.start(1, vec![]);
    assert!(!kept.exists());
    r.pipeline.audio(&[SPEECH_RMS * 4.0; BLOCK]);
    r.pipeline.stop();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
    assert!(!kept.exists());
}

#[test]
fn a_dictated_change_gives_the_model_s_text_or_none() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let never = || false;
    let mut p = FixedPolisher::new(Ok("<texto>Nos vemos el jueves.</texto>".into()));
    let out = tiro_engine::pipeline::edit_guarded(&mut p, "Nos vemos el martes.", "cambia martes por jueves", &flag, &never);
    assert_eq!(out.as_deref(), Some("Nos vemos el jueves."));
    let mut same = FixedPolisher::new(Ok("Nos vemos el martes.".into()));
    assert_eq!(tiro_engine::pipeline::edit_guarded(&mut same, "Nos vemos el martes.", "nada", &flag, &never), None);
}

#[test]
fn each_question_says_which_part_of_its_instructions_every_text_shares() {
    use tiro_engine::improve::Tier;
    use tiro_engine::polish::{system_fixed, EDIT};
    let flag = AtomicBool::new(false);
    let mut polisher = FixedPolisher::new(Ok("Revisa el archivo de configuración.".into()));
    let calls = polisher.calls();
    tiro_engine::pipeline::polish_guarded(
        &mut polisher,
        "eh revisa el archivo de configuración",
        &[],
        false,
        true,
        &flag,
        &|| false,
    );
    tiro_engine::pipeline::edit_guarded(&mut polisher, "Nos vemos el martes.", "cambia martes por jueves", &flag, &|| false);
    let calls = calls.lock().unwrap();
    // A dictation: the instructions and the form; the language comes after them.
    assert_eq!(calls[0].system[..calls[0].fixed], system_fixed(Tier::Short, false, true));
    assert!(calls[0].system[calls[0].fixed..].starts_with("El mensaje está en"));
    // A change: nothing in its instructions depends on the text.
    assert_eq!(&calls[1].system[..calls[1].fixed], EDIT);
}

#[test]
fn a_stop_that_waits_for_its_polisher_gives_the_final_text_first() {
    // The polish server is still starting: the final pass does not wait for it.
    let mut r = rig(vec![live("a", "")], Some("es-US"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop_awaiting_polisher();
    assert_eq!(
        texts(&r.events, VoicePhase::Final),
        vec![("parakeet wrote this text".into(), "".into())]
    );
    assert_eq!(
        states(&r.events),
        vec![VoiceState::Listening, VoiceState::Transcribing, VoiceState::Polishing]
    );
    // The server is up: the text that waited is polished and the dictation ends.
    r.pipeline.set_polisher(Some(Box::new(FixedPolisher::new(Ok("Parakeet wrote this text.".into())))));
    r.pipeline.polisher_ready();
    assert_eq!(
        texts(&r.events, VoicePhase::Polished),
        vec![("Parakeet wrote this text.".into(), "".into())]
    );
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
    // Once: nothing waits any more.
    r.pipeline.polisher_ready();
    assert_eq!(states(&r.events).iter().filter(|s| **s == VoiceState::Done).count(), 1);
}

#[test]
fn a_polisher_that_did_not_start_leaves_the_final_text() {
    let mut r = rig(vec![live("a", "")], Some("es-US"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop_awaiting_polisher();
    r.pipeline.polisher_ready();
    assert!(texts(&r.events, VoicePhase::Polished).is_empty());
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Done));
}

#[test]
fn a_cancel_while_the_polisher_starts_ends_the_dictation() {
    let mut r = rig(vec![live("a", "")], Some("es-US"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop_awaiting_polisher();
    r.pipeline.cancel();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Cancelled));
    r.pipeline.polisher_ready();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Cancelled));
}

#[test]
fn a_stop_with_nothing_said_does_not_wait_for_the_polisher() {
    let mut r = rig(vec![live("", "")], Some("es-US"), None);
    r.pipeline.start(1, vec![]);
    speak(&mut r, 1);
    r.pipeline.stop_awaiting_polisher();
    assert_eq!(states(&r.events).last(), Some(&VoiceState::Cancelled));
}

/// A final-pass model that numbers its answers and keeps how much audio each one was for.
struct Counting(Arc<Mutex<Vec<usize>>>);

impl Transcriber for Counting {
    fn run(&mut self, pcm: &[f32], _language: Option<&str>) -> Result<String, EngineError> {
        let mut lengths = self.0.lock().unwrap();
        lengths.push(pcm.len());
        Ok(format!("Parte {}.", lengths.len()))
    }
}

/// A pipeline whose final pass is a [`Counting`] model, in `language`.
fn counting(language: &str) -> (Pipeline, Events, Arc<Mutex<Vec<usize>>>) {
    let lengths: Arc<Mutex<Vec<usize>>> = Arc::default();
    let events: Events = Arc::default();
    let sink = events.clone();
    let pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(vec![live("a", "")], Some(language))),
            parakeet: Box::new(Counting(lengths.clone())),
            nemotron: Box::new(FixedTranscriber::new("nemotron wrote this text")),
            polisher: None,
        },
        Box::new(move |e| sink.lock().unwrap().push(e)),
    );
    (pipeline, events, lengths)
}

const SECOND: usize = 16_000;

/// `seconds` of a voice, in blocks; the block that starts at each second of `quiet` is silent.
fn say(pipeline: &mut Pipeline, seconds: usize, quiet: &[usize]) {
    for block in 0..seconds * SECOND / BLOCK {
        let silent = quiet.iter().any(|s| s * SECOND / BLOCK == block);
        pipeline.audio(&[if silent { 0.0 } else { 0.1 }; BLOCK]);
    }
}

/// Waits until the final pass has been given `pieces` pieces.
fn given(lengths: &Arc<Mutex<Vec<usize>>>, pieces: usize) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while lengths.lock().unwrap().len() < pieces {
        assert!(std::time::Instant::now() < end, "the final pass got {:?}", lengths.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_long_dictation_is_transcribed_in_pieces_of_twenty_seconds_at_most() {
    // Past that, Parakeet drifts into English and drops what was said (measured: 38 to 55 %
    // of the words wrong in Spanish recordings of 100 to 180 s, 8 % in pieces).
    let (mut pipeline, events, lengths) = counting("es-ES");
    pipeline.start(1, vec![]);
    say(&mut pipeline, 50, &[]);
    pipeline.stop();
    let lengths = lengths.lock().unwrap().clone();
    assert_eq!(lengths.len(), 3, "{lengths:?}");
    assert!(lengths.iter().all(|n| *n <= 20 * SECOND), "{lengths:?}");
    assert_eq!(lengths.iter().sum::<usize>(), 50 * SECOND / BLOCK * BLOCK);
    assert_eq!(
        texts(&events, VoicePhase::Final),
        vec![("Parte 1. Parte 2. Parte 3.".into(), "".into())]
    );
}

#[test]
fn a_piece_ends_at_the_quietest_moment_of_its_last_seconds() {
    let (mut pipeline, _events, lengths) = counting("es-ES");
    pipeline.start(1, vec![]);
    // A pause at second 17, and an earlier one that is too far back to cut at.
    say(&mut pipeline, 30, &[9, 17]);
    pipeline.stop();
    let first = lengths.lock().unwrap()[0];
    let pause = 17 * SECOND / BLOCK * BLOCK;
    assert!((pause..pause + BLOCK).contains(&first), "cut at {first}, the pause is at {pause}");
}

#[test]
fn the_pieces_are_transcribed_while_the_dictation_goes_on() {
    // So that a stop waits for the last piece alone, not for the whole audio.
    let (mut pipeline, events, lengths) = counting("es-ES");
    pipeline.start(1, vec![]);
    say(&mut pipeline, 25, &[]);
    given(&lengths, 1);
    assert!(pipeline.listening());
    assert!(texts(&events, VoicePhase::Final).is_empty());
    pipeline.stop();
    assert_eq!(lengths.lock().unwrap().len(), 2);
}

#[test]
fn a_stop_soon_after_twenty_seconds_halves_what_is_left() {
    // Not twenty seconds and then a syllable, which is heard badly alone: a piece is cut
    // while the dictation goes on only once two seconds follow it, and what is left at the
    // stop, when it is too long for one piece, is cut near its middle.
    let (mut pipeline, _events, lengths) = counting("es-ES");
    pipeline.start(1, vec![]);
    say(&mut pipeline, 21, &[]);
    assert!(lengths.lock().unwrap().is_empty());
    pipeline.stop();
    let lengths = lengths.lock().unwrap().clone();
    assert_eq!(lengths.len(), 2, "{lengths:?}");
    assert!(lengths.iter().all(|n| (7 * SECOND..=20 * SECOND).contains(n)), "{lengths:?}");
    assert_eq!(lengths.iter().sum::<usize>(), 21 * SECOND / BLOCK * BLOCK);
}

#[test]
fn the_pieces_of_a_cancelled_dictation_do_not_reach_the_next_one() {
    let (mut pipeline, events, lengths) = counting("es-ES");
    pipeline.start(1, vec![]);
    say(&mut pipeline, 25, &[]);
    pipeline.cancel();
    pipeline.start(2, vec![]);
    say(&mut pipeline, 1, &[]);
    pipeline.stop();
    let finals = texts(&events, VoicePhase::Final);
    assert_eq!(finals.len(), 1);
    assert_eq!(finals[0].0, format!("Parte {}.", lengths.lock().unwrap().len()));
}

#[test]
fn a_language_outside_parakeet_s_is_not_given_to_it_in_pieces() {
    let (mut pipeline, events, lengths) = counting("ja-JP");
    pipeline.start(1, vec![]);
    say(&mut pipeline, 50, &[]);
    pipeline.stop();
    assert!(lengths.lock().unwrap().is_empty());
    assert_eq!(
        texts(&events, VoicePhase::Final),
        vec![("nemotron wrote this text".into(), "".into())]
    );
}

#[test]
fn a_recording_is_cut_as_a_dictation_is() {
    // `tiro-engine --transcribe`: the same pieces, one after another.
    let lengths: Arc<Mutex<Vec<usize>>> = Arc::default();
    let mut model = Counting(lengths.clone());
    let text = tiro_engine::pipeline::transcribe(&mut model, &vec![0.1; 50 * SECOND]).unwrap();
    assert_eq!(text, "Parte 1. Parte 2. Parte 3.");
    assert!(lengths.lock().unwrap().iter().all(|n| *n <= 20 * SECOND));
    assert_eq!(lengths.lock().unwrap().iter().sum::<usize>(), 50 * SECOND);
}

/// The languages the final pass was named for a dictation heard as `live_text` in `locale`,
/// by a pipeline whose final model takes a language.
fn named(locale: &str, live_text: &str) -> Vec<Option<String>> {
    let parakeet = FixedTranscriber::new(SAID);
    let hints = parakeet.languages();
    let mut pipeline = Pipeline::new(
        Engines {
            streamer: Box::new(ScriptedStreamer::new(vec![live(live_text, "")], Some(locale))),
            parakeet: Box::new(parakeet),
            nemotron: Box::new(FixedTranscriber::new("nemotron wrote this text")),
            polisher: None,
        },
        Box::new(|_| {}),
    );
    pipeline.name_language(true);
    pipeline.start(1, vec![]);
    pipeline.audio(&vec![0.1; BLOCK]);
    pipeline.stop();
    let hints = hints.lock().unwrap().clone();
    hints
}

#[test]
fn a_final_model_that_takes_a_language_is_named_the_one_the_live_text_is_in() {
    // Cohere Transcribe writes Spanish better when told it is Spanish (3.6 % of the words
    // wrong against 4.2 %). The language is named only when the streamer's own words agree
    // with the locale it gave: a wrong one would be worse than none.
    assert_eq!(named("es-US", SAID), vec![Some("es".to_string())]);
    assert_eq!(named("en-US", TRANSLATED), vec![Some("en".to_string())]);
    assert_eq!(named("es-US", TRANSLATED), vec![None]);
    assert_eq!(named("es-US", "que el color"), vec![None]);
    assert_eq!(named("fr-FR", SAID), vec![None]);
}
