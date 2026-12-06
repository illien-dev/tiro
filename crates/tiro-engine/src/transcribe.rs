//! The speech engines of transcribe.cpp, through its C API in `transcribe.dll`: Nemotron
//! streaming for the live text and for the final pass outside Parakeet's languages, Parakeet
//! for the final pass. Parakeet runs on the first discrete GPU the Vulkan backend registers,
//! when there is one ([`discrete_gpu`]), else on the CPU; a load or a pass that fails on the GPU
//! is done again on the CPU. Nemotron stays on the CPU: its streamer and its offline session
//! share one model, and the live stream feeds it every 80 ms. The C declarations are in
//! `transcribe/ffi.rs`.

mod ffi;

use crate::engine::{EngineError, LiveText, Streamer, Transcriber};
use crate::types::VoiceFailure;
use ffi::*;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The version of transcribe.cpp these declarations are for (`MAJOR.MINOR.PATCH`).
const VERSION: &str = "0.5.2";
/// How far the streaming encoder looks ahead, in its 80 ms frames (the spike's choice).
const ATT_CONTEXT_RIGHT: i32 = 3;
/// The silence a final pass on a GPU is warmed up with: 2 s at 16 kHz.
const WARM_UP_SAMPLES: usize = 32_000;
/// The silence a final pass on the CPU is warmed up with: 0.1 s, as much as a longer one.
const CPU_WARM_UP_SAMPLES: usize = 1_600;
/// The most CPU threads the final pass and the polish use.
const MAX_THREADS: u32 = 16;
/// The most the live stream uses: its blocks are small, and more threads only make its
/// slowest ones slower.
const MAX_STREAM_THREADS: u32 = 8;

/// The CPUs this process may run on: the logical ones, less those its affinity leaves out
/// (which the standard library's count ignores on Windows).
pub fn usable_cpus() -> u32 {
    let all = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn GetProcessAffinityMask(process: *mut c_void, mine: *mut usize, system: *mut usize) -> i32;
        }
        let (mut mine, mut system) = (0usize, 0usize);
        // SAFETY: the pseudo-handle of this process and two out-pointers to locals.
        let known = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut mine, &mut system) } != 0;
        if known && mine != 0 {
            return mine.count_ones().min(all);
        }
    }
    all
}

/// The threads for `cpus` CPUs: all of them, 16 at most.
pub fn threads_of(cpus: u32) -> u32 {
    cpus.clamp(1, MAX_THREADS)
}

/// The threads for the polish: the CPUs the process may use, 16 at most. It gains from the
/// second thread of each core, and collapses with more threads than CPUs
/// (`docs/reports/2026-12-cpu-speed.md`).
pub fn threads() -> u32 {
    threads_of(usable_cpus())
}

/// The threads for the speech models on `cpus` CPUs: those of [`threads_of`] with two CPUs
/// left to the other programs, one where there are fewer than eight, none under four. The
/// speech models run above the other programs and their threads wait for each other in a
/// loop: with a thread on every CPU, another program at work on a few of them is stopped for
/// up to 1.8 s at a time, and the final text comes 7 to 23 s after the stop where it takes
/// 0.6 s with the CPUs left. Alone, the text comes as soon either way.
pub fn speech_threads_of(cpus: u32) -> u32 {
    let spare = match cpus {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    threads_of(cpus - spare)
}

/// The threads for the final pass, and for the live stream within its own limit
/// ([`stream_threads`]).
pub fn speech_threads() -> u32 {
    speech_threads_of(usable_cpus())
}

/// The threads for the live stream, of the `threads` the other engines take.
pub fn stream_threads(threads: u32) -> u32 {
    threads.min(MAX_STREAM_THREADS)
}

/// The language to name to a model that declares `supported`, for a `requested` locale or
/// code: the same one, else the one with its prefix ("es-US" -> "es", "es" -> "es-US"), else
/// `None`, which lets the model detect it.
pub fn pick_language(requested: Option<&str>, supported: &[String]) -> Option<String> {
    let norm = |s: &str| s.trim().replace('_', "-").to_ascii_lowercase();
    let prefix = |s: &str| s.split('-').next().unwrap_or_default().to_string();
    let want = norm(requested?);
    if want.is_empty() {
        return None;
    }
    let lang = prefix(&want);
    supported
        .iter()
        .find(|s| norm(s) == want)
        .or_else(|| supported.iter().find(|s| norm(s) == lang))
        .or_else(|| supported.iter().find(|s| prefix(&norm(s)) == lang))
        .cloned()
}

/// The last locale tag in Nemotron's raw text, such as `<es-ES>`: the language it heard. It
/// closes each sentence (speech after the last full stop has none), and
/// `transcribe_detected_language` stays empty for this model, so this is where it is read.
pub fn language_tag(raw: &str) -> Option<String> {
    let is_tag = |inner: &str| {
        let mut parts = inner.split('-');
        let lang = parts.next().unwrap_or_default();
        let region = parts.next();
        (2..=3).contains(&lang.len())
            && lang.chars().all(|c| c.is_ascii_alphabetic())
            && region.is_none_or(|r| {
                (2..=4).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric())
            })
            && parts.next().is_none()
    };
    raw.split_whitespace()
        .rev()
        .filter_map(|word| word.strip_prefix('<')?.strip_suffix('>'))
        .find(|inner| is_tag(inner))
        .map(str::to_string)
}

/// What a compute device is, as ggml classifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Cpu,
    /// A GPU with its own memory.
    Gpu,
    /// A GPU that shares the system's memory.
    IntegratedGpu,
    /// A host-memory accelerator (BLAS, AMX) or anything else.
    Other,
}

/// A compute device registered with the runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Human-readable, such as "AMD Radeon RX 7900 XTX".
    pub description: String,
    /// The vendor kind: "cpu", "vulkan", ...
    pub kind: String,
    pub device_type: DeviceType,
}

/// The device Parakeet runs on among `devices`: the first discrete GPU, or `None` for the
/// CPU. An integrated GPU is passed over, as for the polish (`llama.rs`): beside the CPU it
/// shares its memory with, it was no faster. An Apple chip's GPU, which Metal names, is taken
/// whichever of the two the backend calls it: a Mac has no other.
pub fn discrete_gpu(devices: &[Device]) -> Option<usize> {
    devices
        .iter()
        .position(|d| d.kind == "metal" || (d.device_type == DeviceType::Gpu && d.kind != "cpu"))
}

/// The backends the library may register (`TRANSCRIBE_BACKEND_MASK_*`): the CPU, and with
/// `gpu` the one a GPU is reached through, Metal on a Mac and Vulkan elsewhere.
pub fn backends(gpu: bool, mac: bool) -> u32 {
    match (gpu, mac) {
        (false, _) => TRANSCRIBE_BACKEND_MASK_CPU,
        (true, true) => TRANSCRIBE_BACKEND_MASK_CPU | TRANSCRIBE_BACKEND_MASK_METAL,
        (true, false) => TRANSCRIBE_BACKEND_MASK_CPU | TRANSCRIBE_BACKEND_MASK_VULKAN,
    }
}

fn error(failure: VoiceFailure, message: impl Into<String>) -> EngineError {
    EngineError {
        failure,
        message: message.into(),
    }
}

/// A C string the library owns, copied; empty for null.
///
/// # Safety
/// `ptr` is null or a NUL-terminated string valid for the duration of the call.
unsafe fn owned(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

/// `len` bytes of text the library owns, copied; empty for null.
///
/// # Safety
/// `ptr` is null or points to `len` readable bytes.
unsafe fn owned_bytes(ptr: *const c_char, len: u64) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len as usize);
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Library messages go to stderr: stdout is the worker's line channel to argozd.
unsafe extern "C" fn log_to_stderr(level: c_int, msg: *const c_char, _userdata: *mut c_void) {
    // INFO (1) and DEBUG (4) and their continuations are dropped; WARN (2) and ERROR (3) kept.
    if matches!(level, 2 | 3) && !msg.is_null() {
        let text = CStr::from_ptr(msg).to_string_lossy();
        let _ = write!(std::io::stderr(), "transcribe: {text}");
    }
}

/// The library, loaded once per process: its compute backends cannot be loaded twice.
static LOADED: Mutex<Option<(PathBuf, &'static Api)>> = Mutex::new(None);

/// The file name of transcribe.cpp's library.
#[cfg(windows)]
pub const LIBRARY: &str = "transcribe.dll";
#[cfg(target_os = "macos")]
pub const LIBRARY: &str = "libtranscribe.dylib";
#[cfg(not(any(windows, target_os = "macos")))]
pub const LIBRARY: &str = "libtranscribe.so";

/// `transcribe.dll` loaded, with its CPU backend registered and, when asked, its Vulkan one.
#[derive(Clone, Copy)]
pub struct Runtime {
    api: &'static Api,
}

impl Runtime {
    /// Loads `<dir>/transcribe.dll` (with its ggml libraries beside it) and registers its CPU
    /// backend, and its Vulkan one too when `gpu`. A Vulkan module that cannot load (missing,
    /// no Vulkan loader, no driver) is skipped by the library and the CPU stays. The backends
    /// are registered once per process: a second call with the same `dir` returns the same
    /// runtime, whatever its `gpu`.
    pub fn load(dir: &Path, gpu: bool) -> Result<Runtime, EngineError> {
        let dll = std::path::absolute(dir.join(LIBRARY))
            .map_err(|e| error(VoiceFailure::ModelsMissing, e.to_string()))?;
        if !dll.is_file() {
            return Err(error(
                VoiceFailure::ModelsMissing,
                format!("not found: {}", dll.display()),
            ));
        }
        let dir = dll.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, api)) = loaded.as_ref() {
            return if *at == dir {
                Ok(Runtime { api })
            } else {
                Err(error(
                    VoiceFailure::Other,
                    format!("transcribe.dll is already loaded from {}", at.display()),
                ))
            };
        }
        let api = Api::load(&dll).map_err(|e| error(VoiceFailure::ModelsMissing, e))?;
        // SAFETY: the functions were found by their names in transcribe.dll; the version and
        // the struct sizes are checked before any struct is handed over.
        unsafe { start(&api, &dir, gpu)? };
        let api: &'static Api = Box::leak(Box::new(api));
        *loaded = Some((dir, api));
        Ok(Runtime { api })
    }

    /// Nemotron's streaming model: a streamer for the live text and, on a second session of
    /// the same model, a transcriber for the final pass outside Parakeet's languages.
    pub fn nemotron(
        &self,
        model: &Path,
        threads: u32,
    ) -> Result<(NemotronStreamer, OfflineTranscriber), EngineError> {
        let model = Model::load(self.api, model)?;
        // SAFETY: a live model handle and the kind's documented slot.
        let accepts = unsafe {
            (self.api.transcribe_model_accepts_ext_kind)(
                model.ptr,
                TRANSCRIBE_EXT_SLOT_STREAM,
                TRANSCRIBE_EXT_KIND_PARAKEET_STREAM,
            )
        };
        if !accepts {
            return Err(error(
                VoiceFailure::Other,
                "the live model does not take the streaming look-ahead setting",
            ));
        }
        let streamer = NemotronStreamer {
            session: Session::open(&model, stream_threads(threads))?,
            language: None,
            slot: None,
        };
        let transcriber = OfflineTranscriber {
            session: Session::open(&model, threads)?,
            on_cpu_again: None,
        };
        Ok((streamer, transcriber))
    }

    /// The compute devices registered, in the library's order.
    pub fn devices(&self) -> Vec<Device> {
        self.registered().into_iter().map(|(_, d)| d).collect()
    }

    fn registered(&self) -> Vec<(Handle, Device)> {
        let api = self.api;
        // SAFETY: the backends were registered by `start`; handles are runtime-owned and live
        // for the process, the info's strings as well.
        unsafe {
            let n = (api.transcribe_device_count)().max(0);
            (0..n)
                .filter_map(|i| {
                    let handle = (api.transcribe_device_get)(i);
                    if handle.is_null() {
                        return None;
                    }
                    let mut info = transcribe_device_info::default();
                    (api.transcribe_device_info_init)(&mut info);
                    if (api.transcribe_device_get_info)(handle, &mut info) != TRANSCRIBE_OK {
                        return None;
                    }
                    let device_type = match info.device_type {
                        TRANSCRIBE_DEVICE_TYPE_CPU => DeviceType::Cpu,
                        TRANSCRIBE_DEVICE_TYPE_GPU => DeviceType::Gpu,
                        TRANSCRIBE_DEVICE_TYPE_IGPU => DeviceType::IntegratedGpu,
                        _ => DeviceType::Other,
                    };
                    let description = match owned(info.description) {
                        d if d.is_empty() => owned(info.name),
                        d => d,
                    };
                    Some((
                        handle,
                        Device {
                            description,
                            kind: owned(info.kind),
                            device_type,
                        },
                    ))
                })
                .collect()
        }
    }

    /// `model` on the first discrete GPU, warmed up; `None` without one, or when the model
    /// does not load or run there. For the quality level's final model, which a CPU runs
    /// too slowly to be worth it.
    pub fn on_gpu(&self, model: &Path, threads: u32) -> Option<OfflineTranscriber> {
        let registered = self.registered();
        let devices: Vec<Device> = registered.iter().map(|(_, d)| d.clone()).collect();
        let (handle, device) = &registered[discrete_gpu(&devices)?];
        let warmed = Model::load_on(self.api, model, Some(*handle))
            .and_then(|m| Session::open(&m, threads))
            .and_then(|session| {
                let mut transcriber = OfflineTranscriber {
                    session,
                    on_cpu_again: Some((model.to_path_buf(), threads)),
                };
                transcriber.run(&vec![0.0; WARM_UP_SAMPLES], None)?;
                Ok(transcriber)
            });
        match warmed {
            Ok(transcriber) => Some(transcriber),
            Err(e) => {
                eprintln!(
                    "tiro-engine: {} does not load on {} ({})",
                    model.file_name().unwrap_or_default().to_string_lossy(),
                    device.description,
                    e.message
                );
                None
            }
        }
    }

    /// Parakeet: the final pass over a whole utterance in its 25 European languages, on the
    /// first discrete GPU when there is one and the model loads on it, else on the CPU.
    pub fn parakeet(&self, model: &Path, threads: u32) -> Result<OfflineTranscriber, EngineError> {
        let registered = self.registered();
        let devices: Vec<Device> = registered.iter().map(|(_, d)| d.clone()).collect();
        if let Some(i) = discrete_gpu(&devices) {
            let (handle, device) = &registered[i];
            // A GPU's first pass builds its pipelines, which takes longer than many passes
            // after it: it is done here, while the models load, not on the first dictation.
            // Silence is enough for it.
            let warmed = Model::load_on(self.api, model, Some(*handle))
                .and_then(|m| Session::open(&m, threads))
                .and_then(|session| {
                    let mut transcriber = OfflineTranscriber {
                        session,
                        on_cpu_again: Some((model.to_path_buf(), threads)),
                    };
                    transcriber.run(&vec![0.0; WARM_UP_SAMPLES], None)?;
                    Ok(transcriber)
                });
            match warmed {
                Ok(transcriber) => {
                    let on = match transcriber.on_cpu_again {
                        Some(_) => device.description.as_str(),
                        None => "the CPU, after a failed pass on the GPU",
                    };
                    eprintln!("tiro-engine: the final pass runs on {on}");
                    return Ok(transcriber);
                }
                Err(e) if e.failure == VoiceFailure::ModelsMissing => return Err(e),
                Err(e) => eprintln!(
                    "tiro-engine: the final pass does not load on {} ({}); it runs on the CPU",
                    device.description, e.message
                ),
            }
        }
        let model = Model::load(self.api, model)?;
        let mut transcriber = OfflineTranscriber {
            session: Session::open(&model, threads)?,
            on_cpu_again: None,
        };
        // On the CPU too the first pass sets up what every pass after it reuses: a moment of
        // silence does it here, while the models load, and the first dictation's final pass
        // comes sooner.
        transcriber.run(&vec![0.0; CPU_WARM_UP_SAMPLES], None)?;
        Ok(transcriber)
    }
}

/// Checks the library and registers its CPU backend, and its Vulkan one when `gpu`.
///
/// # Safety
/// `api` is transcribe.cpp's.
unsafe fn start(api: &Api, dir: &Path, gpu: bool) -> Result<(), EngineError> {
    let version = owned((api.transcribe_version)());
    let base: String = version
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if base != VERSION {
        return Err(error(
            VoiceFailure::ModelsMissing,
            format!("transcribe.dll is {version}, {VERSION} is needed"),
        ));
    }
    for (id, size, name) in ABI_SIZES {
        let theirs = (api.transcribe_abi_struct_size)(id);
        if theirs != size {
            return Err(error(
                VoiceFailure::ModelsMissing,
                format!("transcribe.dll: {name} is {theirs} bytes, {size} expected"),
            ));
        }
    }
    (api.transcribe_log_set)(Some(log_to_stderr), std::ptr::null_mut());
    let dir = CString::new(dir.to_string_lossy().as_bytes())
        .map_err(|_| error(VoiceFailure::Other, "a NUL in the runtime's path"))?;
    let mut params = transcribe_backend_init_params::default();
    (api.transcribe_backend_init_params_init)(&mut params);
    params.artifact_dir = dir.as_ptr();
    // Without `gpu`, CPU only: the Vulkan module is never opened, so no driver code runs.
    // With it, a Vulkan module that cannot load is skipped and the CPU stays (transcribe.h).
    params.allowed_backends = backends(gpu, cfg!(target_os = "macos"));
    let status = (api.transcribe_init_backends_ex)(&params);
    if status != TRANSCRIBE_OK {
        return Err(error(
            VoiceFailure::ModelsMissing,
            format!("no CPU backend: {}", status_text(api, status)),
        ));
    }
    Ok(())
}

fn status_text(api: &Api, status: transcribe_status) -> String {
    // SAFETY: the library returns a static string for any status.
    let text = unsafe { owned((api.transcribe_status_string)(status)) };
    format!("{text} ({status})")
}

/// The right to compute on one model. transcribe.h (threading, "KNOWN 0.x LIMITATION"): at
/// most one `transcribe_run`, `transcribe_run_batch` or *active stream* may be in flight across
/// all sessions of a model; serialised use of several sessions is supported. An active stream
/// holds the model from `transcribe_stream_begin` until it is finalised or reset, not just
/// during each call, so the streamer keeps a [`ComputeGuard`] for the whole stream and a run
/// takes one for its call.
///
/// Taking it never waits: the worker drives both engines from one thread, where waiting for
/// its own stream would never end. A run while a live stream holds the model is an error.
#[derive(Default)]
struct ComputeSlot {
    busy: AtomicBool,
}

impl ComputeSlot {
    /// The guard, or `None` while another one is held.
    fn try_take(self: &Arc<Self>) -> Option<ComputeGuard> {
        self.busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| ComputeGuard(self.clone()))
    }
}

/// Holds a model's [`ComputeSlot`]; dropping it frees the model for the next compute.
struct ComputeGuard(Arc<ComputeSlot>);

impl Drop for ComputeGuard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

fn model_busy() -> EngineError {
    error(
        VoiceFailure::Other,
        "the model is busy with another pass (one at a time per model)",
    )
}

/// A loaded model, freed when the last session using it is gone.
struct Model {
    api: &'static Api,
    ptr: Handle,
    languages: Vec<String>,
    compute: Arc<ComputeSlot>,
}

// SAFETY: transcribe.h's threading contract: `transcribe_model_*` functions (capabilities,
// feature probes, creating sessions) are thread-safe and a model may be shared across threads.
// Compute is not: at most one run or active stream across all its sessions at a time. That is
// enforced by `compute`, which every run and every stream takes before it starts.
unsafe impl Send for Model {}
unsafe impl Sync for Model {}

impl Model {
    /// The model on the CPU.
    fn load(api: &'static Api, path: &Path) -> Result<Arc<Model>, EngineError> {
        Model::load_on(api, path, None)
    }

    /// The model on `device`, a registered device's handle, or on the CPU when `None`.
    fn load_on(
        api: &'static Api,
        path: &Path,
        device: Option<Handle>,
    ) -> Result<Arc<Model>, EngineError> {
        if !path.is_file() {
            return Err(error(
                VoiceFailure::ModelsMissing,
                format!("model not found: {}", path.display()),
            ));
        }
        let c_path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| error(VoiceFailure::Other, "a NUL in the model's path"))?;
        let mut params = transcribe_model_load_params::default();
        let mut ptr: Handle = std::ptr::null_mut();
        // SAFETY: initialised params, a NUL-terminated path and an out-pointer.
        let status = unsafe {
            (api.transcribe_model_load_params_init)(&mut params);
            match device {
                // Exactly that device: the library never falls back to another by itself.
                Some(device) => {
                    params.backend = TRANSCRIBE_BACKEND_AUTO;
                    params.device = device;
                }
                None => params.backend = TRANSCRIBE_BACKEND_CPU,
            }
            (api.transcribe_model_load_file)(c_path.as_ptr(), &params, &mut ptr)
        };
        if status != TRANSCRIBE_OK || ptr.is_null() {
            let failure = if status == TRANSCRIBE_ERR_FILE_NOT_FOUND {
                VoiceFailure::ModelsMissing
            } else {
                VoiceFailure::Other
            };
            return Err(error(
                failure,
                format!("loading {}: {}", path.display(), status_text(api, status)),
            ));
        }
        let mut model = Model {
            api,
            ptr,
            languages: Vec::new(),
            compute: Arc::default(),
        };
        model.languages = model.languages();
        Ok(Arc::new(model))
    }

    /// The codes the model accepts as a language hint.
    fn languages(&self) -> Vec<String> {
        let mut caps = transcribe_capabilities::default();
        // SAFETY: an initialised struct; `languages` holds `n_languages` model-owned strings.
        unsafe {
            (self.api.transcribe_capabilities_init)(&mut caps);
            if (self.api.transcribe_model_get_capabilities)(self.ptr, &mut caps) != TRANSCRIBE_OK
                || caps.languages.is_null()
            {
                return Vec::new();
            }
            (0..caps.n_languages.max(0) as usize)
                .map(|i| owned(*caps.languages.add(i)))
                .filter(|s| !s.is_empty())
                .collect()
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: every session holds an Arc of the model, so none is left.
        unsafe { (self.api.transcribe_model_free)(self.ptr) }
    }
}

/// One session on a model: single-threaded, so it is owned by one engine.
struct Session {
    model: Arc<Model>,
    ptr: Handle,
}

// SAFETY: a session may be moved between threads as long as two threads never use it at the
// same time (transcribe.h); `&mut self` on every engine method guarantees that.
unsafe impl Send for Session {}

impl Session {
    fn open(model: &Arc<Model>, threads: u32) -> Result<Session, EngineError> {
        let api = model.api;
        let mut params = transcribe_session_params::default();
        let mut ptr: Handle = std::ptr::null_mut();
        // SAFETY: a live model, initialised params and an out-pointer.
        let status = unsafe {
            (api.transcribe_session_params_init)(&mut params);
            params.n_threads = threads.max(1) as c_int;
            (api.transcribe_session_init)(model.ptr, &params, &mut ptr)
        };
        if status != TRANSCRIBE_OK || ptr.is_null() {
            return Err(error(
                VoiceFailure::Other,
                format!("opening a session: {}", status_text(api, status)),
            ));
        }
        Ok(Session {
            model: model.clone(),
            ptr,
        })
    }

    fn api(&self) -> &'static Api {
        self.model.api
    }

    fn check(&self, status: transcribe_status, what: &str) -> Result<(), EngineError> {
        if status == TRANSCRIBE_OK {
            Ok(())
        } else {
            Err(error(
                VoiceFailure::Other,
                format!("{what}: {}", status_text(self.api(), status)),
            ))
        }
    }

    /// The language the model detected, if it did: the library's field, or else the locale
    /// tag at the end of the raw text (Nemotron's way).
    fn detected_language(&self) -> Option<String> {
        // SAFETY: a live session; the strings are copied before the next call on it.
        let (lang, raw) = unsafe {
            (
                owned((self.api().transcribe_detected_language)(self.ptr)),
                owned((self.api().transcribe_raw_text)(self.ptr)),
            )
        };
        if lang.is_empty() {
            language_tag(&raw)
        } else {
            Some(lang)
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the session is ours and no call on it is running (`&mut self`).
        unsafe { (self.api().transcribe_session_free)(self.ptr) }
    }
}

/// An offline pass over a whole utterance.
pub struct OfflineTranscriber {
    session: Session,
    /// On a GPU: the model and threads to load it with again on the CPU when a pass fails
    /// there (transcribe.h: a backend error is recovered so), once.
    on_cpu_again: Option<(PathBuf, u32)>,
}

impl OfflineTranscriber {
    /// The codes the model accepts as a language hint.
    pub fn languages(&self) -> &[String] {
        &self.session.model.languages
    }

    /// The language the model detected on the last run, when it was given none and detects.
    pub fn detected_language(&self) -> Option<String> {
        self.session.detected_language()
    }
}

impl Transcriber for OfflineTranscriber {
    fn run(&mut self, pcm: &[f32], language: Option<&str>) -> Result<String, EngineError> {
        if pcm.is_empty() {
            return Ok(String::new());
        }
        let api = self.session.api();
        let requested = language;
        let language = pick_language(language, &self.session.model.languages)
            .and_then(|l| CString::new(l).ok());
        let n = c_int::try_from(pcm.len())
            .map_err(|_| error(VoiceFailure::TooLong, "the utterance is too long"))?;
        let compute = self
            .session
            .model
            .compute
            .try_take()
            .ok_or_else(model_busy)?;
        let mut params = transcribe_run_params::default();
        // SAFETY: initialised params whose language outlives the call, and `n` samples.
        let status = unsafe {
            (api.transcribe_run_params_init)(&mut params);
            params.timestamps = TRANSCRIBE_TIMESTAMPS_NONE;
            params.language = language.as_ref().map_or(std::ptr::null(), |l| l.as_ptr());
            (api.transcribe_run)(self.session.ptr, pcm.as_ptr(), n, &params)
        };
        drop(compute);
        if matches!(status, TRANSCRIBE_ERR_BACKEND | TRANSCRIBE_ERR_OOM) {
            if let Some((path, threads)) = self.on_cpu_again.take() {
                eprintln!(
                    "tiro-engine: the final pass failed on the GPU ({}); it runs on the CPU",
                    status_text(api, status)
                );
                let model = Model::load(api, &path)?;
                self.session = Session::open(&model, threads)?;
                return self.run(pcm, requested);
            }
        }
        self.session.check(status, "final pass")?;
        // SAFETY: a session-owned string, copied before any other call on the session.
        let text = unsafe { owned((api.transcribe_full_text)(self.session.ptr)) };
        Ok(text.trim().to_string())
    }
}

/// Nemotron's cache-aware streaming, with a look-ahead of 3 frames and the library's own
/// commit policy; the language is detected.
pub struct NemotronStreamer {
    session: Session,
    language: Option<String>,
    /// The model's compute slot, held from `begin` until `finish`, or until the next `begin`
    /// or the drop when the utterance was dropped.
    slot: Option<ComputeGuard>,
}

impl NemotronStreamer {
    fn active(&self) -> Result<(), EngineError> {
        match self.slot {
            Some(_) => Ok(()),
            None => Err(error(VoiceFailure::Other, "no live stream")),
        }
    }
}

impl NemotronStreamer {
    fn text(&self) -> Result<LiveText, EngineError> {
        let api = self.session.api();
        let mut out = transcribe_stream_text::default();
        // SAFETY: an initialised struct; its pointers are copied before the next call.
        unsafe {
            (api.transcribe_stream_text_init)(&mut out);
            self.session.check(
                (api.transcribe_stream_get_text)(self.session.ptr, &mut out),
                "live text",
            )?;
            Ok(LiveText {
                committed: owned_bytes(out.committed_text, out.committed_text_bytes),
                tentative: owned_bytes(out.tentative_text, out.tentative_text_bytes),
            })
        }
    }

    /// The whole text after the stream finished: the model's own final hypothesis.
    fn final_text(&self) -> Result<String, EngineError> {
        let api = self.session.api();
        let mut out = transcribe_stream_text::default();
        // SAFETY: as in `text`.
        unsafe {
            (api.transcribe_stream_text_init)(&mut out);
            self.session.check(
                (api.transcribe_stream_get_text)(self.session.ptr, &mut out),
                "final live text",
            )?;
            Ok(owned_bytes(out.full_text, out.full_text_bytes))
        }
    }
}

impl Streamer for NemotronStreamer {
    fn begin(&mut self) -> Result<(), EngineError> {
        let api = self.session.api();
        self.language = None;
        // SAFETY: a live session; reset is not compute. A dropped utterance may have left the
        // stream active (begin refuses that), so it is reset before its slot is let go.
        unsafe { (api.transcribe_stream_reset)(self.session.ptr) };
        self.slot = None;
        self.slot = Some(
            self.session
                .model
                .compute
                .try_take()
                .ok_or_else(model_busy)?,
        );
        let mut run = transcribe_run_params::default();
        let mut stream = transcribe_stream_params::default();
        let mut ext = transcribe_parakeet_stream_ext::default();
        // SAFETY: initialised structs, all alive across the call (the library copies them).
        let status = unsafe {
            (api.transcribe_run_params_init)(&mut run);
            run.timestamps = TRANSCRIBE_TIMESTAMPS_NONE;
            run.language = std::ptr::null();
            (api.transcribe_parakeet_stream_ext_init)(&mut ext);
            ext.att_context_right = ATT_CONTEXT_RIGHT;
            (api.transcribe_stream_params_init)(&mut stream);
            stream.commit_policy = TRANSCRIBE_STREAM_COMMIT_AUTO;
            stream.family = &ext.ext;
            (api.transcribe_stream_begin)(self.session.ptr, &run, &stream)
        };
        let begun = self.session.check(status, "starting the live text");
        if begun.is_err() {
            self.slot = None;
        }
        begun
    }

    fn feed(&mut self, block: &[f32]) -> Result<LiveText, EngineError> {
        self.active()?;
        if !block.is_empty() {
            let api = self.session.api();
            let n = c_int::try_from(block.len())
                .map_err(|_| error(VoiceFailure::Other, "audio block too large"))?;
            let mut update = transcribe_stream_update::default();
            // SAFETY: `n` samples and an initialised update struct.
            let status = unsafe {
                (api.transcribe_stream_update_init)(&mut update);
                (api.transcribe_stream_feed)(self.session.ptr, block.as_ptr(), n, &mut update)
            };
            self.session.check(status, "live text")?;
        }
        self.text()
    }

    fn finish(&mut self) -> Result<LiveText, EngineError> {
        self.active()?;
        let api = self.session.api();
        let mut update = transcribe_stream_update::default();
        // SAFETY: an initialised update struct.
        let status = unsafe {
            (api.transcribe_stream_update_init)(&mut update);
            (api.transcribe_stream_finalize)(self.session.ptr, &mut update)
        };
        // Finished or failed, the stream is no longer active: the model is free again.
        self.slot = None;
        self.session.check(status, "finishing the live text")?;
        // The language is known once the stream is finished: the tag closes the raw text.
        self.language = self.session.detected_language();
        Ok(LiveText {
            committed: self.final_text()?.trim().to_string(),
            tentative: String::new(),
        })
    }

    fn language(&self) -> Option<String> {
        self.language.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::ComputeSlot;
    use std::sync::Arc;

    #[test]
    fn one_compute_at_a_time_per_model() {
        let slot = Arc::new(ComputeSlot::default());
        let held = slot.try_take().expect("free at first");
        assert!(slot.try_take().is_none(), "taken twice");
        drop(held);
        assert!(
            slot.try_take().is_some(),
            "free again after the guard drops"
        );
    }

    #[test]
    fn a_guard_can_move_to_another_thread() {
        let slot = Arc::new(ComputeSlot::default());
        let held = slot.try_take().unwrap();
        std::thread::spawn(move || drop(held)).join().unwrap();
        assert!(slot.try_take().is_some());
    }
}
