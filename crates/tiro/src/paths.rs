//! Where Tiro keeps its files and finds the engine.

use std::path::{Path, PathBuf};

/// `%LOCALAPPDATA%\Tiro` on Windows, `~/Library/Application Support/Tiro` on macOS:
/// the models, the history and the settings. `TIRO_HOME` overrides it (tests).
pub fn home() -> PathBuf {
    if let Some(dir) = std::env::var_os("TIRO_HOME") {
        return dir.into();
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"));
    base.unwrap_or_else(std::env::temp_dir).join("Tiro")
}

/// Where the engine keeps a dictation's audio while its text is made (`pending.wav`): it is
/// still there when that failed.
pub fn pending_audio() -> PathBuf {
    home().join("pending.wav")
}

/// The audio kept of the dictation `id` whose text could not be made.
pub fn audio(id: u64) -> PathBuf {
    home().join("audio").join(format!("{id}.wav"))
}

/// The engine's executable, beside Tiro's own. `TIRO_ENGINE` overrides it (tests).
pub fn engine_exe() -> PathBuf {
    if let Some(exe) = std::env::var_os("TIRO_ENGINE") {
        return exe.into();
    }
    let name = if cfg!(windows) {
        "tiro-engine.exe"
    } else {
        "tiro-engine"
    };
    exe_dir().join(name)
}

/// The runtimes (`transcribe/`, `llama/`): `runtime/` beside the executable, or the first
/// `runtime/` above it (a development build in `target/`). `TIRO_RUNTIME` overrides it.
pub fn runtime() -> PathBuf {
    if let Some(dir) = std::env::var_os("TIRO_RUNTIME") {
        return dir.into();
    }
    let exe = exe_dir();
    exe.ancestors()
        .map(|d| d.join("runtime"))
        .find(|d| d.join("transcribe").is_dir())
        .unwrap_or_else(|| exe.join("runtime"))
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// The bytes free for the owner on the disk that holds `dir`, or would hold it: the nearest
/// folder above it that exists is asked. `None` where the system is not asked (macOS).
pub fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        unsafe extern "system" {
            fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, total: *mut u64, all_free: *mut u64) -> i32;
        }
        let dir = dir.ancestors().find(|d| d.is_dir())?;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: a NUL-terminated path and one out-pointer to a local; the others are optional.
        let known = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (known != 0).then_some(free)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        None
    }
}
