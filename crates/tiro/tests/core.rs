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
fn a_change_to_an_entry_is_appended_and_not_written_over_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let mut h = History::open(&path);
    for id in 1..=3 {
        h.add(entry(id, "uno", false)).unwrap();
    }
    let before = std::fs::read_to_string(&path).unwrap();
    h.update(2, |d| d.used = Some("dos".into())).unwrap();
    let after = std::fs::read_to_string(&path).unwrap();
    // The lines that were there are left as they were: one line more, at the end.
    assert!(after.starts_with(&before));
    assert_eq!(after.lines().count(), 4);
    let h = History::open(&path);
    let all = h.search("", 10);
    // The entry keeps its place, with its last form.
    assert_eq!(all.iter().map(|d| d.id).collect::<Vec<_>>(), [3, 2, 1]);
    assert_eq!(all[1].text(), "dos");
}

#[test]
fn a_removed_entry_stays_removed_and_the_file_is_compacted_when_mostly_stale() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let mut h = History::open(&path);
    h.add(entry(1, "uno", false)).unwrap();
    h.add(entry(2, "dos", false)).unwrap();
    h.remove(1).unwrap();
    let h2 = History::open(&path);
    assert_eq!(h2.search("", 10).iter().map(|d| d.id).collect::<Vec<_>>(), [2]);
    assert_eq!(h2.next_id(), 3);
    // Many changes to one entry: the next start writes the file again, one line per entry.
    for n in 0..200 {
        h.update(2, |d| d.used = Some(format!("dos {n}"))).unwrap();
    }
    assert!(std::fs::read_to_string(&path).unwrap().lines().count() > 200);
    let h3 = History::open(&path);
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
    assert_eq!(h3.search("", 10)[0].text(), "dos 199");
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
fn the_live_text_keeps_what_may_still_change_apart() {
    let mut s = Session::default();
    s.toggle(Polish::Clean, false);
    s.on(&Msg::Event(Event::Text {
        utterance: 1,
        phase: VoicePhase::Live,
        committed: " hola Marta ".into(),
        tentative: "te escribo".into(),
    }));
    assert_eq!(s.live_parts(), ("hola Marta".into(), "te escribo".into()));
    // A new dictation starts with nothing heard.
    s.cancel();
    s.toggle(Polish::Clean, false);
    assert_eq!(s.live_parts(), (String::new(), String::new()));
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
        polish_keep_warm_min: 1,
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
    // A program that does not end in time gives nothing, and the text stands. (Not the
    // engine: it ends when its input closes, having said it is ready or not.)
    let mut idle = if cfg!(windows) {
        let mut ping = std::process::Command::new("ping");
        ping.args(["-n", "6", "127.0.0.1"]);
        ping
    } else {
        let mut sleep = std::process::Command::new("sleep");
        sleep.arg("5");
        sleep
    };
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
        polish_keep_warm_min: 10,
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
    let gpu = asked(serde_json::json!({ "wav": "none.wav", "gpu": "Radeon de prueba", "gpu_mib": 24560 })).unwrap();
    assert_eq!((gpu.name.as_str(), gpu.mib), ("Radeon de prueba", Some(24560)));
    assert_eq!(gpu.memory().as_deref(), Some("24 GB"));
    assert!(gpu.holds_quality());
    // A card of 8 GB cannot hold the quality level's models: it is not offered there.
    let small = asked(serde_json::json!({ "wav": "none.wav", "gpu": "Radeon de prueba", "gpu_mib": 8176 })).unwrap();
    assert!(!small.holds_quality());
    // Memory nobody told: offered, and the engine falls back to the fast models if it must.
    let unknown = asked(serde_json::json!({ "wav": "none.wav", "gpu": "Radeon de prueba" })).unwrap();
    assert_eq!((unknown.mib, unknown.memory(), unknown.holds_quality()), (None, None, true));
    assert!(!gpu.shared && !small.shared);
    // An Apple chip's memory is the Mac's own, shared with everything else: the quality level
    // is offered from 24 GB, not from the 12 GB a card needs.
    let mac = |mib: u64| asked(serde_json::json!({ "wav": "none.wav", "gpu": "Apple M2 Pro", "gpu_mib": mib, "gpu_shared": true })).unwrap();
    assert_eq!((mac(24576).shared, mac(24576).memory().as_deref(), mac(24576).holds_quality()), (true, Some("24 GB"), true));
    assert!(mac(32768).holds_quality());
    assert!(!mac(16384).holds_quality() && !mac(18432).holds_quality());
    assert_eq!(asked(serde_json::json!({ "wav": "none.wav" })), None);
}

#[test]
fn the_first_run_goes_step_by_step_and_stops_at_its_ends() {
    use tiro::setup::Step;
    assert_eq!(Step::ALL.len(), 8);
    // The language comes first: every other step is read in it.
    assert_eq!(Step::ALL[0], Step::Language);
    assert_eq!(Step::Language.next(), Step::Welcome);
    assert_eq!(Step::Welcome.next(), Step::Microphone);
    assert_eq!(Step::Ready.next(), Step::Ready);
    assert_eq!(Step::Language.back(), Step::Language);
    assert_eq!(Step::Download.back(), Step::Models);
    assert_eq!((Step::Text.number(), Step::Text.name()), (5, "Texto"));
}

#[test]
fn the_interface_is_said_in_spanish_or_in_english() {
    use tiro::lang::{Lang, tr_in};
    assert_eq!(tr_in(Lang::Es, "Atrás"), "Atrás");
    assert_eq!(tr_in(Lang::En, "Atrás"), "Back");
    assert_eq!(tr_in(Lang::En, "PASO {} DE {}"), "STEP {} OF {}");
    // A text with no translation stays as it was written.
    assert_eq!(tr_in(Lang::En, "Tiro"), "Tiro");
}

#[test]
fn the_languages_tiro_recognises_are_those_of_its_models() {
    use tiro::lang::{FINAL, SPOKEN};
    let sorted = |codes: &[&'static str]| {
        let mut codes = codes.to_vec();
        codes.sort_unstable();
        codes
    };
    let codes: Vec<&str> = SPOKEN.iter().map(|l| l.0).collect();
    // The first ones are those Parakeet writes the final text of.
    assert_eq!(sorted(&codes[..FINAL]), sorted(&tiro_engine::types::PARAKEET_LANGUAGES));
    let mut once = sorted(&codes);
    once.dedup();
    assert_eq!(once.len(), SPOKEN.len(), "a language is listed twice");
    assert!(SPOKEN.iter().all(|(_, es, en)| !es.is_empty() && !en.is_empty()));
}

#[test]
fn the_interface_language_is_kept_with_the_settings() {
    use tiro::lang::Lang;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    // Settings written before there was a choice take the system's language.
    std::fs::write(&path, br#"{"polish":"format"}"#).unwrap();
    assert_eq!(Settings::load(&path).lang, Lang::system());
    for lang in [Lang::En, Lang::Es] {
        Settings { lang, ..Default::default() }.save(&path).unwrap();
        assert_eq!(Settings::load(&path).lang, lang);
    }
    assert!(std::fs::read_to_string(&path).unwrap().contains(r#""lang": "es""#));
}

#[test]
fn the_first_run_downloads_what_the_choices_need() {
    use tiro::setup::parts;
    use tiro_engine::types::VoicePart::{Polish as P, Quality as Q, Speech as S};
    assert_eq!(parts(Polish::Clean, false, true), [S, P]);
    // "Tal cual" leaves the polish model out: 5 GB less.
    assert_eq!(parts(Polish::Off, false, true), [S]);
    assert_eq!(parts(Polish::Format, true, true), [S, P, Q]);
    // The quality level keeps both fast models to fall back on.
    assert_eq!(parts(Polish::Off, true, true), [S, P, Q]);
    // Never without a dedicated GPU that holds it, whatever the settings say.
    assert_eq!(parts(Polish::Clean, true, false), [S, P]);
}

#[test]
fn sizes_are_said_in_gigabytes_with_a_comma() {
    use tiro::setup::{gb, size};
    use tiro_engine::types::VoicePart;
    assert_eq!(gb(size(VoicePart::Speech)), "1,3 GB");
    assert_eq!(gb(size(VoicePart::Polish)), "5,1 GB");
    assert_eq!(gb(size(VoicePart::Quality)), "8,5 GB");
    assert_eq!(gb(0), "0,0 GB");
}

#[test]
fn the_whole_download_counts_what_is_on_disk_and_what_is_coming() {
    use tiro::setup::{progress, size};
    use tiro_engine::types::VoicePart::{Polish as P, Quality as Q, Speech as S};
    let (s, all) = (size(S), size(S) + size(P) + size(Q));
    assert_eq!(progress(&[S, P, Q], |part| part == S, Some((P, 1_000))), (s + 1_000, all));
    assert_eq!(progress(&[S, P, Q], |_| true, None), (all, all));
    assert_eq!(progress(&[S, P, Q], |_| false, None), (0, all));
    // A part that is coming down but is not wanted any more does not count.
    assert_eq!(progress(&[S], |_| false, Some((Q, 1_000))), (0, s));
}

#[test]
fn the_time_left_is_said_roughly() {
    use tiro::setup::left;
    assert_eq!(left(30_000_000, 1_000_000.0).as_deref(), Some("queda menos de 1 min"));
    assert_eq!(left(60_000_000, 1_000_000.0).as_deref(), Some("queda 1 min"));
    assert_eq!(left(90_000_000, 1_000_000.0).as_deref(), Some("quedan 2 min"));
    assert_eq!(left(6_000_000_000, 10_000_000.0).as_deref(), Some("quedan 10 min"));
    assert_eq!(left(8_000_000_000, 1_000_000.0).as_deref(), Some("quedan 2 h 14 min"));
    // Nothing has come yet: no guess.
    assert_eq!(left(1, 0.0), None);
}

#[cfg(windows)]
#[test]
fn the_free_space_of_a_folder_is_known() {
    let dir = tempfile::tempdir().unwrap();
    assert!(tiro::paths::free_bytes(dir.path()).is_some_and(|free| free > 0));
    // A folder that is not there yet is on the disk of the one above it.
    assert!(tiro::paths::free_bytes(&dir.path().join("models").join("deep")).is_some());
}

#[test]
fn changing_the_shortcut_goes_round_the_ones_offered() {
    use tiro::settings::{DEFAULT_SHORTCUT, SHORTCUTS};
    use tiro::setup::next_shortcut;
    assert_eq!(SHORTCUTS[0], DEFAULT_SHORTCUT);
    assert_eq!(next_shortcut(SHORTCUTS[0]), SHORTCUTS[1]);
    assert_eq!(next_shortcut(SHORTCUTS[2]), SHORTCUTS[0]);
    // One written by hand in the settings file: back to the default.
    assert_eq!(next_shortcut("ctrl+f9"), SHORTCUTS[0]);
}

#[test]
fn a_size_can_be_said_as_the_whole_gigabytes_it_goes_over() {
    assert_eq!(tiro::setup::over(14_900_000_000), "+14 GB");
    assert_eq!(tiro::setup::over(6_400_000_000), "+6 GB");
}

#[test]
fn a_download_stopped_keeps_showing_how_far_it_got() {
    use tiro::app::Download;
    use tiro_engine::types::VoicePart::{Polish, Speech};
    let at = |part, done, total| Some(Download { part, done, total });
    // Paused: nothing comes, what had come stays.
    assert_eq!(tiro::setup::coming(None, at(Speech, 600, 1300)), at(Speech, 600, 1300));
    // Resumed: what had come stays until the part says where it is.
    assert_eq!(tiro::setup::coming(at(Speech, 0, 0), at(Speech, 600, 1300)), at(Speech, 600, 1300));
    assert_eq!(tiro::setup::coming(at(Speech, 700, 1300), at(Speech, 600, 1300)), at(Speech, 700, 1300));
    // Another part coming is the news.
    assert_eq!(tiro::setup::coming(at(Polish, 0, 0), at(Speech, 600, 1300)), at(Polish, 0, 0));
    assert_eq!(tiro::setup::coming(None, None), None);
}

#[test]
fn the_changes_to_a_review_go_back_and_forth_and_a_new_one_drops_what_was_ahead() {
    use tiro::dictation::Changes;
    let mut c = Changes::default();
    assert!(!c.can_undo() && !c.can_redo());
    assert_eq!(c.undo("a".into()), None);
    c.made("a".into());
    c.made("b".into());
    // Shown now: "c". Back twice, forward once.
    assert_eq!(c.undo("c".into()).as_deref(), Some("b"));
    assert_eq!(c.undo("b".into()).as_deref(), Some("a"));
    assert!(!c.can_undo() && c.can_redo());
    assert_eq!(c.redo("a".into()).as_deref(), Some("b"));
    assert!(c.can_undo() && c.can_redo());
    // A new change from "b" (typed by hand meanwhile: "b2") drops "c".
    c.made("b2".into());
    assert!(!c.can_redo());
    assert_eq!(c.undo("d".into()).as_deref(), Some("b2"));
    c.clear();
    assert!(!c.can_undo() && !c.can_redo());
}

#[test]
fn the_polish_lines_fit_the_pill_in_both_languages() {
    use tiro::ui::phrases::{MAX_CHARS, PHRASES};
    for (es, en) in PHRASES {
        assert!(es.chars().count() <= MAX_CHARS, "too long: {es}");
        assert!(en.chars().count() <= MAX_CHARS, "too long: {en}");
    }
    for side in [0, 1] {
        let mut lines: Vec<&str> = PHRASES.iter().map(|p| if side == 0 { p.0 } else { p.1 }).collect();
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), PHRASES.len(), "a line is listed twice");
    }
}

#[test]
fn no_polish_line_comes_back_until_all_have_been_shown() {
    use tiro::ui::phrases::{Deck, PHRASES};
    for seed in 1..50 {
        let mut deck = Deck::seeded(seed);
        let mut last = None;
        for _ in 0..3 {
            let round: Vec<usize> = (0..PHRASES.len()).map(|_| deck.draw()).collect();
            let mut seen = round.clone();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), PHRASES.len(), "a line came back within a round");
            // Across rounds the line just shown is never the next one.
            assert_ne!(Some(round[0]), last);
            last = round.last().copied();
        }
    }
}
