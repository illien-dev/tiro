//! The engine process: started on the first dictation, started again after it exits (its
//! keep-warm time ran out, or it crashed). Its events come through one channel.

use std::io::{BufRead, BufReader, Write};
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
}

/// How to start the engine.
#[derive(Debug, Clone)]
pub struct Launch {
    pub exe: PathBuf,
    pub home: PathBuf,
    pub runtime: PathBuf,
    pub device: Option<String>,
    pub keep_warm_min: u32,
    /// Extra environment, for tests (`TIRO_TEST_VOICE_SCRIPT`).
    pub env: Vec<(String, String)>,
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
        cmd.arg("--home")
            .arg(&l.home)
            .arg("--runtime")
            .arg(&l.runtime)
            .arg("--keep-warm")
            .arg(l.keep_warm_min.max(1).to_string());
        if let Some(device) = &l.device {
            cmd.arg("--device").arg(device);
        }
        cmd.envs(l.env.iter().map(|(k, v)| (k, v)));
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
