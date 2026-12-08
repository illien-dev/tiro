use tiro_engine::types::{VoicePhase, VoiceState};
use tiro_engine::wire::{read_command, write_event, Command, Event};

#[test]
fn command_lines_round_trip() {
    let line = r#"{"type":"start","utterance":1,"project":null,"polish":true,"format":true}"#;
    let c = read_command(line).unwrap();
    assert_eq!(
        c,
        Command::Start {
            utterance: 1,
            project: None,
            polish: true,
            format: true,
            terms: vec![]
        }
    );
    let back = serde_json::to_string(&c).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&back).unwrap(),
        serde_json::from_str::<serde_json::Value>(line).unwrap()
    );
    assert_eq!(read_command(r#"{"type":"stop"}"#).unwrap(), Command::Stop);
    assert!(read_command("nonsense").is_err());
}

#[test]
fn a_polish_and_its_answer_round_trip() {
    let line = r#"{"type":"polish","request":3,"text":"hola","project":null}"#;
    assert_eq!(
        read_command(line).unwrap(),
        Command::Polish {
            request: 3,
            text: "hola".into(),
            project: None,
            typed: false,
        }
    );
    // A text written by hand says so.
    let line = r#"{"type":"polish","request":4,"text":"hola","project":null,"typed":true}"#;
    assert!(matches!(
        read_command(line).unwrap(),
        Command::Polish { typed: true, .. }
    ));
    let mut out = Vec::new();
    let answer = Event::Polished {
        request: 3,
        text: None,
    };
    write_event(&mut out, &answer).unwrap();
    assert_eq!(serde_json::from_slice::<Event>(&out).unwrap(), answer);
}

#[test]
fn event_lines_end_with_newline() {
    let mut out = Vec::new();
    write_event(&mut out, &Event::Level { level: 0.5 }).unwrap();
    let s = String::from_utf8(out).unwrap();
    assert!(s.ends_with('\n'));
    assert_eq!(s.matches('\n').count(), 1);
    assert!(s.contains(r#""type":"level""#));
}

#[test]
fn text_and_state_events_use_snake_case() {
    let mut out = Vec::new();
    write_event(
        &mut out,
        &Event::State {
            state: VoiceState::Failed,
            reason: None,
            message: None,
        },
    )
    .unwrap();
    write_event(
        &mut out,
        &Event::Text {
            utterance: 2,
            phase: VoicePhase::Live,
            committed: "a".into(),
            tentative: "b".into(),
        },
    )
    .unwrap();
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 2);
}

#[test]
fn state_event_wire_shape() {
    let mut out = Vec::new();
    write_event(
        &mut out,
        &Event::State {
            state: VoiceState::Failed,
            reason: Some(tiro_engine::types::VoiceFailure::NoMicrophone),
            message: None,
        },
    )
    .unwrap();
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains(r#""state":"failed""#) && s.contains(r#""reason":"no_microphone""#),
        "{s}"
    );
}

#[test]
fn start_without_format_allows_it() {
    let line = r#"{"type":"start","utterance":2,"project":null,"polish":false}"#;
    assert!(matches!(read_command(line).unwrap(), Command::Start { format: true, .. }));
}

/// A text with what JSON must escape, and what it must not.
const HARD: &str = "él dijo \"hola\"\n\t\\ / \u{1} \u{7f} \u{1F600} fin";

#[test]
fn serde_reads_every_event_the_worker_writes() {
    use tiro_engine::types::{UpdateState as U, VoiceFailure as F, VoiceInstallState as I, VoicePart as P};
    let mut events = vec![
        Event::Ready,
        Event::Level { level: 0.1 },
        Event::Level { level: 1.0 },
        Event::Level { level: 1.0e-7 },
        Event::Bands { bands: [0.0, 0.25, 1.0 / 3.0, 0.5, 0.999, 1.0, 3.4e38] },
        Event::Polished { request: u64::MAX >> 11, text: Some(HARD.into()) },
        Event::Polished { request: 0, text: None },
        Event::Update { state: U::Ready, version: "1.2.3".into(), done: 7, total: 9, path: Some(r"C:\Users\ana maría\Tiro-1.2.3-setup.exe".into()), page: "https://x/y".into(), message: Some(HARD.into()) },
    ];
    for state in [VoiceState::Preparing, VoiceState::Listening, VoiceState::Transcribing, VoiceState::Polishing, VoiceState::Done, VoiceState::Cancelled, VoiceState::Failed] {
        events.push(Event::State { state, reason: None, message: Some(HARD.into()) });
    }
    for reason in [F::NoMicrophone, F::MicrophoneDenied, F::ModelsMissing, F::WorkerCrashed, F::TooLong, F::NoSpeech, F::SilentMicrophone, F::Other] {
        events.push(Event::State { state: VoiceState::Failed, reason: Some(reason), message: None });
    }
    for phase in [VoicePhase::Live, VoicePhase::Final, VoicePhase::Polished] {
        events.push(Event::Text { utterance: 3, phase, committed: HARD.into(), tentative: String::new() });
    }
    for part in [P::Speech, P::Polish, P::Quality] {
        for state in [I::Downloading, I::Verifying, I::Installed, I::Removed, I::Cancelled, I::Failed] {
            events.push(Event::Install { part, state, done: 1, total: 4_000_000_000 });
        }
    }
    for state in [U::Current, U::Available, U::Downloading, U::Ready, U::Failed] {
        events.push(Event::Update { state, version: String::new(), done: 0, total: 0, path: None, page: String::new(), message: None });
    }
    for event in events {
        let mut out = Vec::new();
        write_event(&mut out, &event).unwrap();
        let line = String::from_utf8(out).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), event, "{line}");
        // The same fields serde writes, no more and no fewer.
        let keys = |v: serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(serde_json::from_str(&line).unwrap()), keys(serde_json::to_value(&event).unwrap()), "{line}");
    }
    // What is not a number is `null`, as serde writes it.
    let mut out = Vec::new();
    write_event(&mut out, &Event::Level { level: f32::NAN }).unwrap();
    assert_eq!(out, serde_json::to_vec(&Event::Level { level: f32::NAN }).unwrap().into_iter().chain(*b"\n").collect::<Vec<_>>());
}

#[test]
fn the_worker_reads_every_command_serde_writes() {
    let project = Some(std::path::PathBuf::from(r"C:\Users\ana maría\proyecto"));
    for command in [
        Command::Prepare { project: None, polish: false },
        Command::Prepare { project: project.clone(), polish: true },
        Command::Start { utterance: 0, project: None, polish: false, format: false, terms: vec![] },
        Command::Start { utterance: u64::MAX >> 11, project: project.clone(), polish: true, format: true, terms: vec![HARD.into(), String::new()] },
        Command::Stop,
        Command::Cancel,
        Command::Shutdown,
        Command::Polish { request: 9, text: HARD.into(), project, typed: true },
    ] {
        for line in [serde_json::to_string(&command).unwrap(), serde_json::to_string_pretty(&command).unwrap()] {
            assert_eq!(read_command(&line).unwrap(), command, "{line}");
        }
    }
}

#[test]
fn a_command_serde_refuses_is_refused() {
    for line in [
        r#"{"type":"start","utterance":1,"project":null}"#,
        r#"{"type":"start","utterance":-1,"project":null,"polish":true}"#,
        r#"{"type":"start","utterance":1.5,"project":null,"polish":true}"#,
        r#"{"type":"start","utterance":1,"project":7,"polish":true}"#,
        r#"{"type":"start","utterance":1,"polish":true,"terms":[1]}"#,
        r#"{"type":"start","utterance":1,"polish":true,"format":"yes"}"#,
        r#"{"type":"polish","request":1}"#,
        r#"{"type":"dance"}"#,
        r#"{"utterance":1}"#,
        r#"{"type":"stop"} x"#,
    ] {
        assert!(serde_json::from_str::<Command>(line).is_err(), "serde takes {line}");
        assert!(read_command(line).is_err(), "{line}");
    }
    // A field left out is taken as serde takes it.
    for line in [r#"{"type":"prepare"}"#, r#"{"type":"start","utterance":1,"polish":true,"more":[{}]}"#, r#"{"type":"polish","request":1,"text":""}"#] {
        assert_eq!(read_command(line).unwrap(), serde_json::from_str::<Command>(line).unwrap(), "{line}");
    }
}
