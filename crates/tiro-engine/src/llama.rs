//! The polisher: a llama-server child process and the HTTP client that asks it. argozd runs
//! one of its own on the titles model (`argoz_service::titles`), through [`LlamaServer::chat`].
//! The polish is streamed, so that an interrupt ends it while it is written; the titles are not.

use crate::engine::{EngineError, Polisher};
use crate::improve::{Ask, Role};
use crate::types::VoiceFailure;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long llama-server has to load its model and answer `/health`.
const START_LIMIT: Duration = Duration::from_secs(30);
/// The pause between two `/health` probes while it starts.
const START_RETRY: Duration = Duration::from_millis(100);
/// The context window the server is started with: the instructions (about 1 600 tokens), a
/// piece of a long text (300 words, about 550 tokens), its answer, and the same again when a
/// lost constraint is asked for.
const CONTEXT: u32 = 8_192;
/// How long `llama-server --list-devices` has to say which GPUs it sees.
const PROBE_LIMIT: Duration = Duration::from_secs(10);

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

/// Asks `exe` which GPUs it sees and returns the discrete one ([`discrete_gpu`]); `None`
/// when there is none, when the build has no GPU backend, or when it does not answer
/// within [`PROBE_LIMIT`] (it is then ended by its handle).
pub fn probe_gpu(exe: &Path) -> Option<String> {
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
    discrete_gpu(&log)
}

fn other(message: impl Into<String>) -> EngineError {
    EngineError {
        failure: VoiceFailure::Other,
        message: message.into(),
    }
}

/// Asks an OpenAI-compatible llama-server at `base` to polish a text, or anything else.
pub struct LlamaClient {
    base: String,
}

impl LlamaClient {
    /// `base` is the server's root, such as `http://127.0.0.1:8080`.
    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
        }
    }

    fn agent(timeout: Duration) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into()
    }

    /// Whether `/health` answers 200 within `timeout`.
    fn healthy(&self, timeout: Duration) -> bool {
        Self::agent(timeout)
            .get(&format!("{}/health", self.base))
            .call()
            .is_ok_and(|r| r.status() == 200)
    }

    /// Posts `body` (a chat completion request) to `/v1/chat/completions` and returns the
    /// text of the first choice, trimmed. Waits at most `timeout`.
    pub fn chat(&self, body: &serde_json::Value, timeout: Duration) -> Result<String, EngineError> {
        let mut response = Self::agent(timeout)
            .post(&format!("{}/v1/chat/completions", self.base))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| other(format!("llama-server request: {e}")))?;
        let status = response.status();
        let reply = response
            .body_mut()
            .read_to_string()
            .map_err(|e| other(format!("llama-server reply: {e}")))?;
        if status != 200 {
            return Err(other(format!("llama-server answered {status}")));
        }
        let reply: serde_json::Value =
            serde_json::from_str(&reply).map_err(|e| other(format!("llama-server reply: {e}")))?;
        reply["choices"][0]["message"]["content"]
            .as_str()
            .map(|s| s.trim().to_string())
            .ok_or_else(|| other("llama-server reply has no content"))
    }

    /// [`chat`](Self::chat) with `"stream": true`: reads the server-sent events as they come
    /// and calls `partial` with the answer so far each time it grows, stopping with an error
    /// when it returns false. Returns the whole answer, trimmed. The whole exchange takes at
    /// most `timeout`.
    pub fn chat_stream(
        &self,
        body: &serde_json::Value,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
        let mut body = body.clone();
        body["stream"] = serde_json::Value::Bool(true);
        let mut response = Self::agent(timeout)
            .post(&format!("{}/v1/chat/completions", self.base))
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| other(format!("llama-server request: {e}")))?;
        let status = response.status();
        if status != 200 {
            return Err(other(format!("llama-server answered {status}")));
        }
        let mut answer = String::new();
        let reader = BufReader::new(response.body_mut().as_reader());
        for line in reader.lines() {
            let line = line.map_err(|e| other(format!("llama-server reply: {e}")))?;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                break;
            }
            let chunk: serde_json::Value = serde_json::from_str(data)
                .map_err(|e| other(format!("llama-server reply: {e}")))?;
            let piece = chunk["choices"][0]["delta"]["content"]
                .as_str()
                .unwrap_or("");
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
pub fn request(ask: &Ask) -> serde_json::Value {
    let mut messages = vec![serde_json::json!({"role": "system", "content": ask.system})];
    messages.extend(ask.turns.iter().map(|(role, content)| {
        let role = match role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        serde_json::json!({"role": role, "content": content})
    }));
    serde_json::json!({
        "messages": messages,
        "temperature": 0,
        "max_tokens": ask.max_tokens,
        "cache_prompt": true,
        "chat_template_kwargs": {"enable_thinking": false},
    })
}

impl Polisher for LlamaClient {
    fn polish(
        &mut self,
        ask: &Ask,
        timeout: Duration,
        partial: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, EngineError> {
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
    /// (too little memory, a driver that fails), on the CPU.
    pub fn start(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
    ) -> Result<Self, EngineError> {
        Self::start_with(exe, model, draft, threads, |_| {})
    }

    /// [`start`](Self::start), handing the child to `spawned` as soon as it runs, before
    /// the wait: so that a caller can put it in a job of its own at once.
    pub fn start_with(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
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
        if let Some(gpu) = probe_gpu(exe) {
            match Self::spawn(exe, model, draft, threads, Some(&gpu), &mut spawned) {
                Ok(server) => return Ok(server),
                Err(e) => eprintln!(
                    "tiro-engine: llama-server did not start on {gpu} ({}); on the CPU",
                    e.message
                ),
            }
        }
        Self::spawn(exe, model, draft, threads, None, &mut spawned)
    }

    /// One start of the server, on `gpu` (as `--device` names it) or on the CPU alone.
    fn spawn(
        exe: &Path,
        model: &Path,
        draft: Option<&Path>,
        threads: u32,
        gpu: Option<&str>,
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
            .args(["--no-webui", "-np", "1"]);
        match gpu {
            Some(gpu) => command.args(["-ngl", "99", "--device", gpu]),
            // Apple Silicon shares its memory with Metal: the GPU is always the faster one.
            None if cfg!(target_os = "macos") => command.args(["-ngl", "99"]),
            // Without it a build with a GPU backend offloads on its own.
            None => command.args(["--device", "none"]),
        };
        if let Some(draft) = draft {
            command.args(["--spec-type", "draft-mtp", "-md"]).arg(draft);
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
        let mut server = Self {
            child,
            client: LlamaClient::new(&format!("http://127.0.0.1:{port}")),
        };
        // On an error `server` is dropped, which stops the child.
        server.wait_ready()?;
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

    /// [`LlamaClient::chat`] to this server.
    pub fn chat(&self, body: &serde_json::Value, timeout: Duration) -> Result<String, EngineError> {
        self.client.chat(body, timeout)
    }
}

impl Polisher for LlamaServer {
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
