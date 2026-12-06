//! The part of transcribe.cpp 0.5.2's C API (`transcribe.h`, `parakeet.h`) the engines use:
//! its structs, checked against the layout the official Python binding records, and its
//! functions, looked up in `transcribe.dll` once.

#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void};
use std::mem::{offset_of, size_of};
use std::path::Path;

pub type transcribe_status = c_int;
pub type Handle = *mut c_void;

pub const TRANSCRIBE_OK: transcribe_status = 0;
pub const TRANSCRIBE_ERR_FILE_NOT_FOUND: transcribe_status = 3;
/// Out of memory: on a GPU, its memory taken by something else.
pub const TRANSCRIBE_ERR_OOM: transcribe_status = 7;
/// A backend failed in use: recoverable by loading the model again on the CPU.
pub const TRANSCRIBE_ERR_BACKEND: transcribe_status = 8;
pub const TRANSCRIBE_BACKEND_AUTO: c_int = 0;
pub const TRANSCRIBE_BACKEND_CPU: c_int = 1;
pub const TRANSCRIBE_BACKEND_MASK_CPU: u32 = 0x0000_0001;
pub const TRANSCRIBE_BACKEND_MASK_METAL: u32 = 0x0000_0002;
pub const TRANSCRIBE_BACKEND_MASK_VULKAN: u32 = 0x0000_0004;
/// `transcribe_device_type`, ggml's own classification of a device.
pub const TRANSCRIBE_DEVICE_TYPE_CPU: c_int = 0;
pub const TRANSCRIBE_DEVICE_TYPE_GPU: c_int = 1;
pub const TRANSCRIBE_DEVICE_TYPE_IGPU: c_int = 2;
pub const TRANSCRIBE_TIMESTAMPS_NONE: c_int = 0;
pub const TRANSCRIBE_STREAM_COMMIT_AUTO: c_int = 0;
pub const TRANSCRIBE_EXT_SLOT_STREAM: c_int = 1;
/// `TRANSCRIBE_EXT_KIND_PARAKEET_STREAM` ("PKST"), the cache-aware streaming knobs.
pub const TRANSCRIBE_EXT_KIND_PARAKEET_STREAM: u32 = 0x5453_4B50;
/// Ids of `transcribe_abi_struct_size`.
pub const ABI_MODEL_LOAD_PARAMS: c_int = 0;
pub const ABI_SESSION_PARAMS: c_int = 1;
pub const ABI_RUN_PARAMS: c_int = 2;
pub const ABI_STREAM_PARAMS: c_int = 3;
pub const ABI_CAPABILITIES: c_int = 4;
pub const ABI_STREAM_UPDATE: c_int = 9;
pub const ABI_STREAM_TEXT: c_int = 10;
pub const ABI_EXT: c_int = 12;
pub const ABI_DEVICE_INFO: c_int = 13;
pub const ABI_BACKEND_INIT_PARAMS: c_int = 15;

/// Every struct here is plain data: integers, booleans and pointers, all valid when zero.
/// The library's `*_init` function fills each one before use.
macro_rules! zeroed {
    ($($t:ty),*) => {$(
        impl Default for $t {
            fn default() -> Self {
                // SAFETY: integers, bools and raw pointers, for which all-zero is valid.
                unsafe { std::mem::zeroed() }
            }
        }
    )*};
}

#[repr(C)]
pub struct transcribe_ext {
    pub size: u64,
    pub kind: u32,
}

#[repr(C)]
pub struct transcribe_backend_init_params {
    pub struct_size: u64,
    pub artifact_dir: *const c_char,
    pub allowed_backends: u32,
}

#[repr(C)]
pub struct transcribe_model_load_params {
    pub struct_size: u64,
    pub backend: c_int,
    pub device: *mut c_void,
    /// False, the default: the weights are served from the memory-mapped file where the
    /// device uses host memory (the CPU), so they are not the process's own memory.
    pub no_mmap: bool,
}

#[repr(C)]
pub struct transcribe_device_info {
    pub struct_size: u64,
    pub name: *const c_char,
    pub description: *const c_char,
    pub kind: *const c_char,
    pub device_id: *const c_char,
    pub memory_total: u64,
    pub memory_free: u64,
    pub device_type: c_int,
    pub device_uuid: *const c_char,
}

#[repr(C)]
pub struct transcribe_session_params {
    pub struct_size: u64,
    pub n_threads: c_int,
    pub kv_type: c_int,
    pub n_ctx: i32,
}

#[repr(C)]
pub struct transcribe_run_params {
    pub struct_size: u64,
    pub task: c_int,
    pub timestamps: c_int,
    pub pnc: c_int,
    pub itn: c_int,
    pub diarize: c_int,
    pub language: *const c_char,
    pub target_language: *const c_char,
    pub keep_special_tags: bool,
    pub family: *const transcribe_ext,
    pub spec_k_drafts: i32,
    pub vocabulary: *const *const c_char,
    pub n_vocabulary: i32,
    pub prompt: *const c_char,
    pub prefix: *const c_char,
}

#[repr(C)]
pub struct transcribe_capabilities {
    pub struct_size: u64,
    pub native_sample_rate: i32,
    pub n_languages: c_int,
    pub languages: *const *const c_char,
    pub max_timestamp_kind: c_int,
    pub supports_language_detect: bool,
    pub supports_translate: bool,
    pub supports_streaming: bool,
    pub supports_spec_decode: bool,
    pub max_audio_ms: i64,
    pub n_translate_target_languages: c_int,
    pub translate_target_languages: *const *const c_char,
}

#[repr(C)]
pub struct transcribe_stream_params {
    pub struct_size: u64,
    pub family: *const transcribe_ext,
    pub commit_policy: c_int,
    pub stable_prefix_agreement_n: u32,
}

#[repr(C)]
pub struct transcribe_stream_update {
    pub struct_size: u64,
    pub result_changed: bool,
    pub is_final: bool,
    pub revision: i32,
    pub input_received_ms: i64,
    pub audio_committed_ms: i64,
    pub buffered_ms: i64,
    pub committed_changed: bool,
    pub tentative_changed: bool,
}

#[repr(C)]
pub struct transcribe_stream_text {
    pub struct_size: u64,
    pub full_text: *const c_char,
    pub full_text_bytes: u64,
    pub committed_text: *const c_char,
    pub committed_text_bytes: u64,
    pub tentative_text: *const c_char,
    pub tentative_text_bytes: u64,
    pub raw_tentative_start_bytes: u64,
}

/// `parakeet.h`: the cache-aware streaming extension, used by Nemotron's streaming model.
#[repr(C)]
pub struct transcribe_parakeet_stream_ext {
    pub ext: transcribe_ext,
    pub att_context_right: i32,
}

zeroed!(
    transcribe_backend_init_params,
    transcribe_model_load_params,
    transcribe_device_info,
    transcribe_session_params,
    transcribe_run_params,
    transcribe_capabilities,
    transcribe_stream_params,
    transcribe_stream_update,
    transcribe_stream_text,
    transcribe_parakeet_stream_ext
);

/// The layout `_generated.py` (`STRUCT_LAYOUT`) records for x86-64.
const _: () = {
    assert!(size_of::<transcribe_ext>() == 16);
    assert!(offset_of!(transcribe_ext, kind) == 8);
    assert!(size_of::<transcribe_backend_init_params>() == 24);
    assert!(offset_of!(transcribe_backend_init_params, allowed_backends) == 16);
    assert!(size_of::<transcribe_model_load_params>() == 32);
    assert!(offset_of!(transcribe_model_load_params, backend) == 8);
    assert!(offset_of!(transcribe_model_load_params, device) == 16);
    assert!(offset_of!(transcribe_model_load_params, no_mmap) == 24);
    assert!(size_of::<transcribe_device_info>() == 72);
    assert!(offset_of!(transcribe_device_info, kind) == 24);
    assert!(offset_of!(transcribe_device_info, memory_total) == 40);
    assert!(offset_of!(transcribe_device_info, device_type) == 56);
    assert!(offset_of!(transcribe_device_info, device_uuid) == 64);
    assert!(size_of::<transcribe_session_params>() == 24);
    assert!(offset_of!(transcribe_session_params, n_threads) == 8);
    assert!(offset_of!(transcribe_session_params, n_ctx) == 16);
    assert!(size_of::<transcribe_run_params>() == 104);
    assert!(offset_of!(transcribe_run_params, timestamps) == 12);
    assert!(offset_of!(transcribe_run_params, language) == 32);
    assert!(offset_of!(transcribe_run_params, keep_special_tags) == 48);
    assert!(offset_of!(transcribe_run_params, family) == 56);
    assert!(offset_of!(transcribe_run_params, spec_k_drafts) == 64);
    assert!(offset_of!(transcribe_run_params, vocabulary) == 72);
    assert!(offset_of!(transcribe_run_params, n_vocabulary) == 80);
    assert!(offset_of!(transcribe_run_params, prefix) == 96);
    assert!(size_of::<transcribe_capabilities>() == 56);
    assert!(offset_of!(transcribe_capabilities, n_languages) == 12);
    assert!(offset_of!(transcribe_capabilities, languages) == 16);
    assert!(offset_of!(transcribe_capabilities, supports_language_detect) == 28);
    assert!(offset_of!(transcribe_capabilities, max_audio_ms) == 32);
    assert!(offset_of!(transcribe_capabilities, translate_target_languages) == 48);
    assert!(size_of::<transcribe_stream_params>() == 24);
    assert!(offset_of!(transcribe_stream_params, family) == 8);
    assert!(offset_of!(transcribe_stream_params, commit_policy) == 16);
    assert!(offset_of!(transcribe_stream_params, stable_prefix_agreement_n) == 20);
    assert!(size_of::<transcribe_stream_update>() == 48);
    assert!(offset_of!(transcribe_stream_update, revision) == 12);
    assert!(offset_of!(transcribe_stream_update, committed_changed) == 40);
    assert!(size_of::<transcribe_stream_text>() == 64);
    assert!(offset_of!(transcribe_stream_text, committed_text) == 24);
    assert!(offset_of!(transcribe_stream_text, tentative_text) == 40);
    assert!(offset_of!(transcribe_stream_text, raw_tentative_start_bytes) == 56);
    assert!(size_of::<transcribe_parakeet_stream_ext>() == 24);
    assert!(offset_of!(transcribe_parakeet_stream_ext, att_context_right) == 16);
};

/// The sizes `transcribe_abi_struct_size` must report for the structs this side builds.
pub const ABI_SIZES: [(c_int, usize, &str); 10] = [
    (
        ABI_MODEL_LOAD_PARAMS,
        size_of::<transcribe_model_load_params>(),
        "model_load_params",
    ),
    (
        ABI_SESSION_PARAMS,
        size_of::<transcribe_session_params>(),
        "session_params",
    ),
    (
        ABI_RUN_PARAMS,
        size_of::<transcribe_run_params>(),
        "run_params",
    ),
    (
        ABI_STREAM_PARAMS,
        size_of::<transcribe_stream_params>(),
        "stream_params",
    ),
    (
        ABI_CAPABILITIES,
        size_of::<transcribe_capabilities>(),
        "capabilities",
    ),
    (
        ABI_STREAM_UPDATE,
        size_of::<transcribe_stream_update>(),
        "stream_update",
    ),
    (
        ABI_STREAM_TEXT,
        size_of::<transcribe_stream_text>(),
        "stream_text",
    ),
    (ABI_EXT, size_of::<transcribe_ext>(), "ext"),
    (
        ABI_DEVICE_INFO,
        size_of::<transcribe_device_info>(),
        "device_info",
    ),
    (
        ABI_BACKEND_INIT_PARAMS,
        size_of::<transcribe_backend_init_params>(),
        "backend_init_params",
    ),
];

pub type transcribe_log_callback =
    unsafe extern "C" fn(level: c_int, msg: *const c_char, userdata: *mut c_void);

/// Declares the functions: a struct of pointers, each looked up by its own C name.
macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Api {
            _lib: Library,
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Api {
            /// Looks every function up in `lib`, which the result then keeps loaded.
            ///
            /// # Safety
            /// `lib` must be transcribe.cpp 0.5.2, whose functions have these signatures.
            unsafe fn bind(lib: Library) -> Result<Self, String> {
                $(
                    let $name = lib.symbol(concat!(stringify!($name), "\0"));
                    if $name.is_null() {
                        return Err(format!("{} is not in the library", stringify!($name)));
                    }
                    let $name: unsafe extern "C" fn($($arg),*) $(-> $ret)? = std::mem::transmute($name);
                )*
                Ok(Self { _lib: lib, $($name,)* })
            }
        }
    };
}

api! {
    transcribe_version: fn() -> *const c_char;
    transcribe_status_string: fn(transcribe_status) -> *const c_char;
    transcribe_abi_struct_size: fn(c_int) -> usize;
    transcribe_log_set: fn(Option<transcribe_log_callback>, *mut c_void);
    transcribe_backend_init_params_init: fn(*mut transcribe_backend_init_params);
    transcribe_init_backends_ex: fn(*const transcribe_backend_init_params) -> transcribe_status;
    transcribe_device_count: fn() -> c_int;
    transcribe_device_get: fn(c_int) -> Handle;
    transcribe_device_info_init: fn(*mut transcribe_device_info);
    transcribe_device_get_info: fn(Handle, *mut transcribe_device_info) -> transcribe_status;
    transcribe_model_load_params_init: fn(*mut transcribe_model_load_params);
    transcribe_model_load_file:
        fn(*const c_char, *const transcribe_model_load_params, *mut Handle) -> transcribe_status;
    transcribe_model_free: fn(Handle);
    transcribe_capabilities_init: fn(*mut transcribe_capabilities);
    transcribe_model_get_capabilities: fn(Handle, *mut transcribe_capabilities) -> transcribe_status;
    transcribe_model_accepts_ext_kind: fn(Handle, c_int, u32) -> bool;
    transcribe_session_params_init: fn(*mut transcribe_session_params);
    transcribe_session_init:
        fn(Handle, *const transcribe_session_params, *mut Handle) -> transcribe_status;
    transcribe_session_free: fn(Handle);
    transcribe_run_params_init: fn(*mut transcribe_run_params);
    transcribe_run: fn(Handle, *const f32, c_int, *const transcribe_run_params) -> transcribe_status;
    transcribe_full_text: fn(Handle) -> *const c_char;
    transcribe_raw_text: fn(Handle) -> *const c_char;
    transcribe_detected_language: fn(Handle) -> *const c_char;
    transcribe_stream_params_init: fn(*mut transcribe_stream_params);
    transcribe_parakeet_stream_ext_init: fn(*mut transcribe_parakeet_stream_ext);
    transcribe_stream_begin:
        fn(Handle, *const transcribe_run_params, *const transcribe_stream_params) -> transcribe_status;
    transcribe_stream_update_init: fn(*mut transcribe_stream_update);
    transcribe_stream_feed:
        fn(Handle, *const f32, c_int, *mut transcribe_stream_update) -> transcribe_status;
    transcribe_stream_finalize: fn(Handle, *mut transcribe_stream_update) -> transcribe_status;
    transcribe_stream_reset: fn(Handle);
    transcribe_stream_text_init: fn(*mut transcribe_stream_text);
    transcribe_stream_get_text: fn(Handle, *mut transcribe_stream_text) -> transcribe_status;
}

impl Api {
    /// Loads `dll` by its full path. Its ggml libraries, beside it, are found through the
    /// directory of the library being loaded, never through the working directory or `PATH`.
    pub fn load(dll: &Path) -> Result<Self, String> {
        let lib = Library::open(dll).ok_or_else(|| format!("{}: {}", dll.display(), std::io::Error::last_os_error()))?;
        // SAFETY: the library is transcribe.cpp; its version is checked right after.
        unsafe { Self::bind(lib) }
    }
}

/// A library the system loaded, unloaded when dropped.
struct Library(*mut c_void);

// SAFETY: the handle of a loaded library is good on any thread.
unsafe impl Send for Library {}
unsafe impl Sync for Library {}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(library: *mut c_void) -> c_int;
}

#[cfg(not(windows))]
extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(library: *mut c_void) -> c_int;
}

impl Library {
    /// Loads the library at `path`, which runs its initialisers: transcribe.cpp and ggml
    /// have none with requirements on the caller. Its own libraries, beside it, are found
    /// through its directory, never through the working directory or `PATH`.
    #[cfg(windows)]
    fn open(path: &Path) -> Option<Self> {
        use std::os::windows::ffi::OsStrExt;
        const SEARCH_DLL_LOAD_DIR: u32 = 0x100;
        const SEARCH_DEFAULT_DIRS: u32 = 0x1000;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a NUL-terminated path that outlives the call.
        let lib = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), SEARCH_DLL_LOAD_DIR | SEARCH_DEFAULT_DIRS) };
        (!lib.is_null()).then_some(Self(lib))
    }

    #[cfg(not(windows))]
    fn open(path: &Path) -> Option<Self> {
        use std::os::unix::ffi::OsStrExt;
        /// `RTLD_NOW`.
        const NOW: c_int = 2;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: a NUL-terminated path that outlives the call.
        let lib = unsafe { dlopen(path.as_ptr(), NOW) };
        (!lib.is_null()).then_some(Self(lib))
    }

    /// The address of `name`, which ends in a NUL, in the library; null when it has none.
    fn symbol(&self, name: &str) -> *mut c_void {
        // SAFETY: a loaded library and a NUL-terminated name.
        unsafe {
            #[cfg(windows)]
            return GetProcAddress(self.0, name.as_ptr().cast());
            #[cfg(not(windows))]
            return dlsym(self.0, name.as_ptr().cast());
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: a library this loaded, unloaded once; nothing of it is used after.
        unsafe {
            #[cfg(windows)]
            FreeLibrary(self.0);
            #[cfg(not(windows))]
            dlclose(self.0);
        }
    }
}
