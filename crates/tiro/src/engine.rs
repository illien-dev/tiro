//! The engine process: started on the first dictation, started again after it exits (its
//! keep-warm time ran out, or it crashed). Its events come through one channel.

use std::io::{BufRead, BufReader, Write};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use tiro_engine::wire::{self, Event};

/// What the engine's reader thread passes on.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Event(Event),
    /// The process of this generation ended; a dictation underway is lost.
    Exited(u64),
    /// What the microphone test of that number hears (`tiro-engine --meter`).
    Meter(u64, [f32; wire::BANDS]),
    /// The microphone test of that number ended by itself: the microphone did not open, or
    /// was lost.
    MeterEnded(u64),
    /// Caps Lock went down or up, taken by the hook ([`crate::caps`]); `shift` was held.
    Caps { down: bool, shift: bool },
}

/// How to start the engine.
#[derive(Debug, Clone)]
pub struct Launch {
    pub exe: PathBuf,
    pub home: PathBuf,
    pub runtime: PathBuf,
    pub device: Option<String>,
    pub keep_warm_min: u32,
    /// How long the polish model stays loaded after its last use, in minutes.
    pub polish_keep_warm_min: u32,
    /// The quality level: the engine uses its models when they are installed and there is
    /// a dedicated GPU, and the usual ones otherwise.
    pub best: bool,
    /// Extra environment, for tests (`TIRO_TEST_VOICE_SCRIPT`).
    pub env: Vec<(String, String)>,
}

impl Launch {
    /// The engine's arguments.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec![
            "--home".into(),
            self.home.clone().into(),
            "--runtime".into(),
            self.runtime.clone().into(),
            "--keep-warm".into(),
            self.keep_warm_min.max(1).to_string().into(),
            "--polish-keep-warm".into(),
            self.polish_keep_warm_min.clamp(1, self.keep_warm_min.max(1)).to_string().into(),
        ];
        if let Some(device) = &self.device {
            args.extend(["--device".into(), device.into()]);
        }
        if self.best {
            args.extend(["--quality".into(), "best".into()]);
        }
        args
    }
}

/// The GPU the quality level would run on, as the engine names it: a dedicated card, or
/// the chip of a Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    /// Its memory in MiB, when the engine told it.
    pub mib: Option<u64>,
    /// An Apple chip: its memory is the Mac's own, one for the system, the apps and the models.
    pub shared: bool,
}

impl Gpu {
    /// The least memory that holds the quality level: its files are 8.5 GB and the final
    /// pass of the fast level stays beside them, so a card of 12 GB is the smallest (they
    /// report a little under their name). Taken from the files' sizes, not measured on one.
    const QUALITY_MIB: u64 = 11_000;

    /// Whether the quality level is offered on it. Memory nobody told counts as enough: the
    /// engine falls back to the fast models when the large ones do not load. A Mac needs
    /// more than a card, since its memory is not the models' alone.
    pub fn holds_quality(&self) -> bool {
        let least = if self.shared { tiro_engine::manifest::QUALITY_SHARED_MIB } else { Self::QUALITY_MIB };
        self.mib.is_none_or(|mib| mib >= least)
    }

    /// Its memory as cards are sold: `24 GB`.
    pub fn memory(&self) -> Option<String> {
        self.mib.map(|mib| format!("{:.0} GB", mib as f64 / 1024.0))
    }
}

/// The computer's dedicated GPU, or its Apple chip, asked of the engine (`--gpu`: its name,
/// then its memory, then `shared` when that memory is the computer's own); `None` without one.
pub fn dedicated_gpu(launch: &Launch) -> Option<Gpu> {
    let mut cmd = Command::new(&launch.exe);
    cmd.arg("--runtime").arg(&launch.runtime).arg("--gpu");
    cmd.envs(launch.env.iter().map(|(k, v)| (k, v)));
    let out = spawn_quiet(&mut cmd, &launch.home).ok()?.wait_with_output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout);
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let name = lines.next().filter(|_| out.status.success())?.to_string();
    let mib = lines.next().and_then(|l| l.parse().ok());
    Some(Gpu { name, mib, shared: lines.next() == Some("shared") })
}

pub struct Engine {
    launch: Launch,
    child: Option<(Child, ChildStdin)>,
    tx: Sender<Msg>,
    /// Counts the processes started, so the end of an old one is told from the current's.
    generation: u64,
}

impl Engine {
    pub fn new(launch: Launch) -> (Engine, Receiver<Msg>) {
        let (tx, rx) = channel();
        (
            Engine {
                launch,
                child: None,
                tx,
                generation: 0,
            },
            rx,
        )
    }

    /// Whether `msg` is not the end of a process that was already replaced.
    pub fn is_current(&self, msg: &Msg) -> bool {
        !matches!(msg, Msg::Exited(g) if *g != self.generation)
    }

    /// A sender into the same channel, for other processes' messages (downloads).
    pub fn sender(&self) -> Sender<Msg> {
        self.tx.clone()
    }

    /// Changes how the next process starts; the running one is left alone.
    pub fn set_launch(&mut self, launch: Launch) {
        self.launch = launch;
    }

    /// Sends `command`, starting the process first when none runs.
    pub fn send(&mut self, command: &wire::Command) -> std::io::Result<()> {
        if let Some((child, _)) = &mut self.child {
            if !matches!(child.try_wait(), Ok(None)) {
                self.child = None;
            }
        }
        if self.child.is_none() {
            self.child = Some(self.spawn()?);
        }
        let (_, stdin) = self.child.as_mut().expect("started above");
        let mut line = serde_json::to_vec(command)?;
        line.push(b'\n');
        let sent = stdin.write_all(&line).and_then(|()| stdin.flush());
        if sent.is_err() {
            self.child = None;
        }
        sent
    }

    /// Asks the process to end, and kills it if it does not within a second.
    pub fn shutdown(&mut self) {
        if let Some((mut child, mut stdin)) = self.child.take() {
            let _ = stdin.write_all(b"{\"type\":\"shutdown\"}\n");
            drop(stdin);
            for _ in 0..10 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = child.kill();
        }
    }

    fn spawn(&mut self) -> std::io::Result<(Child, ChildStdin)> {
        self.generation += 1;
        let generation = self.generation;
        let l = &self.launch;
        let mut cmd = Command::new(&l.exe);
        cmd.args(l.args()).envs(l.env.iter().map(|(k, v)| (k, v)));
        let mut child = spawn_quiet(&mut cmd, &l.home)?;
        let stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(e) = serde_json::from_str::<Event>(&line) {
                    if tx.send(Msg::Event(e)).is_err() {
                        return;
                    }
                }
            }
            let _ = tx.send(Msg::Exited(generation));
        });
        Ok((child, stdin))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Runs `cmd`, giving it `input`, and returns what it wrote when it ended well within
/// `limit`; a program that takes longer is ended. For the owner's own program
/// (`settings.hook`) and for the engine's one-shot modes.
pub fn run_piped(cmd: &mut Command, home: &std::path::Path, input: &str, limit: std::time::Duration) -> Option<String> {
    use std::io::Read;
    let mut child = spawn_quiet(cmd, home).ok()?;
    let (mut stdin, mut stdout) = (child.stdin.take()?, child.stdout.take()?);
    let input = input.to_string();
    std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).ok().map(|_| out)
    });
    let until = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = reader.join().ok()??;
                return (status.success() && !out.trim().is_empty()).then(|| out.trim().to_string());
            }
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

/// Starts `cmd` with piped stdin and stdout, its stderr appended to `<home>/engine.log`, and
/// no console window on Windows.
pub fn spawn_quiet(cmd: &mut Command, home: &std::path::Path) -> std::io::Result<Child> {
    let _ = std::fs::create_dir_all(home);
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("engine.log"))
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd.spawn()?;
    #[cfg(windows)]
    tie_to_this_process(&child);
    Ok(child)
}

/// Puts `child` in a job that closes with Tiro, so that the engine and the `llama-server` it
/// starts end when Tiro does, even when Tiro is killed: about 5 GB of models never outlive
/// the app.
#[cfg(windows)]
fn tie_to_this_process(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    // The job's handle stays open for the life of the process; the system closes it, and
    // with it the job's processes, when Tiro ends.
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| {
        // SAFETY: a new unnamed job, given the kill-on-close limit through a zeroed struct of
        // the size the call expects.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return 0;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            job as usize
        }
    });
    if job != 0 {
        // SAFETY: both handles are live; failure leaves the child as it was.
        unsafe {
            AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
        }
    }
}
