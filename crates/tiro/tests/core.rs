use std::time::{Duration, Instant};
use tiro::dictation::{tail, Outcome, Phase, Session};
use tiro::engine::{Engine, Launch, Msg};
use tiro::history::{Dictation, History};
use tiro::settings::{Polish, Settings};
use tiro_engine::types::{VoiceFailure, VoicePhase, VoiceState};
use tiro_engine::wire::{Command, Event};

#[test]
fn settings_round_trip_and_defaults_on_garbage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(Settings::load(&path), Settings::default());
    let mut s = Settings::default();
    s.polish = Polish::Format;
    s.shortcut = "ctrl+shift+space".into();
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    std::fs::write(&path, b"\xEF\xBB\xBF{\"shortcut\":\"ctrl+shift+space\"}").unwrap();
    assert_eq!(Settings::load(&path).shortcut, "ctrl+shift+space");
    std::fs::write(&path, b"{not json").unwrap();
    assert_eq!(Settings::load(&path), Settings::default());
    assert_eq!(Polish::Off.flags(), (false, false));
    assert_eq!(Polish::Clean.flags(), (true, false));
    assert_eq!(Polish::Format.flags(), (true, true));
}

fn entry(id: u64, heard: &str, cancelled: bool) -> Dictation {
    Dictation {
        id,
        at: id * 1000,
        duration_ms: 10,
        heard: heard.into(),
        polished: None,
        used: None,
        inserted: false,
        cancelled,
    }
}

#[test]
fn history_keeps_everything_and_searches_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let mut h = History::open(&path);
    assert_eq!(h.next_id(), 1);
    h.add(entry(1, "Reunión el viernes", false)).unwrap();
    h.add(entry(2, "texto cancelado", true)).unwrap();
    h.update(1, |d| {
        d.used = Some("Reunión el viernes.".into());
        d.inserted = true;
    })
    .unwrap();
    let h = History::open(&path);
    let all = h.search("", 10);
    assert_eq!(all.iter().map(|d| d.id).collect::<Vec<_>>(), [2, 1]);
    assert!(all[0].cancelled);
    assert_eq!(all[1].text(), "Reunión el viernes.");
    assert_eq!(h.search("REUNIÓN", 10).len(), 1);
    assert_eq!(h.next_id(), 3);
}

#[test]
fn history_skips_a_broken_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let mut h = History::open(&path);
    h.add(entry(1, "uno", false)).unwrap();
    std::fs::write(&path, format!("{}garbage\n", std::fs::read_to_string(&path).unwrap())).unwrap();
    assert_eq!(History::open(&path).search("", 10).len(), 1);
}

fn text(utterance: u64, phase: VoicePhase, s: &str) -> Msg {
    Msg::Event(Event::Text {
        utterance,
        phase,
        committed: s.into(),
        tentative: String::new(),
    })
}

fn state(s: VoiceState) -> Msg {
    Msg::Event(Event::State {
        state: s,
        reason: None,
        message: None,
    })
}

#[test]
fn a_dictation_goes_from_the_shortcut_to_the_review() {
    let mut s = Session::default();
    let start = s.toggle(Polish::Format, false).unwrap();
    assert!(matches!(start, Command::Start { polish: true, format: true, utterance: 1, .. }));
    assert_eq!(s.phase, Phase::Recording);
    assert_eq!(s.on(&text(1, VoicePhase::Live, "hola que")), None);
    assert_eq!(s.live(), "hola que");
    assert_eq!(s.toggle(Polish::Format, false), Some(Command::Stop));
    assert_eq!(s.phase, Phase::Finishing);
    // The shortcut is ignored while the final pass runs.
    assert_eq!(s.toggle(Polish::Format, false), None);
    s.on(&text(1, VoicePhase::Final, "hola qué tal"));
    s.on(&text(1, VoicePhase::Polished, "Hola, ¿qué tal?"));
    let out = s.on(&state(VoiceState::Done));
    assert_eq!(
        out,
        Some(Outcome::Ready {
            heard: "hola qué tal".into(),
            polished: Some("Hola, ¿qué tal?".into())
        })
    );
    assert_eq!(s.phase, Phase::Review);
    assert_eq!(s.toggle(Polish::Format, false), None);
    s.reviewed();
    assert_eq!(s.phase, Phase::Idle);
}

#[test]
fn polish_off_asks_no_polish_and_clean_asks_no_format() {
    let mut s = Session::default();
    assert!(matches!(s.toggle(Polish::Off, false), Some(Command::Start { polish: false, format: false, .. })));
    s.cancel();
    assert!(matches!(s.toggle(Polish::Clean, false), Some(Command::Start { polish: true, format: false, .. })));
}

#[test]
fn nothing_said_ends_without_a_review() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    s.toggle(Polish::Clean, false);
    assert_eq!(s.on(&state(VoiceState::Done)), Some(Outcome::Nothing));
    assert_eq!(s.phase, Phase::Idle);
}

#[test]
fn the_engine_dying_mid_dictation_keeps_what_was_heard() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    s.on(&text(1, VoicePhase::Live, "lo que se oyó"));
    match s.on(&Msg::Exited(1)) {
        Some(Outcome::Failed { partial, .. }) => assert_eq!(partial, "lo que se oyó"),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.phase, Phase::Idle);
}

#[test]
fn a_failure_names_its_reason() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    let out = s.on(&Msg::Event(Event::State {
        state: VoiceState::Failed,
        reason: Some(VoiceFailure::MicrophoneDenied),
        message: None,
    }));
    assert!(matches!(out, Some(Outcome::Failed { message, .. }) if message.contains("micrófono")));
}

#[test]
fn escape_cancels_and_returns_the_live_text() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    s.on(&text(1, VoicePhase::Live, "a medias"));
    assert_eq!(s.cancel(), Some((Command::Cancel, "a medias".into())));
    assert_eq!(s.phase, Phase::Idle);
    // Late events of the cancelled dictation change nothing.
    assert_eq!(s.on(&state(VoiceState::Cancelled)), None);
}

#[test]
fn the_sandbox_never_reviews() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, true);
    s.toggle(Polish::Clean, true);
    s.on(&text(1, VoicePhase::Final, "prueba"));
    assert!(matches!(s.on(&state(VoiceState::Done)), Some(Outcome::Ready { .. })));
    assert_eq!(s.phase, Phase::Idle);
}

#[test]
fn tail_cuts_at_a_word() {
    assert_eq!(tail("corto", 10), "corto");
    assert_eq!(tail("uno dos tres cuatro", 10), "cuatro");
    assert_eq!(tail("áé íó úñ", 5), "úñ");
}

/// A 16 kHz mono WAV of `secs` of a quiet tone.
fn wav(path: &std::path::Path, secs: f32) {
    let n = (16_000.0 * secs) as u32;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(16_000u32.to_le_bytes());
    b.extend(32_000u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let v = ((i as f32 * 0.2).sin() * 3000.0) as i16;
        b.extend(v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// The worker built with its fakes: `cargo build -p tiro-engine --features testing`.
fn scripted_engine() -> std::path::PathBuf {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) { "tiro-engine.exe" } else { "tiro-engine" });
    assert!(
        exe.is_file(),
        "build the scripted engine first: cargo build -p tiro-engine --features testing"
    );
    exe
}

#[test]
fn the_client_talks_to_the_engine_and_starts_it_again_after_it_exits() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.wav");
    wav(&clip, 1.0);
    let script = dir.path().join("script.json");
    std::fs::write(
        &script,
        serde_json::json!({
            "wav": clip,
            "live": [["hola", "mundo"]],
            "final": "hola mundo esto es una prueba de dictado",
            "polished": "Hola, mundo: esto es una prueba de dictado."
        })
        .to_string(),
    )
    .unwrap();
    let (mut engine, rx) = Engine::new(Launch {
        exe: scripted_engine(),
        home: dir.path().to_path_buf(),
        runtime: dir.path().to_path_buf(),
        device: None,
        keep_warm_min: 1,
        env: vec![("TIRO_TEST_VOICE_SCRIPT".into(), script.display().to_string())],
    });
    let mut session = Session::default();
    let wait = |session: &mut Session, want: &dyn Fn(&Msg) -> bool| -> (Vec<Msg>, Option<Outcome>) {
        let end = Instant::now() + Duration::from_secs(20);
        let mut seen = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let msg = rx.recv_timeout(left).unwrap_or_else(|e| panic!("no answer in time ({e}); seen {seen:?}"));
            if matches!(msg, Msg::Exited(_)) {
                // Only the process shut down at the end of the last round ends here.
                continue;
            }
            let out = session.on(&msg);
            let done = want(&msg);
            seen.push(msg);
            if done || out.is_some() {
                return (seen, out);
            }
        }
    };
    for round in 0..2 {
        engine.send(&session.toggle(Polish::Format, false).unwrap()).unwrap();
        let (mut seen, _) = wait(&mut session, &|m| matches!(m, Msg::Event(Event::Text { phase: VoicePhase::Live, .. })));
        engine.send(&session.toggle(Polish::Format, false).unwrap()).unwrap();
        let (rest, out) = wait(&mut session, &|_| false);
        seen.extend(rest);
        assert!(
            seen.iter().any(|m| matches!(m, Msg::Event(Event::Bands { .. }))),
            "round {round}: no bands for the bars"
        );
        assert_eq!(
            out,
            Some(Outcome::Ready {
                heard: "hola mundo esto es una prueba de dictado".into(),
                polished: Some("Hola, mundo: esto es una prueba de dictado.".into())
            }),
            "round {round}"
        );
        session.reviewed();
        // The engine ends (its keep-warm time ran out): the next dictation starts it again.
        engine.shutdown();
    }
}

#[test]
fn bars_follow_their_own_bands_with_the_centre_leading() {
    let mut shown = [0.0; 7];
    for _ in 0..40 {
        // A voice: most energy at 169-823 Hz, little above 1.4 kHz.
        tiro::app::smooth(&mut shown, &[0.6, 0.9, 0.95, 0.8, 0.5, 0.3, 0.25]);
    }
    let max = shown.iter().copied().fold(0.0, f32::max);
    assert_eq!(max, shown[3], "{shown:?}");
    // From the middle out: each side falls toward its edge.
    assert!(shown[3] > shown[2] && shown[2] > shown[1] && shown[1] > shown[0], "{shown:?}");
    assert!(shown[3] > shown[4] && shown[4] > shown[5] && shown[5] > shown[6], "{shown:?}");
    // Neighbours differ visibly: the quietest bar is under half the loudest.
    let min = shown.iter().copied().fold(1.0, f32::min);
    assert!(min < max * 0.5, "{shown:?}");
    // Room noise under the gate leaves them at rest.
    let mut quiet = [0.0; 7];
    tiro::app::smooth(&mut quiet, &[0.1; 7]);
    assert_eq!(quiet, [0.0; 7]);
}

#[test]
fn a_single_loud_reading_moves_the_bars_only_part_way() {
    let mut shown = [0.0; 7];
    tiro::app::smooth(&mut shown, &[1.0; 7]);
    assert!(shown[3] > 0.0 && shown[3] < 0.5, "{shown:?}");
}

#[cfg(windows)]
#[test]
fn an_alt_shortcut_is_moved_to_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, br#"{"shortcut":"ctrl+alt+space"}"#).unwrap();
    assert_eq!(Settings::load(&path).shortcut, "ctrl+shift+space");
}
