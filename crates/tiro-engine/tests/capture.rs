use tiro_engine::types::VoiceFailure;
use tiro_engine::capture::{Capture, WavCapture};
use tiro_engine::engine::EngineError;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Writes `pcm` as a 16-bit PCM WAV file at `rate` with `channels` interleaved.
fn write_wav(path: &Path, pcm: &[i16], channels: u16, rate: u32) {
    let data_len = (pcm.len() * 2) as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&channels.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    b.extend_from_slice(&(channels * 2).to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Collects what the capture delivers until `want` samples arrived or `limit` passed.
fn collect(rx: &mpsc::Receiver<Vec<f32>>, want: usize, limit: Duration) -> (Vec<f32>, usize) {
    let end = Instant::now() + limit;
    let (mut got, mut chunks) = (Vec::new(), 0);
    while got.len() < want {
        let left = end.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                got.extend(chunk);
                chunks += 1;
            }
            Err(_) => break,
        }
    }
    (got, chunks)
}

#[test]
fn wav_capture_delivers_all_samples() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.wav");
    // 0.5 s at 16 kHz mono: a ramp, so order and values can be checked.
    let pcm: Vec<i16> = (0..8_000).map(|i| (i % 2_000) as i16 * 8).collect();
    write_wav(&path, &pcm, 1, 16_000);

    let (tx, rx) = mpsc::channel();
    let mut cap = WavCapture::new(&path);
    let started = Instant::now();
    cap.open(
        None,
        Box::new(move |block: &[f32]| {
            let _ = tx.send(block.to_vec());
        }),
        Box::new(|_| {}),
    )
    .unwrap();
    let (got, chunks) = collect(&rx, pcm.len(), Duration::from_secs(10));
    let took = started.elapsed();
    cap.close();

    assert_eq!(got.len(), pcm.len());
    for (a, b) in got.iter().zip(&pcm) {
        assert_eq!(*a, *b as f32 / 32_768.0);
    }
    // Real-time-sized chunks, played at about real time.
    assert!(chunks > 5, "{chunks} chunks");
    assert!(took >= Duration::from_millis(350), "{took:?}");
}

#[test]
fn wav_capture_converts_to_mono_16k() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stereo48.wav");
    // 0.25 s of stereo at 48 kHz: 12 000 frames become 4 000 samples.
    let pcm = vec![1_000i16; 24_000];
    write_wav(&path, &pcm, 2, 48_000);

    let (tx, rx) = mpsc::channel();
    let mut cap = WavCapture::new(&path);
    cap.open(
        None,
        Box::new(move |block: &[f32]| {
            let _ = tx.send(block.to_vec());
        }),
        Box::new(|_| {}),
    )
    .unwrap();
    let (got, _) = collect(&rx, 4_000, Duration::from_secs(10));
    cap.close();
    assert_eq!(got.len(), 4_000);
}

#[test]
fn wav_capture_close_stops_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.wav");
    write_wav(&path, &vec![0i16; 16_000 * 5], 1, 16_000);

    let (tx, rx) = mpsc::channel();
    let mut cap = WavCapture::new(&path);
    cap.open(
        None,
        Box::new(move |block: &[f32]| {
            let _ = tx.send(block.to_vec());
        }),
        Box::new(|_| {}),
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    cap.close();
    // After close returns, the player is gone and has dropped its sender.
    let rest: usize = rx.try_iter().map(|c| c.len()).sum();
    assert!(rest < 16_000 * 5);
    assert!(matches!(
        rx.recv_timeout(Duration::from_millis(200)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn wav_capture_of_a_missing_file_is_an_error() {
    let mut cap = WavCapture::new(Path::new("does-not-exist.wav"));
    assert!(cap
        .open(None, Box::new(|_: &[f32]| {}), Box::new(|_| {}))
        .is_err());
}

fn lost(failure: VoiceFailure) -> EngineError {
    EngineError {
        failure,
        message: "scripted".into(),
    }
}

#[test]
fn wav_capture_can_fail_mid_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.wav");
    write_wav(&path, &vec![0i16; 16_000 * 5], 1, 16_000);

    let (blocks, got_blocks) = mpsc::channel();
    let (errors, got_errors) = mpsc::channel();
    let mut cap = WavCapture::new(&path)
        .fail_at(Duration::from_millis(200), lost(VoiceFailure::NoMicrophone));
    cap.open(
        None,
        Box::new(move |block: &[f32]| {
            let _ = blocks.send(block.len());
        }),
        Box::new(move |e| {
            let _ = errors.send(e);
        }),
    )
    .unwrap();
    let error = got_errors.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(error.failure, VoiceFailure::NoMicrophone);
    // Called once, and no audio after it.
    let heard: usize = got_blocks.try_iter().sum();
    assert!(heard <= 16_000 / 4, "{heard}");
    assert!(matches!(
        got_errors.recv_timeout(Duration::from_millis(300)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    assert_eq!(got_blocks.try_iter().count(), 0);
    cap.close();
}

#[test]
fn wav_capture_can_refuse_to_open() {
    let mut cap = WavCapture::new(Path::new("does-not-exist.wav"))
        .fail_open(lost(VoiceFailure::MicrophoneDenied));
    let err = cap
        .open(None, Box::new(|_: &[f32]| {}), Box::new(|_| {}))
        .unwrap_err();
    assert_eq!(err.failure, VoiceFailure::MicrophoneDenied);
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn stable_name_drops_the_windows_index() {
    use tiro_engine::capture::stable_name;
    assert_eq!(
        stable_name("Microphone (9- Arctis Nova Pro Wireless)"),
        "Microphone (Arctis Nova Pro Wireless)"
    );
    assert_eq!(
        stable_name("Microphone (12- USB Mic)"),
        stable_name("Microphone (3- USB Mic)")
    );
    // A number that is not an index stays.
    assert_eq!(stable_name("Mic (2 channels)"), "Mic (2 channels)");
    assert_eq!(stable_name("Mic (C270 HD WEBCAM)"), "Mic (C270 HD WEBCAM)");
    assert_eq!(stable_name("Plain"), "Plain");
}

#[test]
fn pick_device_finds_the_chosen_one_under_another_index() {
    use tiro_engine::capture::pick_device;
    let now = names(&[
        "Microphone (7- Arctis Nova Pro Wireless)",
        "Microphone (C270 HD WEBCAM)",
    ]);
    let wanted = Some("Microphone (9- Arctis Nova Pro Wireless)");
    assert_eq!(
        pick_device(&now, wanted, Some("Microphone (C270 HD WEBCAM)")),
        Some(0)
    );
    // The exact name wins over a look-alike.
    let both = names(&["Mic (1- A)", "Mic (2- A)"]);
    assert_eq!(pick_device(&both, Some("Mic (2- A)"), None), Some(1));
}

#[test]
fn pick_device_falls_back_to_the_default_then_the_first() {
    use tiro_engine::capture::pick_device;
    let now = names(&["Mic A", "Mic B"]);
    assert_eq!(pick_device(&now, Some("Gone"), Some("Mic B")), Some(1));
    assert_eq!(pick_device(&now, None, Some("Mic B")), Some(1));
    assert_eq!(pick_device(&now, Some("Gone"), None), Some(0));
    // A default the list does not have (it went in between) is skipped too.
    assert_eq!(pick_device(&now, None, Some("Gone too")), Some(0));
}

#[test]
fn pick_device_is_none_without_a_device() {
    use tiro_engine::capture::pick_device;
    assert_eq!(pick_device(&[], Some("Mic"), Some("Mic")), None);
    assert_eq!(pick_device(&[], None, None), None);
}
