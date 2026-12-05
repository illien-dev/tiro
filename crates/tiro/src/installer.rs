//! Tiro's own installer and uninstaller on Windows, drawn by Tiro itself (`ui::installer`)
//! in place of the system's dialogs. The installer is `Tiro.exe` built with the Inno Setup
//! installer inside it (`tools/package.ps1`): its windows ask, and Inno Setup does the work,
//! out of sight, with what was chosen. The installed `Tiro.exe --uninstall` asks before it
//! removes Tiro, from a copy of itself in the temporary folder.

use crate::lang::Lang;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

/// The Inno Setup installer this build carries; empty in every build but the installer.
pub const PAYLOAD: &[u8] = include_bytes!(env!("TIRO_SETUP_PAYLOAD_FILE"));

/// What the installed files take on disk, as `tools/package.ps1` measured them.
pub fn needed_bytes() -> Option<u64> {
    option_env!("TIRO_SETUP_BYTES").and_then(|b| b.parse().ok())
}

/// The key Inno Setup keeps Tiro's entry of the installed apps under (`AppId` + `_is1`).
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.tiro.app_is1";

/// What this start of the executable is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The installer's windows.
    Install,
    /// The installer run by a script (`/SILENT`, `/VERYSILENT`): no window, Inno Setup takes
    /// the same arguments.
    Silent(Vec<String>),
    /// The installer run by Tiro's own update (`/UPDATE` too): a small window says how it
    /// goes, and Inno Setup takes the same arguments.
    Update(Vec<String>),
    /// `--uninstall`: the installed Tiro starts a copy of itself that can remove it.
    Relaunch,
    /// That copy's windows, removing the Tiro of this folder.
    Uninstall(PathBuf),
}

/// The mode `args` (without the program's name) ask for, if not Tiro itself.
pub fn mode(args: &[String], payload: bool) -> Option<Mode> {
    if let Some(at) = args.iter().position(|a| a == "--uninstall-from") {
        return args.get(at + 1).map(|dir| Mode::Uninstall(PathBuf::from(dir)));
    }
    if args.iter().any(|a| a == "--uninstall") {
        return Some(Mode::Relaunch);
    }
    if !payload {
        return None;
    }
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    Some(if has("/UPDATE") {
        Mode::Update(args.to_vec())
    } else if has("/SILENT") || has("/VERYSILENT") {
        Mode::Silent(args.to_vec())
    } else {
        Mode::Install
    })
}

/// What the update's window needs of NSH: a window of its own, an overlay (`ui::installer`'s
/// `Updater`). Without it NSH refuses the window and the update runs with nothing on screen.
pub const UPDATER_CAPABILITIES: &str = r#"{"windows":{"overlay":true}}"#;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static UPDATE_ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// The arguments the update's installer was started with.
pub fn update_args() -> Vec<String> {
    UPDATE_ARGS.get().cloned().unwrap_or_default()
}

/// The folder the uninstaller removes Tiro from.
pub fn uninstall_folder() -> PathBuf {
    FOLDER.get().cloned().unwrap_or_default()
}

/// What the owner chose in the installer's windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    pub lang: Lang,
    pub dir: PathBuf,
    pub startup: bool,
    pub desktop: bool,
}

/// Inno Setup's arguments for `choices`, its log written to `log`. Out of sight and without
/// its questions: the tasks it does not get are turned off, not left to its defaults.
pub fn inno_args(choices: &Choices, log: &Path) -> Vec<String> {
    let tasks: Vec<&str> = [(choices.startup, "startup"), (choices.desktop, "desktopicon")]
        .into_iter()
        .filter_map(|(on, task)| on.then_some(task))
        .collect();
    vec![
        "/VERYSILENT".into(),
        "/SUPPRESSMSGBOXES".into(),
        "/NORESTART".into(),
        format!("/DIR={}", choices.dir.display()),
        format!("/LANG={}", if choices.lang == Lang::En { "en" } else { "es" }),
        if tasks.is_empty() { "/MERGETASKS=!startup,!desktopicon".into() } else { format!("/TASKS={}", tasks.join(",")) },
        format!("/LOG={}", log.display()),
    ]
}

/// The folder `text` names, when it is a whole path Windows can make: a drive and a folder.
pub fn valid_dir(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_end_matches(['\\', '/']);
    let bytes = text.as_bytes();
    let drive = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    let bad = || text[2..].chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control());
    (drive && !bad()).then(|| PathBuf::from(text))
}

/// Where the installer is, of its steps; an installer and an uninstaller each go one way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Language,
    Welcome,
    License,
    Folder,
    Options,
    /// Tiro is open: it is closed before the files are replaced.
    Running,
    Installing,
    Done,
    Failed,
    Confirm,
    Removing,
    Removed,
    NotRemoved,
}

impl Step {
    /// The step after this one; `open`: Tiro runs now.
    pub fn next(self, open: bool) -> Step {
        match self {
            Step::Language => Step::Welcome,
            Step::Welcome => Step::License,
            Step::License => Step::Folder,
            Step::Folder => Step::Options,
            Step::Options if open => Step::Running,
            Step::Options | Step::Running | Step::Failed => Step::Installing,
            Step::Confirm | Step::NotRemoved => Step::Removing,
            s => s,
        }
    }

    pub fn back(self) -> Step {
        match self {
            Step::Welcome => Step::Language,
            Step::License => Step::Welcome,
            Step::Folder => Step::License,
            Step::Options => Step::Folder,
            Step::Running => Step::Options,
            s => s,
        }
    }

    /// Its place in the list at the left: the installer's six, the uninstaller's two.
    pub fn place(self) -> usize {
        match self {
            Step::Language | Step::Confirm => 0,
            Step::Welcome | Step::Removing | Step::NotRemoved => 1,
            Step::License | Step::Removed => 2,
            Step::Folder => 3,
            Step::Options => 4,
            Step::Running | Step::Installing | Step::Failed => 5,
            Step::Done => 6,
        }
    }

    pub fn removing(self) -> bool {
        matches!(self, Step::Confirm | Step::Removing | Step::Removed | Step::NotRemoved)
    }
}

/// How work out of sight goes: the files written so far, and whether it ended well.
#[derive(Debug, Default)]
pub struct Progress {
    pub files: AtomicU32,
    /// 0 going on, 1 done, 2 failed.
    pub end: AtomicU8,
}

impl Progress {
    pub const GOING: u8 = 0;
    pub const DONE: u8 = 1;
    pub const FAILED: u8 = 2;

    fn finish(&self, ok: bool) {
        self.end.store(if ok { Self::DONE } else { Self::FAILED }, Ordering::Relaxed);
    }
}

/// How many files the log of Inno Setup says it has written.
pub fn files_written(log: &[u8]) -> u32 {
    const MARK: &[u8] = b"Dest filename:";
    log.windows(MARK.len()).filter(|w| *w == MARK).count() as u32
}

/// Runs what `mode` asks that needs no window, ending the process; the window's modes come
/// back.
#[cfg(windows)]
pub fn start(args: Vec<String>) -> Option<Mode> {
    let mode = mode(&args, !PAYLOAD.is_empty())?;
    match mode {
        Mode::Silent(args) => std::process::exit(silent(&args)),
        Mode::Relaunch => std::process::exit(relaunch()),
        Mode::Uninstall(ref dir) => {
            let _ = FOLDER.set(dir.clone());
            Some(mode)
        }
        Mode::Update(ref args) => {
            let _ = UPDATE_ARGS.set(args.clone());
            Some(mode)
        }
        Mode::Install => Some(mode),
    }
}

#[cfg(windows)]
pub use windows::*;

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const NO_WINDOW: u32 = 0x0800_0000;

    fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.creation_flags(NO_WINDOW);
        cmd
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// The folder Tiro was installed in before, from its entry of the installed apps.
    pub fn previous_dir() -> Option<PathBuf> {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
        let (key, name) = (wide(UNINSTALL_KEY), wide("InstallLocation"));
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
        };
        if status != 0 {
            return None;
        }
        let text = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
        valid_dir(&text)
    }

    /// Where Tiro goes unless the owner says otherwise: where it was, else
    /// `%LOCALAPPDATA%\Programs\Tiro`, Inno Setup's own default for one user.
    pub fn default_dir() -> PathBuf {
        previous_dir().unwrap_or_else(|| {
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
            local.join("Programs").join("Tiro")
        })
    }

    /// The bytes free on the drive of `dir`, which may not exist yet.
    pub fn free_bytes(dir: &Path) -> Option<u64> {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let there = dir.ancestors().find(|d| d.is_dir())?;
        let path = wide(&there.to_string_lossy());
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }

    /// The processes that run an executable of `dir` or of a folder in it: the Tiro installed
    /// there, its engine and the runtimes the engine starts. A Tiro elsewhere is not one.
    fn processes_in(dir: &Path) -> Vec<u32> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        };
        let prefix = format!("{}\\", dir.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase());
        let mut found = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return found;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut entry) != 0;
            while more {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !process.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0
                        && String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().starts_with(&prefix)
                    {
                        found.push(entry.th32ProcessID);
                    }
                    CloseHandle(process);
                }
                more = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
        }
        found
    }

    /// Whether the Tiro installed in `dir` runs now.
    pub fn tiro_open(dir: &Path) -> bool {
        !processes_in(dir).is_empty()
    }

    /// Closes the Tiro installed in `dir` and the processes it started.
    fn close_tiro(dir: &Path) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        for pid in processes_in(dir) {
            unsafe {
                let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !process.is_null() {
                    TerminateProcess(process, 1);
                    CloseHandle(process);
                }
            }
        }
    }

    /// The installed apps' entry of Tiro removes it with `Tiro.exe --uninstall`: its own
    /// windows in place of Inno Setup's dialogs.
    fn own_the_uninstall(dir: &Path) {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
        let command = format!("\"{}\" --uninstall", dir.join("Tiro.exe").display());
        let (key, name, value) = (wide(UNINSTALL_KEY), wide("UninstallString"), wide(&command));
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
        }
    }

    /// A folder of its own in the temporary one, for this process.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// Runs the Inno Setup installer with `args`, its log in `log`; counts the files it writes
    /// into `progress` while it goes.
    fn run_inno(args: &[String], progress: Option<&Progress>) -> bool {
        let dir = scratch("tiro-setup");
        let exe = dir.join("Tiro-inno.exe");
        if std::fs::write(&exe, PAYLOAD).is_err() {
            return false;
        }
        let ok = quiet(&exe).args(args).spawn().is_ok_and(|mut child| loop {
            if let Ok(Some(status)) = child.try_wait() {
                break status.success();
            }
            if let (Some(p), Some(log)) = (progress, args.iter().find_map(|a| a.strip_prefix("/LOG="))) {
                if let Ok(text) = std::fs::read(log) {
                    p.files.store(files_written(&text), Ordering::Relaxed);
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        });
        let _ = std::fs::remove_dir_all(&dir);
        ok
    }

    /// Installs with `choices` on a thread of its own; `progress` tells how it goes.
    pub fn install(choices: Choices, progress: Arc<Progress>) {
        std::thread::spawn(move || {
            close_tiro(&choices.dir);
            let log = scratch("tiro-setup-log").join("setup.log");
            let ok = run_inno(&inno_args(&choices, &log), Some(&progress));
            if ok {
                own_the_uninstall(&choices.dir);
            }
            let _ = std::fs::remove_dir_all(log.parent().unwrap_or(&log));
            progress.finish(ok);
        });
    }

    /// The update of Tiro on a thread of its own: once the Tiro that asked for it has closed,
    /// Inno Setup with `args` and a log to follow it by; `progress` tells how it goes. Inno
    /// Setup opens the new Tiro at the end (`tools/tiro.iss`).
    pub fn update(args: Vec<String>, progress: Arc<Progress>) {
        std::thread::spawn(move || {
            if let Some(dir) = previous_dir() {
                let since = Instant::now();
                while tiro_open(&dir) && since.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                close_tiro(&dir);
            }
            let log = scratch("tiro-update-log").join("setup.log");
            let mut args = args;
            args.push(format!("/LOG={}", log.display()));
            let ok = run_inno(&args, Some(&progress));
            if ok && let Some(dir) = previous_dir() {
                own_the_uninstall(&dir);
            }
            let _ = std::fs::remove_dir_all(log.parent().unwrap_or(&log));
            progress.finish(ok);
        });
    }

    /// The installer run by a script: Inno Setup with the same arguments.
    pub(super) fn silent(args: &[String]) -> i32 {
        if !run_inno(args, None) {
            return 1;
        }
        if let Some(dir) = previous_dir() {
            own_the_uninstall(&dir);
        }
        0
    }

    /// Opens the Tiro installed in `dir`.
    pub fn open_tiro(dir: &Path) {
        let _ = Command::new(dir.join("Tiro.exe")).current_dir(dir).spawn();
    }

    /// `Tiro.exe --uninstall`: a copy of this executable in the temporary folder removes the
    /// folder this one is in, which nothing running from it could.
    pub(super) fn relaunch() -> i32 {
        let Ok(exe) = std::env::current_exe() else { return 1 };
        let Some(dir) = exe.parent() else { return 1 };
        let copy = scratch("tiro-uninstall").join("Tiro-uninstall.exe");
        if std::fs::copy(&exe, &copy).is_err() {
            return 1;
        }
        let started = Command::new(&copy).arg("--uninstall-from").arg(dir).current_dir(std::env::temp_dir()).spawn();
        if started.is_ok() { 0 } else { 1 }
    }

    /// Removes the Tiro of `dir` on a thread of its own: Tiro is closed, then Inno Setup's
    /// uninstaller runs out of sight. It hands over to a copy of itself and ends at once, so
    /// the end is when its own file is gone.
    pub fn uninstall(dir: PathBuf, progress: Arc<Progress>) {
        std::thread::spawn(move || {
            close_tiro(&dir);
            let unins = dir.join("unins000.exe");
            let started = quiet(&unins).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn().is_ok();
            let since = Instant::now();
            while started && unins.exists() && since.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_millis(250));
            }
            progress.finish(started && !unins.exists());
        });
    }

    /// The uninstaller's copy of Tiro is removed once it has ended.
    pub fn remove_this_copy() {
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            let line = format!("ping -n 3 127.0.0.1 >nul & rmdir /S /Q \"{}\"", dir.display());
            let _ = quiet("cmd").arg("/C").raw_arg(line).spawn();
        }
    }
}
