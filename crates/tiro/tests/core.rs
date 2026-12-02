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
        audio: false,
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
fn a_microphone_that_sends_nothing_is_said_so() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    s.toggle(Polish::Clean, false);
    let silent = Msg::Event(Event::State {
        state: VoiceState::Cancelled,
        reason: Some(VoiceFailure::SilentMicrophone),
        message: None,
    });
    assert!(matches!(s.on(&silent), Some(Outcome::Failed { message, .. }) if message.contains("no envía sonido")));
    assert_eq!(s.phase, Phase::Idle);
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
        best: false,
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

#[test]
fn a_kept_audio_is_transcribed_again_and_a_slow_program_is_ended() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.wav");
    wav(&clip, 0.5);
    let script = dir.path().join("script.json");
    std::fs::write(&script, serde_json::json!({ "wav": clip, "final": "texto recuperado" }).to_string()).unwrap();
    let mut cmd = std::process::Command::new(scripted_engine());
    cmd.arg("--home").arg(dir.path()).arg("--transcribe").arg(&clip);
    cmd.env("TIRO_TEST_VOICE_SCRIPT", &script);
    let text = tiro::engine::run_piped(&mut cmd, dir.path(), "", Duration::from_secs(20));
    assert_eq!(text.as_deref(), Some("texto recuperado"));
    // A program that does not end in time gives nothing, and the text stands.
    let mut idle = std::process::Command::new(scripted_engine());
    idle.arg("--home").arg(dir.path()).env("TIRO_TEST_VOICE_SCRIPT", &script);
    let started = Instant::now();
    assert_eq!(tiro::engine::run_piped(&mut idle, dir.path(), "", Duration::from_millis(300)), None);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn old_dictations_leave_the_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let mut h = History::open(&path);
    for id in 1..=4 {
        h.add(entry(id, "texto", false)).unwrap();
    }
    assert_eq!(h.prune(3000), [1, 2]);
    assert!(h.prune(3000).is_empty());
    let ids: Vec<u64> = History::open(&path).search("", 10).iter().map(|d| d.id).collect();
    assert_eq!(ids, [4, 3]);
}

/// Touches the machine's speakers for half a second, so it runs only when asked for
/// (`cargo test -p tiro -- --ignored`).
#[test]
#[ignore]
fn the_speakers_are_muted_and_given_back() {
    use tiro::sound::{self, Cue};
    // Muted by the owner already: nothing to try.
    if sound::muted().expect("the sound system answers") {
        return;
    }
    sound::play(Cue::Start);
    std::thread::sleep(Duration::from_millis(200));
    sound::mute();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(sound::muted(), Some(true));
    sound::unmute();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(sound::muted(), Some(false));
    sound::play(Cue::Stop);
    std::thread::sleep(Duration::from_millis(200));
}

fn launch(best: bool) -> Launch {
    Launch {
        exe: "tiro-engine".into(),
        home: "home".into(),
        runtime: "runtime".into(),
        device: None,
        keep_warm_min: 10,
        best,
        env: Vec::new(),
    }
}

#[test]
fn the_quality_level_is_asked_of_the_engine_only_when_chosen() {
    let args = |best| launch(best).args();
    let chosen = args(true);
    assert_eq!(&chosen[chosen.len() - 2..], ["--quality", "best"]);
    assert!(!args(false).iter().any(|a| a == "--quality"));
    assert!(!Settings::default().best_quality, "the fast level is the default");
}

#[test]
fn the_dedicated_gpu_is_asked_of_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.json");
    let asked = |script_json: serde_json::Value| {
        std::fs::write(&script, script_json.to_string()).unwrap();
        let mut l = launch(false);
        l.exe = scripted_engine();
        l.home = dir.path().to_path_buf();
        l.env = vec![("TIRO_TEST_VOICE_SCRIPT".into(), script.display().to_string())];
        tiro::engine::dedicated_gpu(&l)
    };
    assert_eq!(
        asked(serde_json::json!({ "wav": "none.wav", "gpu": "Radeon de prueba" })).as_deref(),
        Some("Radeon de prueba")
    );
    assert_eq!(asked(serde_json::json!({ "wav": "none.wav" })), None);
}
