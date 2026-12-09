//! The worker process end to end: the built `tiro-engine` binary, scripted through
//! `TIRO_TEST_VOICE_SCRIPT` (see `tiro_engine::worker` for the script's shape).

use tiro_engine::types::{VoiceFailure, VoicePhase, VoiceState};
use tiro_engine::wire::{Command, Event};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as Process, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_tiro-engine");
const LIMIT: Duration = Duration::from_secs(15);

/// Writes `pcm` as a 16 kHz mono 16-bit WAV file.
fn write_wav(path: &Path, pcm: &[i16]) {
    let data_len = (pcm.len() * 2) as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&16_000u32.to_le_bytes());
    b.extend_from_slice(&32_000u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// `blocks` blocks of 160 ms and then `extra` samples; block `i` holds the constant
/// `(i + 1) * 1000`, which the echo streamer reads back as the token `i + 1`.
fn marked_wav(path: &Path, blocks: usize, extra: usize) {
    let pcm: Vec<i16> = (0..blocks)
        .flat_map(|i| std::iter::repeat_n(((i + 1) * 1_000) as i16, 2_560))
        .chain(std::iter::repeat_n(((blocks + 1) * 1_000) as i16, extra))
        .collect();
    write_wav(path, &pcm);
}

struct Worker {
    child: Child,
    stdin: Option<ChildStdin>,
    events: mpsc::Receiver<Event>,
    seen: Vec<Event>,
    _dir: tempfile::TempDir,
}

/// Starts the worker with `script` (its `wav` defaults to a marked clip of `blocks` blocks).
fn spawn(script: serde_json::Value, extra: &[&str]) -> Worker {
    spawn_with(script, extra, (10, 0))
}

fn spawn_with(script: serde_json::Value, extra: &[&str], clip: (usize, usize)) -> Worker {
    spawn_in(tempfile::tempdir().unwrap(), script, extra, clip)
}

/// [`spawn_with`] in `dir`, whose `home` folder is the worker's.
fn spawn_in(
    dir: tempfile::TempDir,
    mut script: serde_json::Value,
    extra: &[&str],
    clip: (usize, usize),
) -> Worker {
    let wav = dir.path().join("clip.wav");
    marked_wav(&wav, clip.0, clip.1);
    if script.get("wav").is_none() {
        script["wav"] = json!(wav);
    }
    let script_path = dir.path().join("script.json");
    std::fs::write(&script_path, script.to_string()).unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut child = Process::new(EXE)
        .arg("--home")
        .arg(&home)
        .arg("--runtime")
        .arg(dir.path().join("runtime"))
        .args(extra)
        .env("TIRO_HOME", &home)
        .env("TIRO_TEST_VOICE_SCRIPT", &script_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().unwrap();
    let (tx, events) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { return };
            let event: Event = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("stdout carries a non-event line {line:?}: {e}"));
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    Worker {
        child,
        stdin,
        events,
        seen: Vec::new(),
        _dir: dir,
    }
}

impl Worker {
    fn send(&mut self, command: Command) {
        let mut line = serde_json::to_string(&command).unwrap();
        line.push('\n');
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }

    fn start(&mut self, utterance: u64, polish: bool) {
        self.send(Command::Start {
            utterance,
            project: None,
            polish,
            format: true,
            terms: vec![],
        });
    }

    /// Waits for an event that `want` accepts; every event read is kept in `seen`.
    fn wait(&mut self, what: &str, want: impl Fn(&Event) -> bool) -> Event {
        let end = Instant::now() + LIMIT;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(event) => {
                    self.seen.push(event.clone());
                    if want(&event) {
                        return event;
                    }
                }
                Err(e) => panic!("no {what} ({e:?}); seen {:#?}", self.seen),
            }
        }
    }

    fn wait_state(&mut self, state: VoiceState) -> Event {
        self.wait(&format!("{state:?}"), |e| is_state(e, state))
    }

    /// Waits for the process to exit, at most `limit`.
    fn exit(&mut self, limit: Duration) -> Option<ExitStatus> {
        let end = Instant::now() + limit;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The events read so far, then whatever arrives until the stream ends or `limit` passes.
    fn drain(&mut self, limit: Duration) -> Vec<Event> {
        let end = Instant::now() + limit;
        while let Ok(event) = self
            .events
            .recv_timeout(end.saturating_duration_since(Instant::now()))
        {
            self.seen.push(event);
        }
        self.seen.clone()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Our own child, by its handle.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn is_state(e: &Event, want: VoiceState) -> bool {
    matches!(e, Event::State { state, .. } if *state == want)
}

fn is_text(e: &Event, want: VoicePhase) -> bool {
    matches!(e, Event::Text { phase, .. } if *phase == want)
}

fn committed(e: &Event) -> String {
    match e {
        Event::Text { committed, .. } => committed.clone(),
        other => panic!("not a text: {other:?}"),
    }
}

fn states(events: &[Event]) -> Vec<VoiceState> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::State { state, .. } => Some(*state),
            _ => None,
        })
        .collect()
}

fn failure(e: &Event) -> Option<VoiceFailure> {
    match e {
        Event::State { reason, .. } => *reason,
        _ => None,
    }
}

#[test]
fn start_stop_emits_live_final_done() {
    let mut w = spawn(
        json!({ "live": [["", "hel"], ["hello", " wor"]], "final": "hello world" }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(7, false);
    w.wait_state(VoiceState::Listening);
    let live = w.wait("live text", |e| is_text(e, VoicePhase::Live));
    assert!(matches!(live, Event::Text { utterance: 7, .. }));
    w.wait("a level", |e| matches!(e, Event::Level { .. }));
    w.send(Command::Stop);
    let fin = w.wait("final text", |e| is_text(e, VoicePhase::Final));
    assert_eq!(committed(&fin), "hello world");
    assert!(matches!(fin, Event::Text { utterance: 7, .. }));
    w.wait_state(VoiceState::Done);
    let states = states(&w.seen);
    assert_eq!(
        states,
        [
            VoiceState::Listening,
            VoiceState::Transcribing,
            VoiceState::Done
        ]
    );
    // No level once the microphone is closed.
    let after_stop = w
        .seen
        .iter()
        .skip_while(|e| !is_state(e, VoiceState::Transcribing))
        .any(|e| matches!(e, Event::Level { .. }));
    assert!(!after_stop, "{:#?}", w.seen);
}

#[test]
fn start_before_ready_is_not_lost() {
    let mut w = spawn(
        json!({ "echo": true, "final": "x", "load_delay_ms": 500 }),
        &[],
    );
    // Pressed before the models are loaded: nothing waits for Ready.
    w.start(1, false);
    w.wait_state(VoiceState::Preparing);
    w.wait("ready", |e| *e == Event::Ready);
    w.wait_state(VoiceState::Listening);
    let first = w.wait("live text", |e| is_text(e, VoicePhase::Live));
    // The first live text covers the clip's first block, heard while the models loaded.
    assert_eq!(committed(&first).split(' ').next(), Some("1"), "{first:?}");
    // And every block reaches the streamer, in order.
    let all = w.wait("live text of every block", |e| {
        is_text(e, VoicePhase::Live) && committed(e).ends_with(" 10")
    });
    assert_eq!(committed(&all), "1 2 3 4 5 6 7 8 9 10");
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    assert_eq!(
        states(&w.seen)[..2],
        [VoiceState::Preparing, VoiceState::Listening]
    );
}

#[test]
fn stop_keeps_the_tail_of_the_audio() {
    // Half a block more than 3 blocks: the half reaches the streamer padded with silence.
    let mut w = spawn_with(json!({ "echo": true, "final": "x" }), &[], (3, 1_280));
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait("live text of the third block", |e| {
        is_text(e, VoicePhase::Live) && committed(e).ends_with(" 3")
    });
    // Let the clip play to its end, then stop.
    std::thread::sleep(Duration::from_millis(400));
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    let live: Vec<String> = w
        .seen
        .iter()
        .filter(|e| is_text(e, VoicePhase::Live))
        .map(committed)
        .collect();
    assert_eq!(live.last().map(String::as_str), Some("1 2 3 4"), "{live:?}");
}

#[test]
fn keep_warm_exits() {
    let mut w = spawn(
        json!({ "live": [["a", ""]], "final": "a" }),
        &["--keep-warm", "1"],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    // A dictation puts the deadline off for as long as it lasts.
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(w.exit(Duration::ZERO).is_none(), "exited while listening");
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    let done = Instant::now();
    let status = w.exit(Duration::from_secs(10)).expect("the worker exits");
    assert!(status.success(), "{status:?}");
    assert!(
        done.elapsed() >= Duration::from_millis(800),
        "{:?}",
        done.elapsed()
    );
}

#[test]
fn the_files_of_models_no_longer_used_are_removed_at_start() {
    // An update that changes a model leaves the old file on disk (4.98 GB of the polish
    // model of 0.18.6): it goes before the models load.
    use tiro_engine::manifest::{models_dir, OBSOLETE};
    let dir = tempfile::tempdir().unwrap();
    let models = models_dir(&dir.path().join("home"));
    std::fs::create_dir_all(&models).unwrap();
    std::fs::write(models.join(OBSOLETE[0]), b"old").unwrap();
    std::fs::write(models.join("kept.gguf"), b"kept").unwrap();
    let mut w = spawn_in(dir, json!({ "live": [["a", ""]], "final": "a" }), &[], (10, 0));
    w.wait("ready", |e| *e == Event::Ready);
    assert!(!models.join(OBSOLETE[0]).exists());
    assert!(models.join("kept.gguf").exists());
}

#[test]
fn keep_warm_exits_after_ready_without_a_dictation() {
    // A worker started by `voice_prepare` that is never used must not stay forever.
    let mut w = spawn(
        json!({ "live": [["a", ""]], "final": "a", "load_delay_ms": 600 }),
        &["--keep-warm", "1"],
    );
    // Loading is not idling: the deadline is armed only once the models are ready.
    w.wait("ready", |e| *e == Event::Ready);
    let ready = Instant::now();
    let status = w.exit(Duration::from_secs(10)).expect("the worker exits");
    assert!(status.success(), "{status:?}");
    assert!(
        ready.elapsed() >= Duration::from_millis(800),
        "{:?}",
        ready.elapsed()
    );
}

#[test]
fn prepare_does_not_put_off_keep_warm() {
    let mut w = spawn(
        json!({ "live": [["a", ""]], "final": "a" }),
        &["--keep-warm", "2"],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    w.send(Command::Cancel);
    w.wait_state(VoiceState::Cancelled);
    let done = Instant::now();
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(500));
        w.send(Command::Prepare { project: None, polish: false });
    }
    let status = w.exit(Duration::from_secs(10)).expect("the worker exits");
    assert!(status.success());
    assert!(
        done.elapsed() < Duration::from_millis(3_500),
        "{:?}",
        done.elapsed()
    );
}

#[test]
fn stdin_eof_exits() {
    let mut w = spawn(json!({ "final": "a" }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    w.stdin = None;
    let status = w.exit(Duration::from_secs(10)).expect("the worker exits");
    assert!(status.success(), "{status:?}");
}

#[test]
fn shutdown_exits() {
    let mut w = spawn(json!({ "final": "a" }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.send(Command::Shutdown);
    let status = w.exit(Duration::from_secs(10)).expect("the worker exits");
    assert!(status.success(), "{status:?}");
}

#[test]
fn cancel_mid_listen() {
    let mut w = spawn(json!({ "live": [["one", ""]], "final": "one" }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(3, false);
    w.wait_state(VoiceState::Listening);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Cancel);
    w.wait_state(VoiceState::Cancelled);
    let events = w.drain(Duration::from_millis(500));
    assert!(!events.iter().any(|e| is_text(e, VoicePhase::Final)));
    let after = events
        .iter()
        .skip_while(|e| !is_state(e, VoiceState::Cancelled))
        .skip(1)
        .count();
    assert_eq!(after, 0, "{events:#?}");
    // The worker takes the next dictation.
    w.start(4, false);
    w.wait_state(VoiceState::Listening);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
}

#[test]
fn a_dictation_with_nothing_said_ends_cancelled_with_no_speech() {
    let mut w = spawn(json!({ "final": "words" }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait_state(VoiceState::Listening);
    w.send(Command::Stop);
    let end = w.wait_state(VoiceState::Cancelled);
    assert!(
        matches!(
            end,
            Event::State {
                reason: Some(VoiceFailure::NoSpeech),
                message: None,
                ..
            }
        ),
        "{end:?}"
    );
    assert!(!states(&w.seen).contains(&VoiceState::Transcribing));
    assert!(!w.seen.iter().any(|e| is_text(e, VoicePhase::Final)));
}

#[test]
fn cancel_while_preparing() {
    let mut w = spawn(json!({ "final": "a", "load_delay_ms": 800 }), &[]);
    w.start(1, false);
    w.wait_state(VoiceState::Preparing);
    w.send(Command::Cancel);
    w.wait_state(VoiceState::Cancelled);
    w.wait("ready", |e| *e == Event::Ready);
    let events = w.drain(Duration::from_millis(500));
    assert!(!events.iter().any(|e| is_state(e, VoiceState::Listening)));
}

#[test]
fn capture_failure_reports_microphone_denied() {
    let mut w = spawn(
        json!({ "final": "a", "open_failure": "microphone_denied" }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    let failed = w.wait_state(VoiceState::Failed);
    assert_eq!(failure(&failed), Some(VoiceFailure::MicrophoneDenied));
    assert!(!w.seen.iter().any(|e| is_state(e, VoiceState::Listening)));
}

#[test]
fn microphone_lost_mid_listen_goes_on_with_another() {
    let mut w = spawn(
        json!({ "final": "a",
                "capture_error": { "after_ms": 400, "failure": "no_microphone", "streams": 1 } }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    // Well past the loss at 400 ms, the dictation still hears: levels come from the new
    // stream, and it never failed.
    let since = Instant::now();
    while since.elapsed() < Duration::from_millis(1_000) {
        w.wait("a level", |e| matches!(e, Event::Level { .. }));
    }
    assert!(!w.seen.iter().any(|e| is_state(e, VoiceState::Failed)));
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
}

#[test]
fn microphone_lost_with_none_left_fails_at_once() {
    let mut w = spawn(
        json!({ "final": "a",
                "capture_error": { "after_ms": 400, "failure": "no_microphone",
                                   "then_open_failure": "no_microphone" } }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    let failed = w.wait_state(VoiceState::Failed);
    assert_eq!(failure(&failed), Some(VoiceFailure::NoMicrophone));
}

#[test]
fn microphone_lost_mid_listen_fails_the_utterance() {
    // Every stream is lost: after a bounded number of other microphones, it ends.
    let mut w = spawn(
        json!({ "final": "a", "capture_error": { "after_ms": 400, "failure": "no_microphone" } }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    let failed = w.wait_state(VoiceState::Failed);
    assert_eq!(failure(&failed), Some(VoiceFailure::NoMicrophone));
    // The next dictation opens the microphone again.
    w.start(2, false);
    w.wait_state(VoiceState::Listening);
}

#[test]
fn missing_models_fail_every_start() {
    let mut w = spawn(json!({ "final": "a", "load_failure": "no models" }), &[]);
    let failed = w.wait_state(VoiceState::Failed);
    assert_eq!(failure(&failed), Some(VoiceFailure::ModelsMissing));
    w.start(1, false);
    w.seen.clear();
    let again = w.wait_state(VoiceState::Failed);
    assert_eq!(failure(&again), Some(VoiceFailure::ModelsMissing));
    assert!(!w.seen.contains(&Event::Ready));
}

#[test]
fn polish_uses_the_owner_glossary() {
    let text = "please open the argoz settings page now";
    let polished = "please open the Argoz settings page now";
    let script = json!({ "live": [[text, ""]], "final": text, "polished": polished });
    let mut w = spawn(script.clone(), &["--glossary", "Argoz, Flutter"]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait_state(VoiceState::Listening);
    // The polisher starts on a thread at the first dictation that asks for it; the scripted
    // one is up long before the first block is heard.
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    let out = w.wait("polished text", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(committed(&out), polished);
    w.wait_state(VoiceState::Done);
    assert!(states(&w.seen).contains(&VoiceState::Polishing));

    // Without `polish`, the same dictation is not polished.
    w.seen.clear();
    w.start(2, false);
    w.wait_state(VoiceState::Listening);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    assert!(!states(&w.seen).contains(&VoiceState::Polishing));
    assert!(!w.seen.iter().any(|e| is_text(e, VoicePhase::Polished)));
}

#[test]
fn glossary_of_the_prepared_project_reaches_the_polisher() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"zorblax\"\n",
    )
    .unwrap();
    let git = |args: &[&str]| {
        Process::new("git")
            .args(args)
            .current_dir(project.path())
            .output()
            .unwrap()
    };
    git(&["init", "-q"]);
    git(&["add", "Cargo.toml"]);
    let text = "build the sorblax crate today please";
    let polished = "build the zorblax crate today please";
    let mut w = spawn(
        json!({ "live": [[text, ""]], "final": text, "polished": polished }),
        &[],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.send(Command::Prepare {
        project: Some(project.path().to_path_buf()),
        polish: false,
    });
    // The glossary is built on a thread: give it a moment, as the owner's focus would.
    std::thread::sleep(Duration::from_millis(1_500));
    w.send(Command::Start {
        utterance: 1,
        project: Some(project.path().to_path_buf()),
        polish: true,
        format: true,
        terms: vec![],
    });
    w.wait_state(VoiceState::Listening);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    let out = w.wait("polished text", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(committed(&out), polished);
}

#[test]
fn list_devices_prints_one_per_line() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.json");
    std::fs::write(
        &script,
        json!({ "wav": "none.wav", "devices": ["Mic A", "Mic B"] }).to_string(),
    )
    .unwrap();
    let out = Process::new(EXE)
        .arg("--list-devices")
        .env("TIRO_TEST_VOICE_SCRIPT", &script)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "Mic A\nMic B\n");
}

/// Another program that takes every CPU must not hold a dictation back for minutes: at the
/// priority of the other programs the text of 16 s of audio had not come five minutes after
/// the stop; above it, it came within half a minute.
#[cfg(windows)]
#[test]
fn the_worker_runs_above_the_other_programs() {
    use std::os::windows::io::AsRawHandle;
    extern "system" {
        fn GetPriorityClass(process: *mut std::ffi::c_void) -> u32;
    }
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
    let mut w = spawn(json!({ "final": "hola" }), &[]);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    // SAFETY: the handle of a child this test holds.
    let class = unsafe { GetPriorityClass(w.child.as_raw_handle().cast()) };
    assert_eq!(class, ABOVE_NORMAL_PRIORITY_CLASS);
}

#[test]
fn the_dedicated_gpu_is_named_when_asked_and_nothing_is_printed_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let asked = |script: serde_json::Value| {
        let path = dir.path().join("script.json");
        std::fs::write(&path, script.to_string()).unwrap();
        let out = Process::new(EXE)
            .arg("--gpu")
            .env("TIRO_TEST_VOICE_SCRIPT", &path)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(asked(json!({ "wav": "none.wav", "gpu": "Radeon de prueba" })), "Radeon de prueba\n");
    assert_eq!(asked(json!({ "wav": "none.wav" })), "");
    // Its memory follows on a line of its own when the polish server tells it.
    assert_eq!(
        asked(json!({ "wav": "none.wav", "gpu": "Radeon de prueba", "gpu_mib": 24560 })),
        "Radeon de prueba\n24560\n"
    );
    // An Apple chip's memory is the computer's own, which a third line says.
    assert_eq!(
        asked(json!({ "wav": "none.wav", "gpu": "Apple M2 Pro", "gpu_mib": 24576, "gpu_shared": true })),
        "Apple M2 Pro\n24576\nshared\n"
    );
}

#[test]
fn an_apple_chip_is_named_with_the_memory_of_its_mac() {
    use tiro_engine::worker::apple_chip;
    // `sysctl -n machdep.cpu.brand_string hw.memsize`: the chip, then the memory in bytes.
    assert_eq!(apple_chip("Apple M2 Pro\n25769803776\n"), Some(("Apple M2 Pro".to_string(), 24576)));
    assert_eq!(apple_chip("Apple M1\n17179869184\n"), Some(("Apple M1".to_string(), 16384)));
    // An Intel Mac has no such chip, and nothing is said of what was not understood.
    assert_eq!(apple_chip("Intel(R) Core(TM) i7-9750H CPU @ 2.60GHz\n17179869184\n"), None);
    assert_eq!(apple_chip("Apple M1\n"), None);
    assert_eq!(apple_chip(""), None);
}

#[test]
fn a_mac_takes_the_quality_level_from_24_gb_of_memory() {
    use tiro_engine::worker::takes_quality;
    // A card's memory is its own: whether the models fit is found by loading them.
    assert!(takes_quality(false, Some(8176)) && takes_quality(false, None));
    // A Mac's is one for the system, the apps and the models, and nothing fails when it is short.
    assert!(takes_quality(true, Some(24576)) && takes_quality(true, Some(32768)));
    assert!(!takes_quality(true, Some(16384)) && !takes_quality(true, Some(18432)));
    assert!(!takes_quality(true, None));
}

/// The first run shows that Tiro hears before any model is downloaded.
#[test]
fn the_meter_reports_the_bands_heard_with_no_model_until_its_input_closes() {
    let mut w = spawn(json!({ "load_failure": "no models" }), &["--meter"]);
    w.wait("the bands", |e| matches!(e, Event::Bands { .. }));
    assert!(!w.seen.iter().any(|e| matches!(e, Event::State { .. } | Event::Ready)));
    drop(w.stdin.take());
    assert!(w.exit(Duration::from_secs(5)).is_some_and(|s| s.success()));
}

#[test]
fn without_a_script_missing_models_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let home: PathBuf = dir.path().join("home");
    let mut child = Process::new(EXE)
        .arg("--home")
        .arg(&home)
        .arg("--runtime")
        .arg(dir.path().join("runtime"))
        .env("TIRO_HOME", &home)
        .env_remove("TIRO_TEST_VOICE_SCRIPT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let _ = child.kill();
    let _ = child.wait();
    let event: Event = serde_json::from_str(&line).unwrap();
    assert_eq!(failure(&event), Some(VoiceFailure::ModelsMissing), "{line}");
}

#[test]
fn a_bad_argument_is_refused() {
    let out = Process::new(EXE).arg("--nonsense").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn a_scripted_crash_ends_the_process_mid_listen() {
    let mut w = spawn(json!({ "final": "a", "crash_after_blocks": 2 }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait_state(VoiceState::Listening);
    let status = w.exit(Duration::from_secs(10)).expect("the worker dies");
    assert!(!status.success());
    let events = w.drain(Duration::from_millis(200));
    assert!(!events.iter().any(|e| is_state(e, VoiceState::Done)));
}

/// The answer to the `Polish` numbered `request`.
fn polished(w: &mut Worker, request: u64) -> Option<String> {
    match w.wait(
        "its polish",
        |e| matches!(e, Event::Polished { request: r, .. } if *r == request),
    ) {
        Event::Polished { text, .. } => text,
        _ => unreachable!(),
    }
}

#[test]
fn a_text_said_elsewhere_is_polished_behind_the_dictations_guard() {
    let answer = "Hello there, big world.";
    let mut w = spawn(json!({ "final": "unused", "polished": answer }), &[]);
    w.send(Command::Polish {
        request: 1,
        text: "um hello there big world".into(),
        project: None,
        typed: false,
    });
    assert_eq!(polished(&mut w, 1).as_deref(), Some(answer));
    // The same answer to another text is thrown out, as a dictation's would be.
    w.send(Command::Polish {
        request: 2,
        text: "can you check why the build is failing on windows".into(),
        project: None,
        typed: false,
    });
    assert_eq!(polished(&mut w, 2), None);
}

#[test]
fn a_text_said_elsewhere_stands_without_a_polish_model() {
    let mut w = spawn(json!({ "final": "unused" }), &[]);
    w.send(Command::Polish {
        request: 7,
        text: "hello world".into(),
        project: None,
        typed: false,
    });
    assert_eq!(polished(&mut w, 7), None);
}

#[test]
fn the_pcs_next_dictation_does_not_wait_behind_a_phones_polish() {
    let text = "please open the argoz settings page now";
    let answer = "please open the Argoz settings page now";
    let script = json!({ "live": [[text, ""]], "final": text, "polished": answer,
        "polish_delay_ms": 300 });
    let mut w = spawn(script, &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    for request in [1, 2] {
        w.send(Command::Polish {
            request,
            text: text.into(),
            project: None,
            typed: false,
        });
    }
    // The PC stops, and starts again right away.
    w.send(Command::Stop);
    w.start(2, true);
    let own = w.wait("the dictation's polish", |e| {
        is_text(e, VoicePhase::Polished)
    });
    assert_eq!(committed(&own), answer, "its polish is not cut");
    w.wait_state(VoiceState::Listening);
    let listening = w.seen.len() - 1;
    w.send(Command::Stop);
    assert_eq!(polished(&mut w, 1).as_deref(), Some(answer));
    assert_eq!(polished(&mut w, 2).as_deref(), Some(answer));
    let second = w
        .seen
        .iter()
        .position(|e| matches!(e, Event::Polished { request: 2, .. }))
        .unwrap();
    assert!(listening < second, "{:#?}", w.seen);
}

#[test]
fn a_text_said_elsewhere_waits_for_the_dictation_and_does_not_cut_its_polish() {
    let text = "please open the argoz settings page now";
    let answer = "please open the Argoz settings page now";
    let script = json!({ "live": [[text, ""]], "final": text, "polished": answer });
    let mut w = spawn(script, &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    // Said on a phone while the PC listens, then the PC stops.
    w.send(Command::Polish {
        request: 1,
        text: text.into(),
        project: None,
        typed: false,
    });
    w.send(Command::Stop);
    let phone = polished(&mut w, 1);
    assert_eq!(phone.as_deref(), Some(answer));
    let at = |w: &Worker, want: &dyn Fn(&Event) -> bool| w.seen.iter().position(want);
    let dictation = at(&w, &|e| is_text(e, VoicePhase::Polished)).expect("the dictation's polish");
    let done = at(&w, &|e| is_state(e, VoiceState::Done)).expect("the dictation's end");
    let phone_at = at(&w, &|e| matches!(e, Event::Polished { .. })).unwrap();
    assert_eq!(committed(&w.seen[dictation]), answer, "its polish stays");
    assert!(dictation < phone_at && done < phone_at, "{:#?}", w.seen);
}

#[test]
fn a_stop_before_the_polisher_is_up_waits_for_it() {
    let text = "please open the settings page now and check the theme";
    let answer = "Please open the settings page now and check the theme.";
    let script = json!({ "live": [[text, ""]], "final": text, "polished": answer,
        "polish_start_ms": 1500 });
    let mut w = spawn(script, &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    let polished = w.wait("the polish", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(committed(&polished), answer);
    w.wait_state(VoiceState::Done);
}

#[test]
fn the_final_text_does_not_wait_for_the_polisher_to_start() {
    let text = "please open the settings page now and check the theme";
    let answer = "Please open the settings page now and check the theme.";
    let script = json!({ "live": [[text, ""]], "final": text, "polished": answer,
        "polish_start_ms": 1500 });
    let mut w = spawn(script, &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    let stopped = Instant::now();
    w.send(Command::Stop);
    w.wait("the final text", |e| is_text(e, VoicePhase::Final));
    let took = stopped.elapsed();
    assert!(took < Duration::from_millis(900), "the final text took {took:?}");
    let polished = w.wait("the polish", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(committed(&polished), answer);
    w.wait_state(VoiceState::Done);
}

#[test]
fn the_quality_level_is_an_argument() {
    use tiro_engine::worker::parse;
    let args = |extra: &[&str]| {
        let mut all = vec!["--home".to_string(), "h".to_string()];
        all.extend(extra.iter().map(|s| s.to_string()));
        parse(all.into_iter())
    };
    assert!(!args(&[]).unwrap().best);
    assert!(args(&["--quality", "best"]).unwrap().best);
    assert!(!args(&["--quality", "fast"]).unwrap().best);
    assert!(args(&["--quality", "other"]).is_err());
    assert_eq!(
        args(&["--install", "quality"]).unwrap().install,
        Some(tiro_engine::types::VoicePart::Quality)
    );
}

const TEXT: &str = "please open the settings page now and check the theme";
const ANSWER: &str = "Please open the settings page now and check the theme.";

/// The lines of `file`, 0 when it is not there.
fn lines(file: &Path) -> usize {
    std::fs::read_to_string(file).map(|t| t.lines().count()).unwrap_or(0)
}

/// Waits until `file` has `n` lines, at most `limit`.
fn wait_lines(file: &Path, n: usize, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if lines(file) >= n {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn prepare_with_polish_starts_the_polisher_before_any_dictation() {
    let dir = tempfile::tempdir().unwrap();
    let starts = dir.path().join("starts");
    let mut w = spawn(json!({ "live": [[TEXT, ""]], "final": TEXT, "polished": ANSWER, "polish_starts": starts }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.send(Command::Prepare { project: None, polish: false });
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(lines(&starts), 0, "a Prepare without polish leaves the polisher down");
    w.send(Command::Prepare { project: None, polish: true });
    assert!(wait_lines(&starts, 1, Duration::from_secs(5)), "the polisher did not start");
    // The dictation that follows takes the polisher that is up: no second start.
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    w.wait("polished", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(lines(&starts), 1);
}

#[test]
fn the_polisher_stops_after_its_own_keep_warm_and_the_worker_stays() {
    let dir = tempfile::tempdir().unwrap();
    let starts = dir.path().join("starts");
    let mut w = spawn(
        json!({ "live": [[TEXT, ""]], "final": TEXT, "polished": ANSWER, "polish_starts": starts }),
        &["--keep-warm", "30", "--polish-keep-warm", "1"],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.send(Command::Prepare { project: None, polish: true });
    assert!(wait_lines(&starts, 1, Duration::from_secs(5)));
    // Past the polisher's keep-warm time, not the worker's.
    std::thread::sleep(Duration::from_millis(2_500));
    assert!(w.child.try_wait().unwrap().is_none(), "the worker left with the polisher");
    w.start(1, true);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    w.send(Command::Stop);
    w.wait("polished", |e| is_text(e, VoicePhase::Polished));
    assert_eq!(lines(&starts), 2, "the polisher was not started again");
}

#[test]
fn a_waiting_worker_leaves_when_the_system_needs_its_memory_and_not_while_it_dictates() {
    let dir = tempfile::tempdir().unwrap();
    let pressure = dir.path().join("pressure");
    let mut w = spawn(
        json!({ "live": [[TEXT, ""]], "final": TEXT, "pressure_file": pressure }),
        &["--keep-warm", "60"],
    );
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    std::fs::write(&pressure, b"locked").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(w.child.try_wait().unwrap().is_none(), "the worker left in the middle of a dictation");
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    let done = Instant::now();
    let status = w.exit(Duration::from_secs(5)).expect("the worker exits once it waits");
    assert!(status.success());
    assert!(done.elapsed() < Duration::from_secs(2), "{:?}", done.elapsed());
}

#[test]
fn a_waiting_worker_leaves_when_the_computer_goes_to_sleep() {
    let mut w = spawn(json!({ "final": "a", "suspend_after_ms": 800 }), &["--keep-warm", "60"]);
    w.wait("ready", |e| *e == Event::Ready);
    let status = w.exit(Duration::from_secs(5)).expect("the worker exits before the sleep");
    assert!(status.success());
}

#[test]
fn a_dictating_worker_stays_when_the_computer_goes_to_sleep() {
    let mut w = spawn_with(json!({ "echo": true, "final": "x", "suspend_after_ms": 600 }), &["--keep-warm", "60"], (40, 0));
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    std::thread::sleep(Duration::from_millis(1_200));
    assert!(w.child.try_wait().unwrap().is_none(), "the worker left in the middle of a dictation");
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
}

/// Above the other programs only while it works: waiting, it yields its turn like them.
#[cfg(windows)]
#[test]
fn the_worker_waits_at_normal_priority() {
    use std::os::windows::io::AsRawHandle;
    extern "system" {
        fn GetPriorityClass(process: *mut std::ffi::c_void) -> u32;
    }
    const NORMAL_PRIORITY_CLASS: u32 = 0x20;
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
    let mut w = spawn(json!({ "live": [[TEXT, ""]], "final": TEXT }), &[]);
    w.wait("ready", |e| *e == Event::Ready);
    w.start(1, false);
    w.wait("live text", |e| is_text(e, VoicePhase::Live));
    // SAFETY: the handle of a child this test holds.
    let handle = w.child.as_raw_handle() as usize;
    let class = || unsafe { GetPriorityClass(handle as *mut std::ffi::c_void) };
    assert_eq!(class(), ABOVE_NORMAL_PRIORITY_CLASS);
    w.send(Command::Stop);
    w.wait_state(VoiceState::Done);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(class(), NORMAL_PRIORITY_CLASS);
}
