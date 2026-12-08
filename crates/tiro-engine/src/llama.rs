//! The polisher: a llama-server child process and the HTTP client that asks it. argozd runs
//! one of its own on the titles model (`argoz_service::titles`), through [`LlamaServer::chat`].
//! The polish is streamed, so that an interrupt ends it while it is written; the titles are not.

use crate::devices::DeviceCache;
use crate::engine::{EngineError, Polisher};
use crate::http::Request;
use crate::improve::{Ask, Role};
use crate::json::{quoted, Json};
use crate::types::VoiceFailure;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long llama-server has to load its model and answer `/health`.
const START_LIMIT: Duration = Duration::from_secs(30);
/// The pause between two `/health` probes while it starts: the server is seen up at most this
/// long after it is.
const START_RETRY: Duration = Duration::from_millis(25);
/// The context window the server is started with: the instructions (about 1 600 tokens), a
/// piece of a long text (300 words, about 550 tokens), its answer, and the same again when a
/// lost constraint is asked for.
const CONTEXT: u32 = 8_192;
/// How long `llama-server --list-devices` has to say which GPUs it sees.
const PROBE_LIMIT: Duration = Duration::from_secs(10);
/// How long the server has to read a form's instructions the first time (7 s on four
/// laptop cores, measured), ahead of a text of that form.
const READ_LIMIT: Duration = Duration::from_secs(60);
/// How long it has to write what it read to a file, or to read it back.
const KEEP_LIMIT: Duration = Duration::from_secs(30);
/// Stands where the fixed instructions end, in the prompt the server's template writes.
const MARK: &str = "\u{1}tiro\u{1}";

/// The discrete GPU of a `llama-server --verbose --list-devices` log, as `--device` names
/// it (`Vulkan0`): the first Vulkan device that does not share the system's memory
/// (`uma: 0`). An integrated GPU is passed over: it is no faster than the CPU for this model
/// and, beside a discrete one, slows it down (`docs/reports/2026-11-polish-bench.md`).
pub fn discrete_gpu(log: &str) -> Option<String> {
    log.lines().find_map(|line| {
        let (_, device) = line.split_once("ggml_vulkan: ")?;
        let (index, rest) = device.split_once(" = ")?;
        let index: u32 = index.trim().parse().ok()?;
        rest.contains("| uma: 0 |")
            .then(|| format!("Vulkan{index}"))
    })
}

/// The memory of the GPU `device` (`Vulkan0`) in MiB, from the list of devices that ends the
/// same log: `Vulkan0: AMD Radeon RX 7900 XTX (24560 MiB, 23748 MiB free)`.
pub fn gpu_memory(log: &str, device: &str) -> Option<u64> {
    log.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(device)?.strip_prefix(": ")?;
        let (_, memory) = rest.rsplit_once(" (")?;
        memory.split_once(" MiB")?.0.parse().ok()
    })
}

/// Asks `exe` which GPUs it sees and returns the discrete one ([`discrete_gpu`]); `None`
/// when there is none, when the build has no GPU backend, or when it does not answer
/// within [`PROBE_LIMIT`] (it is then ended by its handle).
pub fn probe_gpu(exe: &Path) -> Option<String> {
    discrete_gpu(&probe(exe)?)
}

/// The memory of the discrete GPU `exe` sees, in MiB.
pub fn probe_gpu_memory(exe: &Path) -> Option<u64> {
    let log = probe(exe)?;
    gpu_memory(&log, &discrete_gpu(&log)?)
}

/// The discrete GPU to start `exe` on: the one `devices` knows of, else the one `exe` says
/// it sees ([`probe_gpu`]), recorded in `devices` for the next start.
pub fn gpu_of(exe: &Path, devices: Option<&DeviceCache>) -> Option<String> {
    let Some(devices) = devices else {
        return probe_gpu(exe);
    };
    if let Some(known) = devices.known().llama {
        return known;
    }
    let found = probe_gpu(exe);
    devices.set_llama(found.as_deref());
    found
}

/// What `exe` says of the devices it sees.
fn probe(exe: &Path) -> Option<String> {
    let mut command = Command::new(exe);
    command
        .args(["--verbose", "--list-devices"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let mut child = command.spawn().ok()?;
    let pipes: [Box<dyn Read + Send>; 2] = [
        Box::new(child.stdout.take()?),
        Box::new(child.stderr.take()?),
    ];
    let (sender, said) = mpsc::channel();
    for pipe in pipes {
        let sender = sender.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = BufReader::new(pipe).read_to_string(&mut text);
            let _ = sender.send(text);
        });
    }
    drop(sender);
    let end = Instant::now() + PROBE_LIMIT;
    let mut log = String::new();
    for _ in 0..2 {
        match said.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(text) => log.push_str(&text),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let _ = child.wait();
    Some(log)
}

fn other(message: impl Into<String>) -> EngineError {
    EngineError {
        failure: VoiceFailure::Other,
        message: message.into(),
    }
}

/// FNV-1a over `parts`: a name for what the server keeps, the same on every run.
fn fnv(parts: &[&[u8]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in parts.iter().flat_map(|part| part.iter().chain(&[0xff])) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Asks an OpenAI-compatible llama-server at `base` to polish a text, or anything else.
///
/// The instructions are long (about 1 300 tokens) and four laptop cores read 130 to 145
/// tokens a second, so the server reads the part every text of a form shares ([`Ask::fixed`]) once,
/// ahead of the text ([`prepare`](Self::prepare)). With a folder ([`keeping`](Self::keeping))
/// it also writes what it read there (`/slots`), and a later server, or the same one after a
/// text of another form, reads the file back in a tenth of a second instead.
pub struct LlamaClient {
    base: String,
    /// The folder the server keeps its slots in, and what their names start with.
    kept: Option<(PathBuf, String)>,
    /// The fixed instructions the server's slot holds, by their hash.
    held: Option<u64>,
}

impl LlamaClient {
    /// `base` is the server's root, such as `http://127.0.0.1:8080`.
    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            kept: None,
            held: None,
        }
    }

    /// Keeps the instructions the server reads in `dir`, which the server was started with as
    /// its `--slot-save-path`, in files whose names start with `stamp`: the model, the
    /// runtime and the version that wrote them. Files of another stamp are removed.
    pub fn keeping(mut self, dir: &Path, stamp: &str) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let ours = format!("{stamp}-");
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if !entry.file_name().to_string_lossy().starts_with(&ours) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        self.kept = Some((dir.to_path_buf(), ours));
        self
    }

    /// Posts `body` to `path` and returns the JSON answered. Waits at most `timeout`.
    fn post(
        &self,
        path: &str,
        body: &str,
        timeout: Duration,
    ) -> Result<Json, EngineError> {
        let mut response = Request::local(&format!("{}{path}", self.base), timeout)
            .post(body)
            .map_err(|e| other(format!("llama-server request: {e}")))?;
        let mut reply = String::new();
        response
            .read_to_string(&mut reply)
            .map_err(|e| other(format!("llama-server reply: {e}")))?;
        if response.status != 200 {
            return Err(other(format!("llama-server answered {}", response.status)));
        }
        Json::parse(&reply).map_err(|e| other(format!("llama-server reply: {e}")))
    }

    /// Has the server's slot hold `fixed`, the start of a system message, and nothing after
    /// it: read back from its file when there is one, else read (within `timeout`) and
    /// written to it. Nothing is done when the slot holds it already.
    pub fn prepare(&mut self, fixed: &str, timeout: Duration) -> Result<(), EngineError> {
        let key = fnv(&[fixed.as_bytes()]);
        if self.held == Some(key) {
            return Ok(());
        }
        self.held = None;
        let file = self
            .kept
            .as_ref()
            .map(|(dir, ours)| (dir.clone(), format!("{ours}{key:016x}.bin")));
        if let Some((dir, name)) = &file {
            if dir.join(name).is_file() {
                let restore = format!(r#"{{"filename":{}}}"#, quoted(name));
                if self.post("/slots/0?action=restore", &restore, KEEP_LIMIT).is_ok() {
                    self.held = Some(key);
                    return Ok(());
                }
                let _ = std::fs::remove_file(dir.join(name));
            }
        }
        // The prompt as the model's template writes it, cut where the fixed part ends: read
        // so, the slot holds exactly what the next text's prompt starts with.
        let templated = self.post(
            "/apply-template",
            &format!(
                r#"{{"messages":[{{"role":"system","content":{}}},{{"role":"user","content":"x"}}],"chat_template_kwargs":{{"enable_thinking":false}}}}"#,
                quoted(&format!("{fixed}{MARK}"))
            ),
            KEEP_LIMIT,
        )?;
        let (start, _) = templated
            .get("prompt")
            .text()
            .and_then(|prompt| prompt.split_once(MARK))
            .ok_or_else(|| other("llama-server's template does not show the instructions"))?;
        self.post(
            "/completion",
            &format!(r#"{{"prompt":{},"n_predict":0,"cache_prompt":true}}"#, quoted(start)),
            timeout,
        )?;
        self.held = Some(key);
        if let Some((_, name)) = &file {
            let save = format!(r#"{{"filename":{}}}"#, quoted(name));
            if let Err(e) = self.post("/slots/0?action=save", &save, KEEP_LIMIT) {
                eprintln!("tiro-engine: the instructions were not kept ({})", e.message);
            }
        }
        Ok(())
    }

    /// Whether `/health` answers 200 within `timeout`.
    fn healthy(&self, timeout: Duration) -> bool {
        Request::local(&format!("{}/health", self.base), timeout)
            .get()
            .is_ok_and(|r| r.status == 200)
    }

    /// Posts `body` (a chat completion request, a JSON object) to `/v1/chat/completions` and
    /// returns the text of the first choice, trimmed. Waits at most `timeout`.
    pub fn chat(&self, body: &str, timeout: Duration) -> Result<String, EngineError> {
        let reply = self.post("/v1/chat/completions", body, timeout)?;
        reply
            .get("choices")
            .at(0)
            .get("message")
            .get("content")
            .text()
            .map(|s| s.trim().to_string())
            .ok_or_else(|| other("llama-server reply has no content"))
    }

    /// [`chat`](Self::chat) with `"stream": true`: reads the server-sent events as they come
    /// and calls `partial` with the answer so far each time it grows, stopping with an error
    /// when it returns false. Returns the whole answer, trimmed. The whole exchange takes at
    /// most `timeout`.
    pub fn chat_stream(
        &self,
        body: &str,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
        // The request with `"stream": true` as its last field.
        let fields = body.trim().strip_suffix('}').map_or("{", str::trim_end);
        let body = format!(r#"{fields}{}"stream":true}}"#, if fields.ends_with('{') { "" } else { "," });
        let response = Request::local(&format!("{}/v1/chat/completions", self.base), timeout)
            .post(&body)
            .map_err(|e| other(format!("llama-server request: {e}")))?;
        if response.status != 200 {
            return Err(other(format!("llama-server answered {}", response.status)));
        }
        let mut answer = String::new();
        for line in BufReader::new(response).lines() {
            let line = line.map_err(|e| other(format!("llama-server reply: {e}")))?;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                break;
            }
            let chunk = Json::parse(data).map_err(|e| other(format!("llama-server reply: {e}")))?;
            let piece = chunk.get("choices").at(0).get("delta").get("content").text().unwrap_or("");
            if !piece.is_empty() {
                answer.push_str(piece);
                if !partial(answer.trim()) {
                    // Dropping the reader closes the connection: the server stops writing.
                    return Err(other("interrupted"));
                }
            }
        }
        let answer = answer.trim();
        if answer.is_empty() {
            return Err(other("llama-server reply has no content"));
        }
        Ok(answer.to_string())
    }
}

/// The chat completion request for `ask`: no thinking, no randomness, the prompt cached.
pub fn request(ask: &Ask) -> String {
    let mut body = format!(r#"{{"messages":[{{"role":"system","content":{}}}"#, quoted(&ask.system));
    for (role, content) in &ask.turns {
        let role = match role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        body.push_str(&format!(r#",{{"role":"{role}","content":{}}}"#, quoted(content)));
    }
    body.push_str(&format!(
        r#"],"temperature":0,"max_tokens":{},"cache_prompt":true,"chat_template_kwargs":{{"enable_thinking":false}}}}"#,
        ask.max_tokens
    ));
    body
}

impl Polisher for LlamaClient {
    fn polish(
        &mut self,
        ask: &Ask,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
        match ask.system.get(..ask.fixed) {
            // A text whose form the slot does not hold: the form's file takes its place,
            // instead of the server reading the form again after the last one.
            Some(fixed) if self.kept.is_some() && !fixed.is_empty() => {
                if let Err(e) = self.prepare(fixed, READ_LIMIT) {
                    eprintln!("tiro-engine: the instructions are read with the text ({})", e.message);
                }
            }
            _ => self.held = None,
        }
        self.chat_stream(&request(ask), timeout, partial)
    }
}

/// A llama-server child serving one model on a local port, stopped by its own PID on drop.
pub struct LlamaServer {
    child: Child,
    client: LlamaClient,
}

impl LlamaServer {
    /// Starts `exe` on `model` and waits, at most 30 s, until it answers `/health`. With a
    /// `draft`, the model's multi-token-prediction head, the server drafts tokens with it and
    /// checks them with the model (`--spec-type draft-mtp`): the same answer, written faster.
    /// The model runs on the discrete GPU when the machine has one ([`probe_gpu`]), several
    /// times faster than on the CPU; when it has none, or the server does not start on it
    /// (too little memory, a driver that fails), on the CPU. There, with `kept`, the server
    /// keeps the instructions it reads in that folder ([`LlamaClient::keeping`]): a CPU takes
    /// 7 to 10 s to read them, a GPU half a second, which is not worth the files.
    pub fn start(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
        kept: Option<&Path>,
    ) -> Result<Self, EngineError> {
        Self::start_with(exe, model, draft, threads, kept, None, |_| {})
    }

    /// Starts `exe` on `model` on the discrete GPU, or not at all: for the quality level's
    /// model, which a CPU writes too slowly with. An error without such a GPU, or when the
    /// server does not start on it. A Mac's GPU is its chip's: Metal takes it with no device
    /// named, and the worker asks for this only on a Mac with memory enough.
    pub fn start_on_gpu(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
        devices: Option<&DeviceCache>,
    ) -> Result<Self, EngineError> {
        let gpu = match cfg!(target_os = "macos") {
            true => None,
            false => Some(gpu_of(exe, devices).ok_or_else(|| other("no discrete GPU"))?),
        };
        let started = Self::spawn(exe, model, draft, threads, gpu.as_deref(), None, &mut |_| {});
        if started.is_err() {
            if let Some(devices) = devices {
                devices.forget_llama();
            }
        }
        started
    }

    /// [`start`](Self::start), handing the child to `spawned` as soon as it runs, before
    /// the wait: so that a caller can put it in a job of its own at once. With `devices`,
    /// the GPU found by an earlier start is taken without asking the server again.
    pub fn start_with(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
        kept: Option<&Path>,
        devices: Option<&DeviceCache>,
        mut spawned: impl FnMut(&Child),
    ) -> Result<Self, EngineError> {
        let files = [
            ("llama-server", Some(exe)),
            ("model", Some(model)),
            ("draft", draft),
        ];
        for (what, path) in files.into_iter().filter_map(|(w, p)| p.map(|p| (w, p))) {
            if !path.is_file() {
                return Err(EngineError {
                    failure: VoiceFailure::ModelsMissing,
                    message: format!("{what} not found: {}", path.display()),
                });
            }
        }
        if let Some(gpu) = gpu_of(exe, devices) {
            match Self::spawn(exe, model, draft, threads, Some(&gpu), None, &mut spawned) {
                Ok(server) => return Ok(server),
                Err(e) => {
                    eprintln!("tiro-engine: llama-server did not start on {gpu} ({}); on the CPU", e.message);
                    // Asked again next time: the card may be gone, or its driver changed.
                    if let Some(devices) = devices {
                        devices.forget_llama();
                    }
                }
            }
        }
        let kept = kept.filter(|_| !cfg!(target_os = "macos"));
        Self::spawn(exe, model, draft, threads, None, kept, &mut spawned)
    }

    /// What the files the server keeps depend on besides the instructions: the model, the
    /// runtime's build (the sizes of its files), the context and this version.
    fn stamp(exe: &Path, model: &Path) -> String {
        // The same for the life of the worker: worked out once.
        static STAMPS: std::sync::Mutex<Vec<(PathBuf, PathBuf, String)>> = std::sync::Mutex::new(Vec::new());
        let mut stamps = STAMPS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, stamp)) = stamps.iter().find(|(e, m, _)| e == exe && m == model) {
            return stamp.clone();
        }
        let stamp = Self::stamp_now(exe, model);
        stamps.push((exe.to_path_buf(), model.to_path_buf(), stamp.clone()));
        stamp
    }

    fn stamp_now(exe: &Path, model: &Path) -> String {
        let size = |path: &Path| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let runtime: u64 = exe
            .parent()
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| size(&entry.path()))
            .sum();
        let parts = [size(model), runtime, u64::from(CONTEXT)].map(u64::to_le_bytes);
        let hash = fnv(&[&parts[0], &parts[1], &parts[2], env!("CARGO_PKG_VERSION").as_bytes()]);
        format!("{hash:016x}")
    }

    /// One start of the server, on `gpu` (as `--device` names it) or on the CPU alone.
    fn spawn(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
        gpu: Option<&str>,
        kept: Option<&Path>,
        spawned: &mut dyn FnMut(&Child),
    ) -> Result<Self, EngineError> {
        let port = free_port()?;
        let mut command = Command::new(exe);
        command
            .arg("-m")
            .arg(model)
            .args(["--port", &port.to_string()])
            .args(["-t", &threads.max(1).to_string()])
            .args(["-c", &CONTEXT.to_string()])
            .args(["--no-webui", "-np", "1"])
            // Its empty run at start reads nothing `prepare` does not read next: skipped, the
            // server answers sooner (0.1 s on four cores; the same on a GPU).
            .arg("--no-warmup")
            // The whole cache of the sliding-window layers: the server steps back to where a
            // text parts from the last one, instead of restoring a checkpoint and reading on
            // from it (198 texts on a GPU in 44.1 s instead of 50.8 s; with Gemma 4 12B, in
            // 66.7 s instead of 158 s).
            .arg("--swa-full");
        match gpu {
            Some(gpu) => command.args(["-ngl", "99", "--device", gpu]),
            // Apple Silicon shares its memory with Metal: the GPU is always the faster one.
            None if cfg!(target_os = "macos") => command.args(["-ngl", "99"]),
            // Without it a build with a GPU backend offloads on its own.
            None => command.args(["--device", "none"]),
        };
        if let Some(draft) = draft {
            command.args(["--spec-type", "draft-mtp", "-md"]).arg(draft);
            // A row costs a GPU little, so a longer guess pays there: 7 tokens instead of the
            // server's 3 (198 texts in 47.1 s instead of 50.8 s). From 8 on it is slower than
            // 3, and on a CPU 5 and 7 change nothing.
            if gpu.is_some() {
                command.args(["--spec-draft-n-max", "7"]);
            }
        }
        // The server does not start with a folder that is not there.
        let kept = kept.filter(|dir| std::fs::create_dir_all(dir).is_ok());
        if let Some(dir) = kept {
            // The server joins the folder and a file's name as they are.
            let mut folder = dir.as_os_str().to_os_string();
            folder.push(std::path::MAIN_SEPARATOR_STR);
            command.arg("--slot-save-path").arg(folder);
        }
        command
            // stdout is the worker's line channel to argozd: the server must not write there,
            // and an unread pipe would fill and stall it.
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        no_window(&mut command);
        let child = command
            .spawn()
            .map_err(|e| other(format!("starting llama-server: {e}")))?;
        spawned(&child);
        let client = LlamaClient::new(&format!("http://127.0.0.1:{port}"));
        let mut server = Self {
            child,
            client: match kept {
                Some(dir) => client.keeping(dir, &Self::stamp(exe, model)),
                None => client,
            },
        };
        // On an error `server` is dropped, which stops the child.
        server.wait_ready()?;
        // The load read the whole model file, and the server works from its own copy of the
        // weights: the file's pages go back to the system now, not at the first idle minute.
        crate::system::trim(Some(server.child.id()));
        // On a GPU the server's threads only feed the card: above the programs of normal
        // priority they keep the polish fast while another program keeps every CPU busy,
        // and take little from it. On a CPU they would hold every core for seconds.
        if gpu.is_some() || cfg!(target_os = "macos") {
            crate::system::set_above(Some(server.child.id()), true);
        }
        Ok(server)
    }

    /// The bounded wait of the start: the only loop, and it ends within [`START_LIMIT`].
    fn wait_ready(&mut self) -> Result<(), EngineError> {
        let end = Instant::now() + START_LIMIT;
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(other(format!("llama-server exited at start: {status}")));
            }
            if self.client.healthy(Duration::from_secs(1)) {
                return Ok(());
            }
            if Instant::now() >= end {
                return Err(other("llama-server did not answer within 30 s"));
            }
            std::thread::sleep(START_RETRY);
        }
    }

    /// Whether the child still runs.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// The child's process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// [`LlamaClient::prepare`] on this server: the warm-up, ahead of the first text.
    pub fn prepare(&mut self, fixed: &str, timeout: Duration) -> Result<(), EngineError> {
        self.client.prepare(fixed, timeout)
    }

    /// [`LlamaClient::chat`] to this server.
    pub fn chat(&self, body: &str, timeout: Duration) -> Result<String, EngineError> {
        self.client.chat(body, timeout)
    }
}

impl Polisher for LlamaServer {
    fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }

    fn polish(
        &mut self,
        ask: &Ask,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
        self.client.polish(ask, timeout, partial)
    }
}

impl Drop for LlamaServer {
    fn drop(&mut self) {
        // Our own child, by its handle: never by image name.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A local port that was free a moment ago.
fn free_port() -> Result<u16, EngineError> {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| other(format!("no free port: {e}")))
}

/// The file name of llama.cpp's server.
#[cfg(windows)]
pub const EXE: &str = "llama-server.exe";
#[cfg(not(windows))]
pub const EXE: &str = "llama-server";

/// Keeps a console program from opening a window of its own when the worker has none.
#[cfg(windows)]
fn no_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_window(_command: &mut Command) {}
