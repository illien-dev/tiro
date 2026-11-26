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

/// The engine's executable, beside Tiro's own.
pub fn engine_exe() -> PathBuf {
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
