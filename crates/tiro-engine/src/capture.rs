//! Where the audio comes from: the microphone (`windows.rs`) or, in tests, a WAV file.

use crate::engine::EngineError;

/// Receives 16 kHz mono blocks, already converted (`crate::audio::Resampler` for the microphone,
/// `crate::audio::read_wav` for a file), with non-finite samples silenced.
pub type OnBlock = Box<dyn FnMut(&[f32]) + Send>;

/// Receives the failure that ended an open stream (the device unplugged, the stream
/// invalidated). It is called at most once per `open`, from any thread, and no block follows it.
pub type OnError = Box<dyn FnMut(EngineError) + Send>;

/// An audio source that pushes what it hears to a callback until it is closed.
pub trait Capture: Send {
    /// Starts delivering audio from `device` (by name; `None` is the system's default). A
    /// failure to start is returned; a failure after that goes to `on_error`.
    fn open(
        &mut self,
        device: Option<&str>,
        on_block: OnBlock,
        on_error: OnError,
    ) -> Result<(), EngineError>;
    /// Stops delivering; when it returns, `on_block` and `on_error` have been dropped, even
    /// after a failure. Idempotent.
    fn close(&mut self);
    /// The names of the input devices there are now.
    fn devices() -> Vec<String>
    where
        Self: Sized;
}

/// The name without the index Windows puts in front of a USB device's, which changes when
/// it is plugged in again: `Microphone (9- Headset)` and `Microphone (7- Headset)` are the
/// same microphone.
pub fn stable_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..=open]);
        rest = &rest[open + 1..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with("- ") {
            rest = &rest[digits + 2..];
        }
    }
    out.push_str(rest);
    out
}

/// Which of `names` (the input devices there are now) a dictation listens to: the one
/// `wanted` names, else the same one under another Windows index, else the system's
/// default, else the first there is. `None` only when there is no input device at all.
pub fn pick_device(names: &[String], wanted: Option<&str>, default: Option<&str>) -> Option<usize> {
    let position = |name: &str| names.iter().position(|n| n == name);
    if let Some(wanted) = wanted {
        if let Some(i) = position(wanted) {
            return Some(i);
        }
        let stable = stable_name(wanted);
        if let Some(i) = names.iter().position(|n| stable_name(n) == stable) {
            return Some(i);
        }
    }
    default
        .and_then(position)
        .or((!names.is_empty()).then_some(0))
}

// cpal is WASAPI on Windows and CoreAudio on macOS; the file keeps its first name.
#[cfg(any(windows, target_os = "macos"))]
mod windows;
#[cfg(any(windows, target_os = "macos"))]
pub use windows::{failure_for, is_fatal, Microphone};

#[cfg(any(test, feature = "testing"))]
pub use wav::WavCapture;

#[cfg(any(test, feature = "testing"))]
mod wav {
    use super::{Capture, OnBlock, OnError};
    use crate::audio::{read_wav, RATE};
    use crate::engine::EngineError;
    use crate::types::VoiceFailure;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    /// The length of one chunk, as a sound card would hand it over.
    const CHUNK: Duration = Duration::from_millis(20);

    /// Plays a WAV file at real time on a thread of its own, in 20 ms chunks. It can be told
    /// to fail, at open or mid-stream, as a microphone would.
    pub struct WavCapture {
        path: PathBuf,
        fail_open: Option<EngineError>,
        fail_at: Option<(Duration, EngineError)>,
        /// How many streams `fail_at` ends; `None` is every one.
        fail_streams: Option<usize>,
        /// Every `open` after a stream was lost fails with it: no microphone is left.
        fail_after_loss: Option<EngineError>,
        /// Streams opened so far.
        opened: usize,
        stop: Option<mpsc::Sender<()>>,
        player: Option<JoinHandle<()>>,
    }

    impl WavCapture {
        pub fn new(path: &Path) -> Self {
            Self {
                path: path.to_path_buf(),
                fail_open: None,
                fail_at: None,
                fail_streams: None,
                fail_after_loss: None,
                opened: 0,
                stop: None,
                player: None,
            }
        }

        /// Every `open` fails with `e`.
        pub fn fail_open(mut self, e: EngineError) -> Self {
            self.fail_open = Some(e);
            self
        }

        /// Each stream ends with `e` once `at` of it has played.
        pub fn fail_at(mut self, at: Duration, e: EngineError) -> Self {
            self.fail_at = Some((at, e));
            self
        }

        /// Only the first `n` streams end as `fail_at` says; the next ones play to the end.
        pub fn fail_streams(mut self, n: usize) -> Self {
            self.fail_streams = Some(n);
            self
        }

        /// Once a stream has ended as `fail_at` says, every `open` fails with `e`.
        pub fn fail_after_loss(mut self, e: EngineError) -> Self {
            self.fail_after_loss = Some(e);
            self
        }
    }

    impl Capture for WavCapture {
        fn open(
            &mut self,
            _device: Option<&str>,
            mut on_block: OnBlock,
            mut on_error: OnError,
        ) -> Result<(), EngineError> {
            self.close();
            if let Some(e) = &self.fail_open {
                return Err(e.clone());
            }
            let failing = |n: usize| self.fail_streams.is_none_or(|max| n < max);
            if self.fail_at.is_some() && self.opened > 0 && failing(self.opened - 1) {
                if let Some(e) = &self.fail_after_loss {
                    return Err(e.clone());
                }
            }
            let fail_at = self.fail_at.clone().filter(|_| failing(self.opened));
            self.opened += 1;
            let pcm = read_wav(&self.path).map_err(|e| EngineError {
                failure: VoiceFailure::Other,
                message: format!("{}: {e}", self.path.display()),
            })?;
            let (stop, stopped) = mpsc::channel::<()>();
            let per_chunk = (RATE as u128 * CHUNK.as_millis() / 1_000) as usize;
            self.player = Some(std::thread::spawn(move || {
                let start = Instant::now();
                for (n, chunk) in pcm.chunks(per_chunk).enumerate() {
                    // Wait for the chunk's time; a close (the sender dropped) ends the wait.
                    let due = start + CHUNK * (n as u32 + 1);
                    match stopped.recv_timeout(due.saturating_duration_since(Instant::now())) {
                        Err(RecvTimeoutError::Timeout) => {}
                        _ => return,
                    }
                    match &fail_at {
                        Some((at, e)) if due >= start + *at => {
                            on_error(e.clone());
                            return;
                        }
                        _ => on_block(chunk),
                    }
                }
            }));
            self.stop = Some(stop);
            Ok(())
        }

        fn close(&mut self) {
            self.stop = None;
            if let Some(player) = self.player.take() {
                let _ = player.join();
            }
        }

        fn devices() -> Vec<String> {
            vec!["WAV file".to_string()]
        }
    }

    impl Drop for WavCapture {
        fn drop(&mut self) {
            self.close();
        }
    }
}
