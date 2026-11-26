use tiro_engine::types::{VoiceFailure, VoicePhase, VoiceState};
use tiro_engine::audio::BLOCK;
use tiro_engine::engine::*;
use tiro_engine::improve::Lang;
use tiro_engine::pipeline::{rerun_language, Engines, Pipeline, MAX_UTTERANCE, SPEECH_RMS};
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

/// A dictation whose streamer heard `live` in `locale`, and whose Parakeet answers `detected`
/// without a hint and `hinted` in `hint`; returns the final text and Parakeet's hints.
fn rerun_rig(
    locale: &str,
    live_text: &str,
    detected: &str,
    hint: &str,
    hinted: &str,
) -> (Vec<(String, String)>, Vec<Option<String>>) {
    let parakeet = FixedTranscriber::new(detected).hinted(hint, hinted);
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
fn a_final_pass_in_another_language_than_the_live_text_runs_again_in_the_live_one() {
    let (finals, hints) = rerun_rig("es-US", SAID, TRANSLATED, "es", SAID);
    assert_eq!(finals, vec![(SAID.into(), "".into())]);
    assert_eq!(hints, vec![None, Some("es".to_string())]);
}

#[test]
fn a_second_pass_still_in_the_wrong_language_is_discarded() {
    let (finals, hints) = rerun_rig("es-US", SAID, TRANSLATED, "es", TRANSLATED);
    assert_eq!(finals, vec![(TRANSLATED.into(), "".into())]);
    assert_eq!(hints.len(), 2);
}

#[test]
fn a_final_pass_that_agrees_with_the_live_text_runs_once() {
    let (finals, hints) = rerun_rig("es-US", SAID, SAID, "es", "otro texto");
    assert_eq!(finals, vec![(SAID.into(), "".into())]);
    assert_eq!(hints, vec![None]);
}

#[test]
fn the_rerun_takes_the_streamer_s_language_only_when_its_words_agree() {
    // Disagreement in either direction.
    assert_eq!(
        rerun_language(Some("es-US"), SAID, TRANSLATED),
        Some(Lang::Es)
    );
    assert_eq!(
        rerun_language(Some("en-US"), TRANSLATED, SAID),
        Some(Lang::En)
    );
    // Agreement, a short live text, a locale its own words contradict, no locale, a language
    // the check cannot tell: the detected text stands.
    assert_eq!(rerun_language(Some("es-US"), SAID, SAID), None);
    assert_eq!(
        rerun_language(Some("es-US"), "que el color", "the color"),
        None
    );
    assert_eq!(rerun_language(Some("es-US"), TRANSLATED, TRANSLATED), None);
    assert_eq!(rerun_language(None, SAID, TRANSLATED), None);
    assert_eq!(rerun_language(Some("fr-FR"), SAID, TRANSLATED), None);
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
    speak(&mut r, 1);
    r.pipeline.stop();
    assert_eq!(
        reasons(&r.events).last(),
        Some(&(VoiceState::Cancelled, Some(VoiceFailure::NoSpeech)))
    );
}
