//! The worker process: reads [`Command`] lines on stdin, owns the microphone and the
//! pipeline, and writes [`Event`] lines on stdout. Logging goes to stderr only.
//!
//! # Threads
//!
//! - **stdin reader:** parses each line and sends it to the controller; EOF is a message too.
//!   Before it sends a command it raises the pipeline's interrupt flag, so that a stop or a
//!   cancel that comes while a polish is written ends the polish at once, the final text kept.
//! - **controller** (the thread that calls [`run`]): owns the capture, the [`Pipeline`] and
//!   with it every engine. It is the only thread that calls an engine, so two calls on one
//!   model never meet (transcribe.cpp answers "model busy" to that). A final pass blocks it,
//!   but not stdin, which the reader keeps reading.
//! - **loader:** loads the models once at start and hands them over.
//! - **glossary builders:** one per `Prepare`, since `git ls-files` can be slow.
//! - **polish starter:** starts `llama-server` (up to 30 s) at the first dictation that asks
//!   for polish; until it is up, dictations are not polished.
//! - The capture's own thread delivers audio as messages. Everything reaches the controller
//!   through one unbounded channel: `Capture::close` joins the thread that sends, so a bounded
//!   channel could deadlock it.
//!
//! A dictation started before the models are loaded opens the microphone at once and keeps
//! its blocks until they can be fed. The keep-warm exit is a deadline on the controller's
//! `recv_timeout`, armed once the models are ready with no dictation waiting (a worker
//! started by `voice_prepare` and never used exits too) and after each `done`, `cancelled`
//! or `failed`, cleared by a `Start`. Loading the models is not idling: no deadline runs
//! before `ready`.
//!
//! A `Polish` (a text said on a phone) is polished on the controller, by the polisher the
//! dictations use and behind the same guard (`pipeline::polish_guarded`). The PC's own
//! dictation always comes first. The reader counts every other command from the moment it
//! sends it until the controller takes it, and raises the interrupt for those alone, so a
//! `Polish` never cuts the PC's polish. The texts said elsewhere wait in a queue, oldest
//! first, and are polished one at a time after a message was handled, only while no
//! dictation is underway (from `Start` to its `done`, `cancelled` or `failed`), no counted
//! command waits and the polisher is up. A command that comes while one is written ends
//! that polish (no text), and the rest wait behind the new dictation. One that waited
//! longer than its asker waits (`pipeline::polish_wait`) is answered with no text. It is
//! answered `Polished` with no text at once when the polish model is not installed. It
//! needs no speech model, and it starts the keep-warm time again when it is running.
//!
//! # Test script (`feature = "testing"` only)
//!
//! `TIRO_TEST_VOICE_SCRIPT` names a JSON file that replaces the engines and the microphone.
//! Every field is optional except `wav`:
//!
//! ```json
//! {
//!   "wav": "C:\\tmp\\clip.wav",          // played as the microphone, at real time
//!   "live": [["committed", "tentative"]], // live text per block fed, the last repeated
//!   "echo": false,          // instead of `live`: one token per block, its peak / 1000
//!   "language": "en",       // the language the streamer reports
//!   "final": "final text",  // what both offline engines answer
//!   "polished": "Text.",    // the polisher's answer; without it, polish is not installed
//!   "polish_delay_ms": 0,   // how long the polisher takes to answer
//!   "polish_start_ms": 0,   // how long the polisher takes to start
//!   "load_delay_ms": 0,     // how long loading the models takes
//!   "load_failure": "why",  // loading fails with models_missing and this message
//!   "open_failure": "microphone_denied",  // the microphone refuses to open
//!   "capture_error": { "after_ms": 400, "failure": "no_microphone",  // lost mid-stream
//!                      "streams": 1,  // only the first stream is lost (default: every one)
//!                      "then_open_failure": "no_microphone" },  // and none is left after
//!   "crash_after_blocks": 2, // the process exits with code 3 after feeding that many blocks
//!   "exit_at_start": "C:\tmp\marker", // the first worker to take a Start creates this
//!                            // file and exits with code 0 without a word, as one whose
//!                            // keep-warm time ran out just then would; the next ones go on
//!   "devices": ["Mic A"]     // what --list-devices prints
//! }
//! ```
//!
//! Under a script, a `--keep-warm` given counts seconds instead of minutes.

use crate::audio::{Blocks, Level, BLOCK, RATE};
use crate::capture::Capture;
use crate::engine::{EngineError, Polisher};
use crate::pipeline::{polish_guarded, polish_wait, Engines, Pipeline};
use crate::wire::{self, Command, Event};
use crate::{glossary, manifest};
use crate::types::{VoiceFailure, VoicePart, VoiceState};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: tiro-engine --home <dir> [--runtime <dir>] [--device <name>] \
[--keep-warm <minutes>] [--threads <n>] [--glossary <terms>] [--quality fast|best]\n       tiro-engine --list-devices\n       \
tiro-engine [--runtime <dir>] --gpu\n       tiro-engine [--device <name>] --meter\n       tiro-engine --home <dir> --transcribe <wav>
       tiro-engine --home <dir> --update download|look";

/// The keep-warm time when none is given, in minutes.
const DEFAULT_KEEP_WARM: u64 = 10;
/// The most levels per second.
const LEVELS_PER_SEC: u32 = 30;

/// How many times one dictation opens another microphone after losing one (unplugged). A
/// device that keeps failing ends the dictation; no microphone at all ends it at once.
const REOPENS: u32 = 3;

/// The command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub home: PathBuf,
    /// Holds `transcribe\` (transcribe.dll and its ggml libraries) and `llama\`
    /// (llama-server.exe).
    pub runtime: PathBuf,
    pub device: Option<String>,
    /// `--keep-warm` as given: minutes, or seconds under a test script.
    pub keep_warm: Option<u64>,
    pub threads: u32,
    /// The owner's own terms (`voice.glossary`), comma-separated on the command line.
    pub glossary: Vec<String>,
    pub list_devices: bool,
    /// Print the dedicated GPU's name, when there is one, and exit: the quality level is
    /// offered only on a computer that has one.
    pub gpu: bool,
    /// Listen to the microphone with no model and print `Bands` events until the input
    /// closes: the first run shows that Tiro hears before anything is downloaded.
    pub meter: bool,
    /// Download this part's models and exit, printing `Install` events.
    pub install: Option<VoicePart>,
    /// Write the text of this kept audio (a dictation whose final pass failed) and exit.
    pub transcribe: Option<PathBuf>,
    /// Look for a newer version of Tiro and exit, printing `Update` events: `true` also
    /// downloads its installer (`--update download`), `false` only looks (`--update look`).
    pub update: Option<bool>,
    /// `--quality best`: use the quality level's models when they are installed and there
    /// is a discrete GPU to run them; else the usual ones.
    pub best: bool,
}

/// Parses the arguments after the program's name.
pub fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut home = None;
    let mut runtime = None;
    let mut device = None;
    let mut keep_warm = None;
    let mut threads = None;
    let mut terms = Vec::new();
    let mut list_devices = false;
    let mut gpu = false;
    let mut meter = false;
    let mut install = None;
    let mut transcribe = None;
    let mut update = None;
    let mut best = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--home" => home = Some(PathBuf::from(value("--home")?)),
            "--runtime" => runtime = Some(PathBuf::from(value("--runtime")?)),
            "--device" => device = Some(value("--device")?),
            "--keep-warm" => {
                let v = value("--keep-warm")?;
                match v.parse::<u64>() {
                    Ok(n) if n > 0 => keep_warm = Some(n),
                    _ => return Err(format!("--keep-warm takes a positive number, not {v:?}")),
                }
            }
            "--threads" => {
                let v = value("--threads")?;
                match v.parse::<u32>() {
                    Ok(n) if n > 0 => threads = Some(n),
                    _ => return Err(format!("--threads takes a positive number, not {v:?}")),
                }
            }
            "--glossary" => {
                terms = value("--glossary")?
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "--quality" => {
                best = match value("--quality")?.as_str() {
                    "best" => true,
                    "fast" => false,
                    other => return Err(format!("--quality takes fast or best, not {other:?}")),
                }
            }
            "--list-devices" => list_devices = true,
            "--gpu" => gpu = true,
            "--meter" => meter = true,
            "--transcribe" => transcribe = Some(PathBuf::from(value("--transcribe")?)),
            "--update" => {
                update = Some(match value("--update")?.as_str() {
                    "download" => true,
                    "look" => false,
                    other => return Err(format!("--update takes download or look, not {other:?}")),
                })
            }
            "--install" => {
                install = Some(match value("--install")?.as_str() {
                    "speech" => VoicePart::Speech,
                    "polish" => VoicePart::Polish,
                    "quality" => VoicePart::Quality,
                    other => {
                        return Err(format!("--install takes speech, polish or quality, not {other:?}"))
                    }
                })
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let home = match home {
        Some(home) => home,
        None if list_devices || gpu || meter => PathBuf::new(),
        None => return Err("--home is required".into()),
    };
    let runtime = match runtime {
        Some(runtime) => runtime,
        None => default_runtime(),
    };
    Ok(Options {
        home,
        runtime,
        device,
        keep_warm,
        threads: threads.unwrap_or_else(crate::transcribe::threads),
        glossary: terms,
        list_devices,
        gpu,
        meter,
        install,
        transcribe,
        update,
        best,
    })
}

/// `<the executable's folder>/runtime`, where the package puts the runtimes.
fn default_runtime() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default()
        .join("runtime")
}

/// Where the parts come from: the real engines, or a test script's.
struct Backend {
    capture: Box<dyn Capture>,
    load: Box<dyn FnOnce() -> Result<Engines, EngineError> + Send>,
    polish: Arc<dyn PolishSource>,
    devices: Vec<String>,
    /// What `--gpu` prints: the dedicated GPU's name, and its memory in MiB when known.
    gpu: Option<String>,
    gpu_mib: Option<u64>,
    /// Whether that memory is the computer's own, as an Apple chip's is: a third line says so.
    gpu_shared: bool,
    /// The unit of `--keep-warm`.
    keep_warm_unit: Duration,
}

/// The polisher, started on demand.
trait PolishSource: Send + Sync {
    /// Its model is installed.
    fn available(&self) -> bool;
    /// Starts it; this may take a while.
    fn start(&self) -> Result<Box<dyn Polisher>, EngineError>;
}

/// Runs the worker and returns the process's exit code.
pub fn run(options: Options) -> i32 {
    if let Some(part) = options.install {
        return install(&options.home, part);
    }
    if let Some(download) = options.update {
        return update(&options.home, download);
    }
    let backend = match backend(&options) {
        Ok(backend) => backend,
        Err(message) => {
            eprintln!("tiro-engine: {message}");
            return 2;
        }
    };
    if options.list_devices {
        for name in &backend.devices {
            println!("{name}");
        }
        return 0;
    }
    if options.gpu {
        if let Some(name) = &backend.gpu {
            println!("{name}");
            if let Some(mib) = backend.gpu_mib {
                println!("{mib}");
                if backend.gpu_shared {
                    println!("shared");
                }
            }
        }
        return 0;
    }
    if options.meter {
        return meter(backend.capture, options.device.as_deref());
    }
    if let Some(path) = &options.transcribe {
        let text = crate::audio::read_wav(path)
            .map_err(|e| e.to_string())
            .and_then(|pcm| {
                let mut engines = (backend.load)().map_err(|e| e.message)?;
                crate::pipeline::transcribe(engines.parakeet.as_mut(), &pcm).map_err(|e| e.message)
            });
        return match text {
            Ok(text) => {
                println!("{}", text.trim());
                0
            }
            Err(message) => {
                eprintln!("tiro-engine: {message}");
                1
            }
        };
    }
    above_the_other_programs();
    let (tx, rx) = mpsc::channel();
    let interrupt = Arc::new(AtomicBool::new(false));
    let commands = Arc::new(AtomicUsize::new(0));
    spawn_reader(tx.clone(), interrupt.clone(), commands.clone());
    let loader_tx = tx.clone();
    let load = backend.load;
    std::thread::spawn(move || {
        let _ = loader_tx.send(Msg::Loaded(load()));
    });
    let keep_warm = match options.keep_warm {
        Some(n) => backend.keep_warm_unit * n as u32,
        None => Duration::from_secs(DEFAULT_KEEP_WARM * 60),
    };
    let mut controller =
        Controller::new(options, backend.capture, backend.polish, keep_warm, tx, rx);
    controller.interrupt = interrupt;
    controller.commands = commands;
    controller.run();
    controller.shut_down();
    0
}

/// Puts this process above the programs of normal priority. The speech models' threads wait
/// for each other at every step, so when another program keeps every CPU busy (a build) and
/// one of them loses its turn, all of them stand still: at normal priority the text of 16 s
/// of audio had not come five minutes after the stop. Above the others it came 0.4 to 26 s
/// after it (six runs): the live model is still several times slower than on idle CPUs.
/// The worker is busy only while a dictation is heard and written.
fn above_the_other_programs() {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn SetPriorityClass(process: *mut std::ffi::c_void, class: u32) -> i32;
        }
        const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
        // SAFETY: the pseudo-handle of this process and a documented class.
        if unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } == 0 {
            eprintln!("tiro-engine: the priority stays as it was");
        }
    }
}

/// Listens to `device` and writes the loudness of the bands heard, with no model loaded,
/// until the input closes (the app stops looking) or the microphone is lost.
fn meter(mut capture: Box<dyn Capture>, device: Option<&str>) -> i32 {
    let mut bands = crate::bands::Bands::new();
    let heard: crate::capture::OnBlock = Box::new(move |pcm| {
        if let Some(bands) = bands.push(pcm) {
            let _ = wire::write_event(&mut io::stdout(), &Event::Bands { bands });
        }
    });
    let lost: crate::capture::OnError = Box::new(|e| {
        eprintln!("tiro-engine: the microphone was lost: {}", e.message);
        std::process::exit(1);
    });
    if let Err(e) = capture.open(device, heard, lost) {
        eprintln!("tiro-engine: the microphone did not open: {}", e.message);
        return 1;
    }
    let _ = io::copy(&mut io::stdin(), &mut io::sink());
    capture.close();
    0
}

/// Downloads `part` into `home`, one `Install` event per step on stdout. Killing the process
/// cancels it; the `.part` file is resumed by the next run.
fn install(home: &Path, part: VoicePart) -> i32 {
    // Nobody reads the progress any more (the app quit): the download stops, its `.part`
    // kept for the next run.
    let gone = AtomicBool::new(false);
    let mut stdout = io::stdout();
    let result = crate::install::install(home, part, &gone, &mut |state, done, total| {
        let event = Event::Install { part, state, done, total };
        if wire::write_event(&mut stdout, &event).is_err() {
            gone.store(true, Ordering::SeqCst);
        }
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("tiro-engine: install failed: {e}");
            1
        }
    }
}

/// Looks for a newer version of Tiro and, with `download`, brings its installer into `home`:
/// one `Update` event per step on stdout.
fn update(home: &Path, download: bool) -> i32 {
    use crate::types::UpdateState;
    use crate::update::{run, suffix, Version, LATEST_URL};
    let mut stdout = io::stdout();
    let mut failed = false;
    run(home, LATEST_URL, Version::running(), suffix(), download, &mut |step| {
        if step.state == UpdateState::Failed {
            failed = true;
            eprintln!("tiro-engine: update: {}", step.message.unwrap_or_default());
        }
        let _ = wire::write_event(
            &mut stdout,
            &Event::Update {
                state: step.state,
                version: step.offer.map(|o| o.version.to_string()).unwrap_or_default(),
                done: step.done,
                total: step.offer.map_or(0, |o| o.size),
                path: step.path.map(Path::to_path_buf),
                page: step.offer.map(|o| o.page.clone()).unwrap_or_default(),
                message: step.message.map(str::to_string),
            },
        );
    });
    i32::from(failed)
}

fn backend(options: &Options) -> Result<Backend, String> {
    #[cfg(feature = "testing")]
    if let Ok(path) = std::env::var("TIRO_TEST_VOICE_SCRIPT") {
        return script::backend(Path::new(&path));
    }
    // The real engines with a WAV file played as the microphone: the end-to-end check.
    #[cfg(feature = "testing")]
    if let Ok(path) = std::env::var("TIRO_TEST_WAV") {
        let mut backend = real_backend(options);
        backend.capture = Box::new(crate::capture::WavCapture::new(Path::new(&path)));
        return Ok(backend);
    }
    Ok(real_backend(options))
}

#[cfg(any(windows, target_os = "macos"))]
fn real_backend(options: &Options) -> Backend {
    use crate::capture::Microphone;
    let (gpu, gpu_mib, gpu_shared) = gpu(options);
    let best = options.best && takes_quality(gpu_shared, gpu_mib);
    let (home, runtime, threads) = (options.home.clone(), options.runtime.clone(), options.threads);
    Backend {
        capture: Box::new(Microphone::new()),
        devices: if options.list_devices {
            Microphone::devices()
        } else {
            Vec::new()
        },
        gpu,
        gpu_mib,
        gpu_shared,
        load: Box::new(move || load_models(&home, &runtime, threads, best)),
        polish: Arc::new(LlamaSource {
            home: options.home.clone(),
            runtime: options.runtime.clone(),
            threads: options.threads,
            best,
        }),
        keep_warm_unit: Duration::from_secs(60),
    }
}

/// The GPU the quality level's models would run on: its name, its memory in MiB, and whether
/// that memory is the computer's own. Asked only for `--gpu`: the first dedicated GPU the
/// speech runtime sees, with the memory the polish server tells of it.
#[cfg(windows)]
fn gpu(options: &Options) -> (Option<String>, Option<u64>, bool) {
    if !options.gpu {
        return (None, None, false);
    }
    let devices = crate::transcribe::Runtime::load(&options.runtime.join("transcribe"), true)
        .map(|runtime| runtime.devices())
        .unwrap_or_default();
    let name = crate::transcribe::discrete_gpu(&devices).map(|i| devices[i].description.clone());
    let exe = options.runtime.join("llama").join(crate::llama::EXE);
    (name, crate::llama::probe_gpu_memory(&exe), false)
}

/// On a Mac it is the chip itself, with the memory of the computer ([`apple_chip`]). Asked at
/// every start, since [`takes_quality`] goes by it: the system answers at once.
#[cfg(target_os = "macos")]
fn gpu(_options: &Options) -> (Option<String>, Option<u64>, bool) {
    let said = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "machdep.cpu.brand_string", "hw.memsize"])
        .output()
        .ok();
    match said.and_then(|out| apple_chip(&String::from_utf8_lossy(&out.stdout))) {
        Some((name, mib)) => (Some(name), Some(mib), true),
        None => (None, None, false),
    }
}

/// An Apple chip's name and its Mac's memory in MiB, from what
/// `sysctl -n machdep.cpu.brand_string hw.memsize` says: the name, then the memory in bytes.
/// `None` for another processor, or for an answer that is not those two lines.
pub fn apple_chip(said: &str) -> Option<(String, u64)> {
    let mut lines = said.lines().map(str::trim);
    let name = lines.next().filter(|name| name.starts_with("Apple "))?;
    let bytes: u64 = lines.next()?.parse().ok()?;
    Some((name.to_string(), bytes >> 20))
}

/// Whether the quality level's models are loaded when asked for. On a GPU with memory of its
/// own they are tried: one too small fails to load and the fast models stay. Memory that is
/// the computer's own (`shared`) never fails, it takes the room of everything else, so there
/// the level needs [`manifest::QUALITY_SHARED_MIB`].
pub fn takes_quality(shared: bool, mib: Option<u64>) -> bool {
    !shared || mib >= Some(manifest::QUALITY_SHARED_MIB)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn real_backend(_options: &Options) -> Backend {
    unimplemented!("the microphone is captured on Windows and macOS only")
}

/// Guards the speech models' start on the GPU against a driver that brings the worker down.
/// Registering the Vulkan backend and loading on it run driver code; a broken driver ends the
/// process, and the service starts a new worker on the next dictation, which would end the
/// same way. So each start on the GPU is counted in `<home>/voice/gpu-trial` before it begins
/// and the count is cleared once the models are loaded: after [`GpuTrial::LIMIT`] starts in a
/// row that never finished, the speech runs on the CPU. Removing the file tries the GPU again.
pub struct GpuTrial {
    path: PathBuf,
}

impl GpuTrial {
    /// Starts on the GPU that never finished, in a row, before the CPU is chosen.
    pub const LIMIT: u32 = 2;

    pub fn new(home: &Path) -> Self {
        GpuTrial {
            path: home.join("voice").join("gpu-trial"),
        }
    }

    /// Whether this start may use the GPU; when it may, the start is counted.
    pub fn begin(&self) -> bool {
        let unfinished = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        if unfinished >= Self::LIMIT {
            eprintln!(
                "tiro-engine: the last {unfinished} starts on the GPU did not finish; the speech \
runs on the CPU (remove {} to try the GPU again)",
                self.path.display()
            );
            return false;
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.path, (unfinished + 1).to_string());
        true
    }

    /// The models are loaded: the starts are not counted any more, unless the CPU was chosen.
    pub fn finished(&self) {
        let unfinished = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        if unfinished < Self::LIMIT {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The final pass of the quality level: Cohere Transcribe when the language is named
/// (Spanish or English, where it writes about a point fewer words wrong than Parakeet),
/// Parakeet otherwise, since Cohere without a name is no better and knows fewer languages.
struct QualityPass {
    named: crate::transcribe::OfflineTranscriber,
    other: crate::transcribe::OfflineTranscriber,
}

impl crate::engine::Transcriber for QualityPass {
    fn run(&mut self, pcm: &[f32], language: Option<&str>) -> Result<String, EngineError> {
        match language {
            Some(language) => self.named.run(pcm, Some(language)),
            None => self.other.run(pcm, None),
        }
    }
}

/// Loads the speech models through transcribe.dll; with `best`, the quality level's final
/// model too, when it is installed and there is a discrete GPU.
fn load_models(home: &Path, runtime: &Path, threads: u32, best: bool) -> Result<Engines, EngineError> {
    if !manifest::installed(home, VoicePart::Speech) {
        return Err(EngineError {
            failure: VoiceFailure::ModelsMissing,
            message: format!(
                "the speech models are not installed in {}",
                manifest::models_dir(home).display()
            ),
        });
    }
    let trial = GpuTrial::new(home);
    // A Mac's speech stays on the processor, where it was measured, unless the quality level
    // asks for the chip's GPU.
    let quality = best && manifest::installed(home, VoicePart::Quality);
    let gpu = (quality || !cfg!(target_os = "macos")) && trial.begin();
    let runtime = crate::transcribe::Runtime::load(&runtime.join("transcribe"), gpu)?;
    let (streamer, nemotron) = runtime.nemotron(
        &manifest::model_path(home, VoicePart::Speech, "nemotron"),
        threads,
    )?;
    let parakeet = runtime.parakeet(
        &manifest::model_path(home, VoicePart::Speech, "parakeet"),
        threads,
    )?;
    let cohere = quality
        .then(|| runtime.on_gpu(&manifest::model_path(home, VoicePart::Quality, "cohere"), threads))
        .flatten();
    trial.finished();
    let parakeet: Box<dyn crate::engine::Transcriber> = match cohere {
        Some(named) => {
            eprintln!("tiro-engine: the quality level's final pass is loaded");
            Box::new(QualityPass { named, other: parakeet })
        }
        None => Box::new(parakeet),
    };
    Ok(Engines {
        streamer: Box::new(streamer),
        parakeet,
        nemotron: Box::new(nemotron),
        polisher: None,
    })
}

/// How long the polish server has to read the instructions once it is up.
const WARM_LIMIT: Duration = Duration::from_secs(60);

/// `llama-server` on the polish model.
struct LlamaSource {
    home: PathBuf,
    runtime: PathBuf,
    threads: u32,
    /// `--quality best`: the quality level's model on the discrete GPU, when it can be.
    best: bool,
}

impl PolishSource for LlamaSource {
    fn available(&self) -> bool {
        manifest::installed(&self.home, VoicePart::Polish)
    }

    fn start(&self) -> Result<Box<dyn Polisher>, EngineError> {
        let exe = self.runtime.join("llama").join(crate::llama::EXE);
        let models = manifest::models_dir(&self.home);
        let short = crate::polish::system_fixed(crate::improve::Tier::Short, false, true);
        if self.best && manifest::installed(&self.home, VoicePart::Quality) {
            match crate::llama::LlamaServer::start_on_gpu(
                &exe,
                &models.join(manifest::QUALITY_MODEL),
                Some(&models.join(manifest::QUALITY_DRAFT)),
                self.threads,
            ) {
                Ok(mut server) => {
                    let _ = server.prepare(&short, WARM_LIMIT);
                    eprintln!("tiro-engine: the quality level's polish is up");
                    return Ok(Box::new(server));
                }
                Err(e) => eprintln!(
                    "tiro-engine: the quality level's polish does not start ({}); the usual one does",
                    e.message
                ),
            }
        }
        let mut server = crate::llama::LlamaServer::start(
            &exe,
            &models.join(manifest::POLISH_MODEL),
            Some(&models.join(manifest::POLISH_DRAFT)),
            self.threads,
            Some(&self.home.join("voice").join("instructions")),
        )?;
        // The instructions are long and every text shares their start: the server reads
        // them here, on this thread, instead of during the first text (7 to 10 s on a
        // CPU), or reads back the file a server before it kept.
        if let Err(e) = server.prepare(&short, WARM_LIMIT) {
            eprintln!("tiro-engine: the polisher starts cold ({})", e.message);
        }
        Ok(Box::new(server))
    }
}

enum Msg {
    Command(Command),
    Eof,
    Audio {
        generation: u64,
        pcm: Vec<f32>,
    },
    CaptureError {
        generation: u64,
        error: EngineError,
    },
    Loaded(Result<Engines, EngineError>),
    Glossary {
        project: PathBuf,
        terms: Vec<String>,
    },
    Polisher(Result<Box<dyn Polisher>, EngineError>),
}

fn spawn_reader(tx: Sender<Msg>, interrupt: Arc<AtomicBool>, commands: Arc<AtomicUsize>) {
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            match wire::read_command(&line) {
                Ok(command) => {
                    // A text said elsewhere waits its turn: it never cuts a polish. Every
                    // other command is counted until the controller takes it, so that no
                    // text said elsewhere is polished while one waits.
                    if !matches!(command, Command::Polish { .. }) {
                        commands.fetch_add(1, Ordering::SeqCst);
                        interrupt.store(true, Ordering::SeqCst);
                    }
                    if tx.send(Msg::Command(command)).is_err() {
                        return;
                    }
                }
                Err(e) => eprintln!("tiro-engine: bad command {line:?}: {e}"),
            }
        }
        commands.fetch_add(1, Ordering::SeqCst);
        interrupt.store(true, Ordering::SeqCst);
        let _ = tx.send(Msg::Eof);
    });
}

/// The worker's stdout, shared by the controller and the pipeline's sink.
#[derive(Clone)]
struct Out(Arc<Mutex<io::Stdout>>);

impl Out {
    fn emit(&self, event: &Event) {
        let mut out = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = wire::write_event(&mut *out, event) {
            eprintln!("tiro-engine: writing an event: {e}");
        }
    }

    fn state(&self, state: VoiceState) {
        self.emit(&Event::State {
            state,
            reason: None,
            message: None,
        });
    }

    fn failed(&self, e: &EngineError) {
        self.emit(&Event::State {
            state: VoiceState::Failed,
            reason: Some(e.failure),
            message: Some(e.message.clone()),
        });
    }
}

enum Models {
    Loading,
    Ready(Pipeline),
    Failed(EngineError),
}

/// A dictation started before the models were ready.
struct Pending {
    utterance: u64,
    terms: Vec<String>,
    backlog: Vec<Vec<f32>>,
    stop: bool,
}

/// A text said elsewhere that waits for its polish.
struct Waiting {
    request: u64,
    text: String,
    /// Written by hand, not said.
    typed: bool,
    /// The terms it is polished with.
    pool: Vec<String>,
    /// The change to make to it, in place of a polish.
    instruction: Option<String>,
    /// When it came.
    since: Instant,
}

struct Controller {
    options: Options,
    out: Out,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// Messages taken off the channel early (while draining a closed capture).
    deferred: VecDeque<Msg>,
    capture: Box<dyn Capture>,
    capture_open: bool,
    /// The microphones this dictation opened after losing one.
    reopens: u32,
    /// Tells this stream's messages from a closed one's.
    generation: u64,
    blocks: Blocks,
    level: Level,
    /// Blocks metered in this utterance: the level's clock.
    metered: u32,
    models: Models,
    pending: Option<Pending>,
    /// The sink sets it when an utterance ends (done, cancelled or failed).
    ended: Arc<AtomicBool>,
    /// An utterance has started and not ended.
    active: bool,
    keep_warm: Duration,
    deadline: Option<Instant>,
    pools: HashMap<PathBuf, Vec<String>>,
    building: HashSet<PathBuf>,
    polish: Arc<dyn PolishSource>,
    /// The current dictation asked for polish.
    polish_now: bool,
    /// The current dictation's polish may write lists and paragraphs.
    format: bool,
    /// A stop came while the polisher was still starting: the final text waits for it
    /// (at most the server's start limit), so the first dictation is polished too.
    stop_waiting: bool,
    bands: crate::bands::Bands,
    /// The started polisher while it is not in the pipeline.
    spare: Option<Box<dyn Polisher>>,
    starter: Option<JoinHandle<()>>,
    /// The polisher is up or on its way.
    polisher_started: bool,
    /// Raised by the stdin reader for each command: stops a polish being written.
    interrupt: Arc<AtomicBool>,
    /// `Shutdown` or the end of input was taken.
    done: bool,
    /// The commands (all but `Polish`) the reader has sent and the controller has not
    /// taken yet.
    commands: Arc<AtomicUsize>,
    /// The texts said elsewhere that wait, oldest first.
    polish_waiting: VecDeque<Waiting>,
}

impl Controller {
    fn new(
        options: Options,
        capture: Box<dyn Capture>,
        polish: Arc<dyn PolishSource>,
        keep_warm: Duration,
        tx: Sender<Msg>,
        rx: Receiver<Msg>,
    ) -> Self {
        Self {
            options,
            out: Out(Arc::new(Mutex::new(io::stdout()))),
            tx,
            rx,
            deferred: VecDeque::new(),
            capture,
            capture_open: false,
            reopens: 0,
            generation: 0,
            blocks: Blocks::default(),
            level: Level::new(LEVELS_PER_SEC),
            metered: 0,
            models: Models::Loading,
            pending: None,
            ended: Arc::new(AtomicBool::new(false)),
            active: false,
            keep_warm,
            deadline: None,
            pools: HashMap::new(),
            building: HashSet::new(),
            polish,
            polish_now: false,
            format: true,
            stop_waiting: false,
            bands: crate::bands::Bands::new(),
            spare: None,
            starter: None,
            polisher_started: false,
            interrupt: Arc::default(),
            done: false,
            commands: Arc::default(),
            polish_waiting: VecDeque::new(),
        }
    }

    /// Handles messages until EOF, `Shutdown` or the keep-warm deadline.
    fn run(&mut self) {
        while let Some(msg) = self.next() {
            let counted = match &msg {
                Msg::Command(Command::Polish { .. }) => false,
                Msg::Command(_) | Msg::Eof => true,
                _ => false,
            };
            if counted {
                self.commands.fetch_sub(1, Ordering::SeqCst);
            }
            self.handle(msg);
            if self.done {
                return;
            }
            // After whatever the message was: the texts said elsewhere get their turn when
            // nothing of the PC's waits.
            self.polish_waiting_now();
        }
    }

    /// Handles one message; `Shutdown` and the end of input set `done`.
    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Eof | Msg::Command(Command::Shutdown) => self.done = true,
            Msg::Command(Command::Prepare { project }) => {
                if let Some(project) = project {
                    self.build_glossary(project);
                }
            }
            Msg::Command(Command::Start {
                utterance,
                project,
                polish,
                format,
                terms,
            }) => self.start(utterance, project, polish, format, terms),
            Msg::Command(Command::Stop) => self.stop(),
            Msg::Command(Command::Cancel) => self.cancel(),
            Msg::Command(Command::Polish {
                request,
                text,
                project,
                typed,
                instruction,
            }) => self.polish_text(request, text, project, typed, instruction),
            Msg::Audio { generation, pcm } => {
                if generation == self.generation && self.capture_open {
                    if let Some(bands) = self.bands.push(&pcm) {
                        self.out.emit(&Event::Bands { bands });
                    }
                    for block in self.blocks.push(&pcm) {
                        self.block(block, true);
                    }
                }
            }
            Msg::CaptureError { generation, error } => {
                if generation == self.generation && self.capture_open {
                    self.capture_failed(error);
                }
            }
            Msg::Loaded(result) => self.loaded(result),
            Msg::Glossary { project, terms } => {
                self.building.remove(&project);
                self.pools.insert(project, terms);
            }
            Msg::Polisher(result) => self.polisher_started(result),
        }
    }

    /// The next message, or `None` when the keep-warm deadline passed.
    fn next(&mut self) -> Option<Msg> {
        if let Some(msg) = self.deferred.pop_front() {
            return Some(msg);
        }
        match self.deadline {
            None => self.rx.recv().ok(),
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.rx.recv_timeout(left) {
                    Ok(msg) => Some(msg),
                    Err(RecvTimeoutError::Timeout) => {
                        eprintln!("tiro-engine: kept warm long enough, exiting");
                        None
                    }
                    Err(RecvTimeoutError::Disconnected) => None,
                }
            }
        }
    }

    fn start(
        &mut self,
        utterance: u64,
        project: Option<PathBuf>,
        polish: bool,
        format: bool,
        more: Vec<String>,
    ) {
        self.deadline = None;
        // A dictation still running is dropped without a word, as the pipeline does.
        self.close_capture(false);
        self.pending = None;
        self.active = false;
        self.reopens = 0;
        let mut terms = self.pool(project);
        terms.extend(more);
        self.polish_now = polish;
        self.stop_waiting = false;
        if let Models::Ready(pipeline) = &mut self.models {
            pipeline.set_format(format);
        }
        self.format = format;
        if let Models::Failed(e) = &self.models {
            let e = e.clone();
            self.out.failed(&e);
            self.utterance_ended();
            return;
        }
        if let Err(e) = self.open_capture() {
            self.out.failed(&e);
            self.utterance_ended();
            return;
        }
        self.active = true;
        // The server is needed only by a dictation that did start.
        if polish {
            self.start_polisher();
        }
        if matches!(self.models, Models::Loading) {
            self.out.state(VoiceState::Preparing);
            self.pending = Some(Pending {
                utterance,
                terms,
                backlog: Vec::new(),
                stop: false,
            });
            return;
        }
        self.begin(utterance, terms);
    }

    /// Starts the pipeline on an utterance (the models are ready).
    fn begin(&mut self, utterance: u64, terms: Vec<String>) {
        if let Models::Ready(pipeline) = &mut self.models {
            if let Some(current) = pipeline.set_polisher(None) {
                self.spare = Some(current);
            }
            if self.polish_now {
                pipeline.set_polisher(self.spare.take());
            }
            pipeline.set_format(self.format);
            pipeline.start(utterance, terms);
        }
        self.after_pipeline();
    }

    fn stop(&mut self) {
        self.close_capture(true);
        if let Some(pending) = &mut self.pending {
            pending.stop = true;
            return;
        }
        // While the polisher starts, the final pass runs and its text waits for it.
        self.stop_waiting = self.polish_now && self.starter.is_some();
        if let Models::Ready(pipeline) = &mut self.models {
            if self.stop_waiting {
                pipeline.stop_awaiting_polisher();
            } else {
                pipeline.stop();
            }
        }
        self.after_pipeline();
    }

    fn cancel(&mut self) {
        self.stop_waiting = false;
        self.close_capture(false);
        if self.pending.take().is_some() {
            self.out.state(VoiceState::Cancelled);
            self.utterance_ended();
            return;
        }
        if let Models::Ready(pipeline) = &mut self.models {
            pipeline.cancel();
        }
        self.after_pipeline();
    }

    /// The microphone was lost while listening: the dictation goes on with another one
    /// there is (`Capture::open` picks it), up to [`REOPENS`] times. Without any, or when the
    /// system refuses, it ends with that failure; nothing is tried again until the next one.
    fn capture_failed(&mut self, mut error: EngineError) {
        eprintln!("tiro-engine: {}", error.message);
        self.close_capture(false);
        if error.failure != VoiceFailure::MicrophoneDenied && self.reopens < REOPENS {
            self.reopens += 1;
            match self.open_capture() {
                Ok(()) => {
                    eprintln!("tiro-engine: the microphone was lost; another one listens");
                    return;
                }
                Err(e) => {
                    eprintln!("tiro-engine: no other microphone: {}", e.message);
                    error = e;
                }
            }
        }
        if self.pending.take().is_some() {
            self.out.failed(&error);
            self.utterance_ended();
            return;
        }
        if let Models::Ready(pipeline) = &mut self.models {
            pipeline.abort(error);
        }
        self.after_pipeline();
    }

    fn loaded(&mut self, result: Result<Engines, EngineError>) {
        match result {
            Ok(engines) => {
                let out = self.out.clone();
                let ended = self.ended.clone();
                let sink = Box::new(move |event: Event| {
                    if let Event::State { state, .. } = &event {
                        if matches!(
                            state,
                            VoiceState::Done | VoiceState::Cancelled | VoiceState::Failed
                        ) {
                            ended.store(true, Ordering::Release);
                        }
                    }
                    out.emit(&event);
                });
                let mut pipeline = Pipeline::new(engines, sink);
                // Only the quality level's final pass uses the name; Parakeet ignores it.
                pipeline.name_language(
                    self.options.best && manifest::installed(&self.options.home, VoicePart::Quality),
                );
                pipeline.set_interrupt(self.interrupt.clone());
                pipeline.keep_audio(self.options.home.join("pending.wav"));
                self.models = Models::Ready(pipeline);
                self.out.emit(&Event::Ready);
                let Some(pending) = self.pending.take() else {
                    if !self.active {
                        self.deadline = Some(Instant::now() + self.keep_warm);
                    }
                    return;
                };
                self.begin(pending.utterance, pending.terms);
                // What was heard while loading, without levels: that moment has passed.
                for block in pending.backlog {
                    self.block(block, false);
                }
                if pending.stop {
                    self.stop();
                }
            }
            Err(e) => {
                eprintln!("tiro-engine: loading the models: {}", e.message);
                self.out.failed(&e);
                self.models = Models::Failed(e);
                self.close_capture(false);
                self.pending = None;
                self.utterance_ended();
            }
        }
    }

    /// One block of the current utterance; `meter` emits its level.
    fn block(&mut self, block: Vec<f32>, meter: bool) {
        if let Some(pending) = &mut self.pending {
            pending.backlog.push(block);
            return;
        }
        let Models::Ready(pipeline) = &mut self.models else {
            return;
        };
        if !pipeline.listening() {
            return;
        }
        if meter {
            self.metered += 1;
            let at = Duration::from_secs_f64(self.metered as f64 * BLOCK as f64 / RATE as f64);
            if let Some(level) = self.level.push(&block, at) {
                self.out.emit(&Event::Level { level });
            }
        }
        pipeline.audio(&block);
        self.after_pipeline();
    }

    /// Notices the end of the utterance, which may come from inside the pipeline (the cap, an
    /// engine failure).
    fn after_pipeline(&mut self) {
        if self.ended.swap(false, Ordering::AcqRel) {
            self.close_capture(false);
            self.utterance_ended();
        }
    }

    fn utterance_ended(&mut self) {
        self.active = false;
        self.deadline = Some(Instant::now() + self.keep_warm);
    }

    /// Whether the PC comes first now: a dictation is underway, or a command of it waits.
    fn pc_first(&self) -> bool {
        self.active || self.commands.load(Ordering::SeqCst) > 0
    }

    /// Polishes the texts said elsewhere that wait, oldest first, one at a time while no
    /// dictation is underway, no command waits and the polisher is up; the rest wait. One
    /// that waited longer than its asker waits is answered without a polish.
    fn polish_waiting_now(&mut self) {
        while let Some(first) = self.polish_waiting.front() {
            if first.since.elapsed() > polish_wait(&first.text) {
                let request = first.request;
                self.polish_waiting.pop_front();
                self.out.emit(&Event::Polished {
                    request,
                    text: None,
                });
                continue;
            }
            if self.pc_first() {
                return;
            }
            let Some(waiting) = self.polish_waiting.pop_front() else {
                return;
            };
            if !self.polish_now_with_polisher(&waiting) {
                self.polish_waiting.push_front(waiting);
                return;
            }
        }
    }

    fn open_capture(&mut self) -> Result<(), EngineError> {
        self.generation += 1;
        self.blocks = Blocks::default();
        self.level = Level::new(LEVELS_PER_SEC);
        self.metered = 0;
        let generation = self.generation;
        let (audio, errors) = (self.tx.clone(), self.tx.clone());
        self.capture.open(
            self.options.device.as_deref(),
            Box::new(move |pcm: &[f32]| {
                let _ = audio.send(Msg::Audio {
                    generation,
                    pcm: pcm.to_vec(),
                });
            }),
            Box::new(move |error| {
                let _ = errors.send(Msg::CaptureError { generation, error });
            }),
        )?;
        self.capture_open = true;
        Ok(())
    }

    /// Closes the microphone. With `keep_tail`, the audio it had already sent is taken, and
    /// the last partial block is padded, so the end of the speech is not cut.
    fn close_capture(&mut self, keep_tail: bool) {
        if !self.capture_open {
            return;
        }
        self.capture_open = false;
        self.capture.close();
        // Every block is on the channel now: close joined the thread that sends them.
        let mut tail = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Audio { generation, pcm } if generation == self.generation => {
                    if keep_tail {
                        tail.extend(self.blocks.push(&pcm));
                    }
                }
                Msg::Audio { .. } | Msg::CaptureError { .. } => {}
                other => self.deferred.push_back(other),
            }
        }
        if keep_tail {
            tail.extend(self.blocks.finish());
        }
        self.blocks = Blocks::default();
        self.generation += 1;
        for block in tail {
            self.block(block, false);
        }
    }

    /// The pool of terms for a dictation in `project`: its glossary when built, else the
    /// owner's terms, while the glossary is built for the next one.
    fn pool(&mut self, project: Option<PathBuf>) -> Vec<String> {
        let Some(project) = project else {
            return self.options.glossary.clone();
        };
        match self.pools.get(&project) {
            Some(terms) => terms.clone(),
            None => {
                let terms = self.options.glossary.clone();
                self.build_glossary(project);
                terms
            }
        }
    }

    fn build_glossary(&mut self, project: PathBuf) {
        if !self.building.insert(project.clone()) {
            return;
        }
        let owner = self.options.glossary.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let terms = glossary::build(&project, &owner).terms;
            let _ = tx.send(Msg::Glossary { project, terms });
        });
    }

    /// Starts the polisher on a thread, once, when its model is installed.
    fn start_polisher(&mut self) {
        if self.polisher_started || !self.polish.available() {
            return;
        }
        self.polisher_started = true;
        let source = self.polish.clone();
        let tx = self.tx.clone();
        self.starter = Some(std::thread::spawn(move || {
            let _ = tx.send(Msg::Polisher(source.start()));
        }));
    }

    fn polisher_started(&mut self, result: Result<Box<dyn Polisher>, EngineError>) {
        self.place_polisher(result);
        if std::mem::take(&mut self.stop_waiting) {
            if let Models::Ready(pipeline) = &mut self.models {
                pipeline.polisher_ready();
            }
            self.after_pipeline();
        }
    }

    fn place_polisher(&mut self, result: Result<Box<dyn Polisher>, EngineError>) {
        if let Some(starter) = self.starter.take() {
            let _ = starter.join();
        }
        let polisher = match result {
            Ok(polisher) => polisher,
            Err(e) => {
                eprintln!("tiro-engine: starting the polisher: {}", e.message);
                // The next dictation that asks for polish tries again.
                self.polisher_started = false;
                for waiting in std::mem::take(&mut self.polish_waiting) {
                    self.out.emit(&Event::Polished {
                        request: waiting.request,
                        text: None,
                    });
                }
                return;
            }
        };
        match &mut self.models {
            Models::Ready(pipeline) if self.active && self.polish_now => {
                if let Some(old) = pipeline.set_polisher(Some(polisher)) {
                    self.spare = Some(old);
                }
            }
            _ => self.spare = Some(polisher),
        }
    }

    /// `Polish`: a text said elsewhere, polished as a dictation's final text is. Answered at
    /// once without a polish model; else as soon as the polisher is up, which this starts
    /// when it is not.
    fn polish_text(
        &mut self,
        request: u64,
        text: String,
        project: Option<PathBuf>,
        typed: bool,
        instruction: Option<String>,
    ) {
        if !self.polish.available() {
            self.out.emit(&Event::Polished {
                request,
                text: None,
            });
            return;
        }
        let pool = self.pool(project);
        // Queued behind what came before it; the run loop polishes it when the PC has
        // nothing waiting, so a dictation's live text, levels and polish never wait.
        self.polish_waiting.push_back(Waiting {
            request,
            text,
            typed,
            pool,
            instruction,
            since: Instant::now(),
        });
        self.start_polisher();
    }

    /// Polishes `text` for `request` with the polisher that is up, borrowed from the
    /// dictation that holds it when one does, and answers. False when none is up yet.
    fn polish_now_with_polisher(&mut self, waiting: &Waiting) -> bool {
        let (request, text, pool) = (waiting.request, waiting.text.as_str(), &waiting.pool);
        let (mut polisher, from_pipeline) = match self.spare.take() {
            Some(polisher) => (polisher, false),
            None => match &mut self.models {
                Models::Ready(pipeline) => match pipeline.set_polisher(None) {
                    Some(polisher) => (polisher, true),
                    None => return false,
                },
                _ => return false,
            },
        };
        // Called when no command waits: a raised interrupt is stale and is cleared, and a
        // command that comes while this is written (counted before it is sent) ends it.
        let (interrupt, commands) = (self.interrupt.clone(), self.commands.clone());
        let cut = || interrupt.load(Ordering::SeqCst) || commands.load(Ordering::SeqCst) > 0;
        let text = match &waiting.instruction {
            Some(instruction) => {
                crate::pipeline::edit_guarded(polisher.as_mut(), text, instruction, &self.interrupt, &cut)
            }
            None => polish_guarded(
                polisher.as_mut(),
                text,
                pool,
                waiting.typed,
                true,
                &self.interrupt,
                &cut,
            ),
        };
        match &mut self.models {
            Models::Ready(pipeline) if from_pipeline => {
                pipeline.set_polisher(Some(polisher));
            }
            _ => self.spare = Some(polisher),
        }
        self.out.emit(&Event::Polished { request, text });
        // A polish is use: the keep-warm time starts again after it.
        if self.deadline.is_some() {
            self.deadline = Some(Instant::now() + self.keep_warm);
        }
        true
    }

    /// Lets go of the microphone and stops every child: the polisher's server is killed by
    /// its handle when dropped, including one still starting.
    fn shut_down(&mut self) {
        self.close_capture(false);
        self.models = Models::Loading;
        self.spare = None;
        if let Some(starter) = self.starter.take() {
            let _ = starter.join();
        }
        self.deferred.clear();
        while self.rx.try_recv().is_ok() {}
    }
}

#[cfg(feature = "testing")]
mod script {
    use super::{Backend, PolishSource};
    use crate::capture::{Capture, OnBlock, OnError, WavCapture};
    use crate::engine::{
        EngineError, FixedPolisher, FixedTranscriber, LiveText, Polisher, ScriptedStreamer,
        Streamer,
    };
    use crate::pipeline::Engines;
    use crate::types::VoiceFailure;
    use serde::Deserialize;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    #[derive(Debug, Default, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Script {
        wav: PathBuf,
        live: Vec<(String, String)>,
        echo: bool,
        language: Option<String>,
        #[serde(rename = "final")]
        final_text: String,
        polished: Option<String>,
        polish_delay_ms: u64,
        polish_start_ms: u64,
        load_delay_ms: u64,
        load_failure: Option<String>,
        open_failure: Option<VoiceFailure>,
        capture_error: Option<CaptureError>,
        crash_after_blocks: Option<usize>,
        exit_at_start: Option<PathBuf>,
        devices: Vec<String>,
        gpu: Option<String>,
        gpu_mib: Option<u64>,
        gpu_shared: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CaptureError {
        after_ms: u64,
        failure: VoiceFailure,
        /// How many streams are lost; every one when absent.
        #[serde(default)]
        streams: Option<usize>,
        /// Opening another microphone after the loss fails with this.
        #[serde(default)]
        then_open_failure: Option<VoiceFailure>,
    }

    fn scripted(failure: VoiceFailure) -> EngineError {
        EngineError {
            failure,
            message: "scripted".into(),
        }
    }

    pub(super) fn backend(path: &Path) -> Result<Backend, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("test script {}: {e}", path.display()))?;
        let script: Script = serde_json::from_str(&text)
            .map_err(|e| format!("test script {}: {e}", path.display()))?;
        let mut capture = WavCapture::new(&script.wav);
        if let Some(failure) = script.open_failure {
            capture = capture.fail_open(scripted(failure));
        }
        if let Some(error) = &script.capture_error {
            capture = capture.fail_at(
                Duration::from_millis(error.after_ms),
                scripted(error.failure),
            );
            if let Some(n) = error.streams {
                capture = capture.fail_streams(n);
            }
            if let Some(failure) = error.then_open_failure {
                capture = capture.fail_after_loss(scripted(failure));
            }
        }
        let polished = script.polished.clone();
        let polish_delay = Duration::from_millis(script.polish_delay_ms);
        let polish_start = Duration::from_millis(script.polish_start_ms);
        let devices = script.devices.clone();
        let gpu = script.gpu.clone();
        let (gpu_mib, gpu_shared) = (script.gpu_mib, script.gpu_shared);
        let capture: Box<dyn Capture> = match script.exit_at_start.clone() {
            Some(marker) => Box::new(ExitAtStart {
                inner: capture,
                marker,
            }),
            None => Box::new(capture),
        };
        Ok(Backend {
            capture,
            load: Box::new(move || load(script)),
            polish: Arc::new(FixedSource(polished, polish_delay, polish_start)),
            devices,
            gpu,
            gpu_mib,
            gpu_shared,
            keep_warm_unit: Duration::from_secs(1),
        })
    }

    fn load(script: Script) -> Result<Engines, EngineError> {
        std::thread::sleep(Duration::from_millis(script.load_delay_ms));
        if let Some(message) = script.load_failure {
            return Err(EngineError {
                failure: VoiceFailure::ModelsMissing,
                message,
            });
        }
        let streamer: Box<dyn Streamer> = if script.echo {
            Box::new(Echo::default())
        } else {
            let live = script
                .live
                .into_iter()
                .map(|(committed, tentative)| LiveText {
                    committed,
                    tentative,
                })
                .collect();
            Box::new(ScriptedStreamer::new(live, script.language.as_deref()))
        };
        Ok(Engines {
            streamer: Box::new(Crashing {
                inner: streamer,
                after: script.crash_after_blocks,
                fed: 0,
            }),
            parakeet: Box::new(FixedTranscriber::new(&script.final_text)),
            nemotron: Box::new(FixedTranscriber::new(&script.final_text)),
            polisher: None,
        })
    }

    /// One token per block: its peak sample times 32 768 / 1 000, rounded.
    #[derive(Default)]
    struct Echo {
        tokens: Vec<String>,
    }

    impl Streamer for Echo {
        fn begin(&mut self) -> Result<(), EngineError> {
            self.tokens.clear();
            Ok(())
        }

        fn feed(&mut self, block: &[f32]) -> Result<LiveText, EngineError> {
            let peak = block.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            self.tokens
                .push(format!("{}", (peak * 32_768.0 / 1_000.0).round() as i64));
            Ok(LiveText {
                committed: self.tokens.join(" "),
                tentative: String::new(),
            })
        }

        fn finish(&mut self) -> Result<LiveText, EngineError> {
            Ok(LiveText {
                committed: self.tokens.join(" "),
                tentative: String::new(),
            })
        }

        fn language(&self) -> Option<String> {
            None
        }
    }

    /// Exits with code 0 when the microphone is opened (a `Start` was taken) and `marker`
    /// does not exist yet, creating it: the next worker goes on.
    struct ExitAtStart {
        inner: WavCapture,
        marker: PathBuf,
    }

    impl Capture for ExitAtStart {
        fn open(
            &mut self,
            device: Option<&str>,
            on_block: OnBlock,
            on_error: OnError,
        ) -> Result<(), EngineError> {
            if !self.marker.exists() {
                let _ = std::fs::write(&self.marker, b"exited");
                eprintln!("tiro-engine: scripted exit at start");
                std::process::exit(0);
            }
            self.inner.open(device, on_block, on_error)
        }

        fn close(&mut self) {
            self.inner.close();
        }

        fn devices() -> Vec<String> {
            Vec::new()
        }
    }

    /// Ends the process after `after` blocks, as a crash in native code would.
    struct Crashing {
        inner: Box<dyn Streamer>,
        after: Option<usize>,
        fed: usize,
    }

    impl Streamer for Crashing {
        fn begin(&mut self) -> Result<(), EngineError> {
            self.inner.begin()
        }

        fn feed(&mut self, block: &[f32]) -> Result<LiveText, EngineError> {
            self.fed += 1;
            if self.after.is_some_and(|n| self.fed >= n) {
                eprintln!("tiro-engine: scripted crash");
                std::process::exit(3);
            }
            self.inner.feed(block)
        }

        fn finish(&mut self) -> Result<LiveText, EngineError> {
            self.inner.finish()
        }

        fn language(&self) -> Option<String> {
            self.inner.language()
        }
    }

    /// The script's polisher: its answer, after its delay.
    struct FixedSource(Option<String>, Duration, Duration);

    impl PolishSource for FixedSource {
        fn available(&self) -> bool {
            self.0.is_some()
        }

        fn start(&self) -> Result<Box<dyn Polisher>, EngineError> {
            std::thread::sleep(self.2);
            let fixed = FixedPolisher::new(Ok(self.0.clone().unwrap_or_default()));
            Ok(Box::new(Slow(fixed, self.1)))
        }
    }

    struct Slow(FixedPolisher, Duration);

    impl Polisher for Slow {
        fn polish(
            &mut self,
            ask: &crate::improve::Ask,
            timeout: Duration,
            partial: &mut dyn FnMut(&str) -> bool,
        ) -> Result<String, EngineError> {
            std::thread::sleep(self.1);
            self.0.polish(ask, timeout, partial)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn parse_reads_every_option() {
        let o = parse(args(&[
            "--home",
            "h",
            "--runtime",
            "r",
            "--device",
            "Mic",
            "--keep-warm",
            "5",
            "--threads",
            "3",
            "--glossary",
            " Argoz, Flutter ,,",
        ]))
        .unwrap();
        assert_eq!(o.home, PathBuf::from("h"));
        assert_eq!(o.runtime, PathBuf::from("r"));
        assert_eq!(o.device.as_deref(), Some("Mic"));
        assert_eq!(o.keep_warm, Some(5));
        assert_eq!(o.threads, 3);
        assert_eq!(o.glossary, ["Argoz", "Flutter"]);
        assert!(!o.list_devices);
    }

    #[test]
    fn parse_defaults_the_runtime_beside_the_executable() {
        let o = parse(args(&["--home", "h"])).unwrap();
        assert!(o.runtime.ends_with("runtime"), "{:?}", o.runtime);
        assert_eq!(o.keep_warm, None);
        assert!(o.threads >= 1);
    }

    #[test]
    fn parse_refuses_what_it_does_not_know() {
        assert!(parse(args(&[])).is_err());
        assert!(parse(args(&["--home"])).is_err());
        assert!(parse(args(&["--home", "h", "--keep-warm", "0"])).is_err());
        assert!(parse(args(&["--home", "h", "--bogus"])).is_err());
        assert!(parse(args(&["--list-devices"])).is_ok());
    }
}
