//! Starting as administrator (Windows), for the owner who dictates into windows opened as
//! administrator: Windows gives those none of the keys of a program that is not one. Nothing
//! here is needed otherwise, and it is off until the owner turns it on.
//!
//! Turning it on registers a task of the Task Scheduler that runs Tiro with the highest
//! privileges, which Windows confirms once. From then on a start that is not elevated hands
//! its arguments over in `<home>/launch` and runs the task ([`at_start`]), so the shortcut,
//! the start at login and `tiro --toggle` all end in the elevated app.

use std::path::Path;

/// The file a start that is not elevated leaves its arguments in, one per line.
const HANDED: &str = "launch";
/// How old the handed arguments may be: older ones are of a start that never got through.
const HANDED_FOR: std::time::Duration = std::time::Duration::from_secs(30);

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
    </Exec>
  </Actions>
</Task>
"#,
        user = esc(user),
        exe = esc(exe),
    )
}

/// Leaves `args` in `home` for the elevated start to take.
pub fn hand_over(home: &Path, args: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(home)?;
    std::fs::write(home.join(HANDED), args.join("\n"))
}

/// The arguments handed over in `home`, taken once; `None` when there are none, or they are
/// those of a start too old to be this one.
pub fn take_over(home: &Path) -> Option<Vec<String>> {
    let path = home.join(HANDED);
    let fresh = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().is_ok_and(|age| age < HANDED_FOR);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    fresh.then(|| text.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

#[cfg(not(windows))]
mod sys {
    pub fn elevated(_pid: Option<u32>) -> bool {
        false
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
    use super::{hand_over, take_over, task_name, task_xml};
    use std::os::windows::process::CommandExt;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TokenElevationType, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SYNCHRONIZE: u32 = 0x0010_0000;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            window: *mut core::ffi::c_void,
            verb: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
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

    pub fn elevated(pid: Option<u32>) -> bool {
        token_fact(pid, TokenElevation).is_some_and(|on| on != 0)
    }

    /// `TokenElevationTypeLimited`: an administrator's account running, as it does by
    /// default, without its privileges.
    pub fn can_elevate() -> bool {
        token_fact(None, TokenElevationType) == Some(3)
    }

    /// Runs `schtasks` with `args`, out of sight; whether it ended well.
    fn schtasks(args: &[&str]) -> bool {
        std::process::Command::new("schtasks.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn task_exists() -> bool {
        schtasks(&["/query", "/tn", &task_name()])
    }

    /// Runs `schtasks` with `parameters` as administrator: at once when Tiro is one, after
    /// Windows asks the owner otherwise. `false` when the owner said no.
    fn schtasks_elevated(parameters: &str) -> bool {
        if elevated(None) {
            return std::process::Command::new("schtasks.exe")
                .raw_arg(parameters)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .is_ok_and(|s| s.success());
        }
        let wide = |t: &str| t.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, file, parameters) = (wide("runas"), wide("schtasks.exe"), wide(parameters));
        // SAFETY: NUL-terminated strings that outlive the call; no window, hidden (0).
        let launched = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), parameters.as_ptr(), std::ptr::null(), 0) };
        launched > 32
    }

    /// Waits until the task is there (or gone): `schtasks` was started, not waited for.
    fn settled(there: bool) -> bool {
        for _ in 0..40 {
            if task_exists() == there {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        false
    }

    pub fn enable() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let user = format!(
            "{}\\{}",
            std::env::var("USERDOMAIN").unwrap_or_default(),
            std::env::var("USERNAME").unwrap_or_default()
        );
        let file = crate::paths::home().join("task.xml");
        let xml: Vec<u8> = std::iter::once(0xFEFF)
            .chain(task_xml(&exe.to_string_lossy(), &user).encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        if std::fs::create_dir_all(crate::paths::home()).is_err() || std::fs::write(&file, xml).is_err() {
            return false;
        }
        let done = schtasks_elevated(&format!(r#"/create /tn "{}" /xml "{}" /f"#, task_name(), file.display()))
            && settled(true);
        let _ = std::fs::remove_file(&file);
        done
    }

    pub fn disable() -> bool {
        !task_exists() || (schtasks_elevated(&format!(r#"/delete /tn "{}" /f"#, task_name())) && settled(false))
    }

    fn run_task() -> bool {
        schtasks(&["/run", "/tn", &task_name()])
    }

    pub fn restart() -> bool {
        let home = crate::paths::home();
        let handed = hand_over(&home, &["--after".into(), std::process::id().to_string()]).is_ok() && run_task();
        if !handed {
            let _ = take_over(&home);
        }
        handed
    }

    pub fn at_start() {
        let home = crate::paths::home();
        if elevated(None) {
            let handed = take_over(&home).unwrap_or_default();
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
                }
                // A launch with arguments (`--toggle`): start again with them, as the task
                // itself carries none.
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
        if !crate::settings::Settings::load(&home.join("settings.json")).elevated {
            return;
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        if hand_over(&home, &args).is_ok() && run_task() {
            std::process::exit(0);
        }
        // No task (removed by hand, or Tiro moved): start as any program does.
        let _ = take_over(&home);
    }
}

/// Whether the process `pid` (this one for `None`) runs as administrator; `false` where it
/// cannot be asked.
pub fn elevated(pid: Option<u32>) -> bool {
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

/// Called before anything else: with the setting on, a start that is not elevated hands its
/// arguments over, runs the task and ends here; the elevated start takes them.
pub fn at_start() {
    sys::at_start()
}
