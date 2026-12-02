//! Starting as administrator (Windows), for the owner who dictates into windows opened as
//! administrator: Windows gives those none of the keys of a program that is not one. Nothing
//! here is needed otherwise, and it is off until the owner turns it on.
//!
//! Turning it on registers a task of the Task Scheduler that runs Tiro with the highest
//! privileges, which Windows confirms once. From then on a start that is not elevated hands
//! its arguments over in `<home>/launch-<pid>` and runs the task ([`at_start`]), so the
//! shortcut, the start at login and `tiro --toggle` all end in the elevated app.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the files a start that is not elevated leaves its arguments in are called, before
/// its process number: one argument per line.
const HANDED: &str = "launch-";
/// How old the handed arguments may be: older ones are of a start that never got through.
const HANDED_FOR: std::time::Duration = std::time::Duration::from_secs(30);
/// The argument the task gives Tiro: only a start that carries it takes what was handed
/// over, and one that carries it is never sent to the task again.
pub const BY_TASK: &str = "--elevated";
/// The file that names the program the task runs: a Tiro in another folder (a build of the
/// repository beside the installed one) starts as any program does.
const REGISTERED: &str = "elevated";

/// Set when this start took the place of the one that turned the setting on.
static RESTARTED: AtomicBool = AtomicBool::new(false);

/// The task's name: one per account, since each has its own Tiro.
pub fn task_name() -> String {
    format!("Tiro elevated ({})", std::env::var("USERNAME").unwrap_or_default())
}

/// The task, as the Task Scheduler reads it: `exe` run on demand as `user` (`MACHINE\name`)
/// with the highest privileges, for as long as it runs, on battery too, at normal priority
/// (a task's own is below normal), and again while a first one runs (a second launch hands
/// its arguments to the first and ends).
pub fn task_xml(exe: &str, user: &str) -> String {
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Tiro as administrator, so it can write into windows opened as administrator.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{exe}"</Command>
      <Arguments>{BY_TASK}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        user = esc(user),
        exe = esc(exe),
    )
}

/// Leaves `args` in `home` for an elevated start to take: a file of this process's own, so
/// two launches one after the other lose neither's.
pub fn hand_over(home: &Path, args: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(home)?;
    std::fs::write(home.join(format!("{HANDED}{}", std::process::id())), args.join("\n"))
}

/// The oldest arguments handed over in `home`, taken once: `None` when there are none.
/// Those of a start too old to be waiting are removed.
pub fn take_over(home: &Path) -> Option<Vec<String>> {
    let mut handed: Vec<_> = std::fs::read_dir(home)
        .ok()?
        .flatten()
        .filter(|f| f.file_name().to_str().is_some_and(|n| n.starts_with(HANDED) && !n.contains('.')))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    handed.sort();
    for (written, path) in handed {
        if written.elapsed().is_ok_and(|age| age >= HANDED_FOR) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        // Renamed first: of two starts that find the same file, one takes it.
        let mine = path.with_extension(std::process::id().to_string());
        if std::fs::rename(&path, &mine).is_ok() {
            let text = std::fs::read_to_string(&mine).unwrap_or_default();
            let _ = std::fs::remove_file(&mine);
            return Some(text.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect());
        }
    }
    None
}

#[cfg(not(windows))]
mod sys {
    pub fn elevated(_pid: Option<u32>) -> Option<bool> {
        Some(false)
    }
    pub fn can_elevate() -> bool {
        false
    }
    pub fn enable() -> bool {
        false
    }
    pub fn disable() -> bool {
        false
    }
    pub fn restart() -> bool {
        false
    }
    pub fn at_start() {}
}

#[cfg(windows)]
mod sys {
    use super::{hand_over, take_over, task_name, task_xml, BY_TASK, REGISTERED, RESTARTED};
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TokenElevationType, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    /// Keep the process's handle (0x40), start it before returning (0x100) and show no
    /// message of the shell's own when it cannot (0x400): a failure is this function's to tell.
    const KEEP_PROCESS: u32 = 0x40 | 0x100 | 0x400;

    /// `SHELLEXECUTEINFOW`, as 64-bit Windows lays it out.
    #[repr(C)]
    struct Launch {
        size: u32,
        mask: u32,
        window: *mut c_void,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
        instance: *mut c_void,
        id_list: *mut c_void,
        class: *const u16,
        key: *mut c_void,
        hot_key: u32,
        monitor: *mut c_void,
        process: HANDLE,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(launch: *mut Launch) -> i32;
    }

    /// Runs `file` with `parameters` out of sight through the shell's `verb` (`runas` asks
    /// Windows for administrator rights, and Windows asks the owner), waits a minute at most
    /// and gives its exit code; `None` when it did not start (the owner said no) or did not
    /// end.
    pub(super) fn run(verb: &str, file: &str, parameters: &str) -> Option<u32> {
        let wide = |t: &str| t.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, file, parameters) = (wide(verb), wide(file), wide(parameters));
        let mut launch = Launch {
            size: size_of::<Launch>() as u32,
            mask: KEEP_PROCESS,
            window: null_mut(),
            verb: verb.as_ptr(),
            file: file.as_ptr(),
            parameters: parameters.as_ptr(),
            directory: null(),
            show: 0,
            instance: null_mut(),
            id_list: null_mut(),
            class: null(),
            key: null_mut(),
            hot_key: 0,
            monitor: null_mut(),
            process: null_mut(),
        };
        // SAFETY: a structure of the size it says, whose strings end in a NUL and outlive
        // the call; the handle it gives back is waited for, asked and closed here.
        unsafe {
            if ShellExecuteExW(&mut launch) == 0 || launch.process.is_null() {
                return None;
            }
            let mut code = 0;
            let ended = WaitForSingleObject(launch.process, 60_000) == 0
                && GetExitCodeProcess(launch.process, &mut code) != 0;
            CloseHandle(launch.process);
            ended.then_some(code)
        }
    }

    /// A four-byte fact about the token of the process `pid` (this one for `None`); `None`
    /// when Windows does not say.
    fn token_fact(pid: Option<u32>, class: TOKEN_INFORMATION_CLASS) -> Option<u32> {
        // SAFETY: the process and its token are opened to be asked only and closed here (the
        // handle of this process is a constant that needs no closing); the out-pointers are
        // locals of the sizes given.
        unsafe {
            let process = match pid {
                Some(pid) => OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid),
                None => GetCurrentProcess(),
            };
            if process.is_null() {
                return None;
            }
            let mut token: HANDLE = null_mut();
            let (mut fact, mut len) = (0u32, 0u32);
            let mut known = OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0;
            if known {
                known = GetTokenInformation(token, class, (&raw mut fact).cast(), 4, &mut len) != 0;
                CloseHandle(token);
            }
            if pid.is_some() {
                CloseHandle(process);
            }
            known.then_some(fact)
        }
    }

    pub fn elevated(pid: Option<u32>) -> Option<bool> {
        token_fact(pid, TokenElevation).map(|on| on != 0)
    }

    /// `TokenElevationTypeLimited`: an administrator's account running, as it does by
    /// default, without its privileges.
    pub fn can_elevate() -> bool {
        token_fact(None, TokenElevationType) == Some(3)
    }

    /// Runs `schtasks` with `parameters` (one string, quoted as a command line), out of
    /// sight; whether it ended well. `as_admin` asks for administrator rights when Tiro has
    /// none: Windows then asks the owner.
    fn schtasks(parameters: &str, as_admin: bool) -> bool {
        if as_admin && elevated(None) != Some(true) {
            return run("runas", "schtasks.exe", parameters) == Some(0);
        }
        std::process::Command::new("schtasks.exe")
            .raw_arg(parameters)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn registered() -> std::path::PathBuf {
        crate::paths::home().join(REGISTERED)
    }

    pub fn enable() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let exe = exe.to_string_lossy().into_owned();
        let user = format!(
            "{}\\{}",
            std::env::var("USERDOMAIN").unwrap_or_default(),
            std::env::var("USERNAME").unwrap_or_default()
        );
        let file = crate::paths::home().join("task.xml");
        let xml: Vec<u8> = std::iter::once(0xFEFF)
            .chain(task_xml(&exe, &user).encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        if std::fs::create_dir_all(crate::paths::home()).is_err() || std::fs::write(&file, xml).is_err() {
            return false;
        }
        let done = schtasks(&format!(r#"/create /tn "{}" /xml "{}" /f"#, task_name(), file.display()), true)
            && std::fs::write(registered(), &exe).is_ok();
        let _ = std::fs::remove_file(&file);
        done
    }

    pub fn disable() -> bool {
        let name = task_name();
        let gone = !schtasks(&format!(r#"/query /tn "{name}""#), false)
            || schtasks(&format!(r#"/delete /tn "{name}" /f"#), true);
        if gone {
            let _ = std::fs::remove_file(registered());
        }
        gone
    }

    /// Whether the task runs this very program: the one it was registered for.
    fn task_is_ours() -> bool {
        let (Ok(named), Ok(exe)) = (std::fs::read_to_string(registered()), std::env::current_exe()) else {
            return false;
        };
        named.trim().eq_ignore_ascii_case(&exe.to_string_lossy())
    }

    fn run_task() -> bool {
        schtasks(&format!(r#"/run /tn "{}""#, task_name()), false)
    }

    /// Hands `args` over and runs the task; whether an elevated start is on its way.
    fn send(args: &[String]) -> bool {
        let home = crate::paths::home();
        if !task_is_ours() || hand_over(&home, args).is_err() {
            return false;
        }
        let sent = run_task();
        if !sent {
            let _ = std::fs::remove_file(home.join(format!("{}{}", super::HANDED, std::process::id())));
        }
        sent
    }

    pub fn restart() -> bool {
        send(&["--after".into(), std::process::id().to_string()])
    }

    pub fn at_start() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let is_elevated = elevated(None) == Some(true);
        if args.first().map(String::as_str) == Some(BY_TASK) {
            // The task did not give the rights (the account is no longer an administrator's):
            // this start goes on as any program, and is not sent to the task again.
            if !is_elevated {
                return;
            }
            let handed = take_over(&crate::paths::home()).unwrap_or_default();
            match handed.first().map(String::as_str) {
                // The Tiro that asked for this one is closing: its place is free once it ends.
                Some("--after") => {
                    if let Some(pid) = handed.get(1).and_then(|p| p.parse().ok()) {
                        // SAFETY: the process is opened to be waited for only, ten seconds at
                        // most, and closed.
                        unsafe {
                            let process = OpenProcess(SYNCHRONIZE, 0, pid);
                            if !process.is_null() {
                                WaitForSingleObject(process, 10_000);
                                CloseHandle(process);
                            }
                        }
                    }
                    RESTARTED.store(true, Ordering::Relaxed);
                }
                // A launch with arguments (`--toggle`): start again with them, as the task
                // itself carries none. That start is elevated and not the task's, so it
                // neither takes another launch's arguments nor comes back here.
                Some(_) => {
                    if let Ok(exe) = std::env::current_exe() {
                        if std::process::Command::new(exe).args(&handed).spawn().is_ok() {
                            std::process::exit(0);
                        }
                    }
                }
                None => {}
            }
            return;
        }
        if is_elevated || !crate::settings::Settings::load(&crate::paths::home().join("settings.json")).elevated {
            return;
        }
        if send(&args) {
            std::process::exit(0);
        }
    }

    #[cfg(test)]
    mod tests {
        /// The structure handed to `ShellExecuteExW` is declared by hand: a program that
        /// ends with a code of its own says it is laid out as Windows reads it.
        #[test]
        fn a_program_run_through_the_shell_is_waited_for() {
            assert_eq!(super::run("open", "cmd.exe", "/c exit 7"), Some(7));
            assert_eq!(super::run("open", "no-such-program-of-tiro.exe", ""), None);
        }
    }
}

/// Whether the process `pid` (this one for `None`) runs as administrator; `None` when
/// Windows does not let Tiro ask, as of a process of another account.
pub fn elevated(pid: Option<u32>) -> Option<bool> {
    sys::elevated(pid)
}

/// Whether the owner's account could run Tiro as administrator and does not now.
pub fn can_elevate() -> bool {
    sys::can_elevate()
}

/// Registers the task; Windows asks the owner once. Blocks until they answer.
pub fn enable() -> bool {
    sys::enable()
}

/// Removes the task: without a question when Tiro runs as administrator.
pub fn disable() -> bool {
    sys::disable()
}

/// Starts the elevated Tiro that takes this one's place once it has quit; `false` when it
/// could not be started, and this one should stay.
pub fn restart() -> bool {
    sys::restart()
}

/// Whether this start took the place of the Tiro that turned the setting on: the owner was
/// looking at the settings, which open again.
pub fn restarted() -> bool {
    RESTARTED.load(Ordering::Relaxed)
}

/// Called before anything else: with the setting on, a start that is not elevated hands its
/// arguments over, runs the task and ends here; the task's start takes them.
pub fn at_start() {
    sys::at_start()
}
