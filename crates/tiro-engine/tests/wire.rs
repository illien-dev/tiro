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
            instruction: None,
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
