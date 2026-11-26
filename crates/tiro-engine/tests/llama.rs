use tiro_engine::types::VoiceFailure;
use tiro_engine::engine::Polisher;
use tiro_engine::improve::{Ask, Role};
use tiro_engine::llama::{discrete_gpu, LlamaClient, LlamaServer};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Bodies = Arc<Mutex<Vec<serde_json::Value>>>;

/// A llama-server stand-in: answers `/health` and `/v1/chat/completions` with fixed JSON after
/// `delay` (as server-sent events, three characters per chunk, when the body asks for a
/// stream), and keeps the bodies it was posted.
fn fake_server(content: &'static str, delay: Duration) -> (String, Bodies) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let bodies: Bodies = Arc::default();
    let seen = bodies.clone();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { continue };
            let seen = seen.clone();
            std::thread::spawn(move || answer(conn, content, delay, &seen));
        }
    });
    (url, bodies)
}

fn answer(conn: TcpStream, content: &str, delay: Duration, seen: &Bodies) {
    let mut reader = BufReader::new(conn.try_clone().unwrap());
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; length];
    let _ = reader.read_exact(&mut body);
    let mut kind = "application/json";
    let (status, reply) = if request_line.starts_with("GET /health ") {
        ("200 OK", r#"{"status":"ok"}"#.to_string())
    } else if request_line.starts_with("POST /v1/chat/completions ") {
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let stream = body["stream"] == true;
        seen.lock().unwrap().push(body);
        std::thread::sleep(delay);
        if stream {
            kind = "text/event-stream";
            let chars: Vec<char> = content.chars().collect();
            let mut events = String::new();
            for piece in chars.chunks(3) {
                let piece: String = piece.iter().collect();
                let chunk = serde_json::json!({
                    "choices": [{"index": 0, "delta": {"content": piece}}]
                });
                events.push_str(&format!("data: {chunk}\n\n"));
            }
            events.push_str("data: [DONE]\n\n");
            ("200 OK", events)
        } else {
            let reply = serde_json::json!({
                "choices": [{"index": 0, "message": {"role": "assistant", "content": content}}]
            });
            ("200 OK", reply.to_string())
        }
    } else {
        ("404 Not Found", "{}".to_string())
    };
    let mut conn = conn;
    let _ = write!(
        conn,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
}

fn hola() -> Ask {
    Ask {
        system: String::new(),
        turns: vec![(Role::User, "hola".into())],
        max_tokens: 50,
    }
}

#[test]
fn llama_polisher_against_fake_server() {
    let (url, bodies) = fake_server("  Ejecuta cargo clippy.\n", Duration::ZERO);
    let mut client = LlamaClient::new(&url);
    let ask = Ask {
        system: "Corrige.".into(),
        turns: vec![
            (Role::User, "<dictado>ejecuta cargo clipi</dictado>".into()),
            (Role::Assistant, "Ejecuta cargo.".into()),
            (Role::User, "Falta clippy.".into()),
        ],
        max_tokens: 58,
    };
    let mut partials = Vec::new();
    let out = client
        .polish(&ask, Duration::from_secs(5), &mut |so_far: &str| {
            partials.push(so_far.to_string());
            true
        })
        .unwrap();
    assert_eq!(out, "Ejecuta cargo clippy.");
    // The answer so far, trimmed, each time a chunk came: it grows to the whole answer.
    assert_eq!(partials.first().map(String::as_str), Some("E"));
    assert_eq!(
        partials.last().map(String::as_str),
        Some("Ejecuta cargo clippy.")
    );
    assert!(partials.windows(2).all(|w| w[1].starts_with(w[0].as_str())));

    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies.len(), 1);
    let body = &bodies[0];
    assert_eq!(body["temperature"], 0);
    assert_eq!(body["cache_prompt"], true);
    assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["max_tokens"], 58);
    // The instructions, then the turns in order with who speaks in each.
    assert_eq!(
        body["messages"],
        serde_json::json!([
            {"role": "system", "content": "Corrige."},
            {"role": "user", "content": "<dictado>ejecuta cargo clipi</dictado>"},
            {"role": "assistant", "content": "Ejecuta cargo."},
            {"role": "user", "content": "Falta clippy."},
        ])
    );
}

#[test]
fn llama_polish_stops_when_partial_says_so() {
    let (url, _) = fake_server("Una respuesta bastante larga.", Duration::ZERO);
    let mut client = LlamaClient::new(&url);
    let mut calls = 0;
    let err = client
        .polish(&hola(), Duration::from_secs(5), &mut |_| {
            calls += 1;
            calls < 3
        })
        .unwrap_err();
    assert_eq!(err.failure, VoiceFailure::Other);
    assert_eq!(calls, 3);
}

#[test]
fn llama_chat_is_not_streamed() {
    let (url, bodies) = fake_server("  Un título  ", Duration::ZERO);
    let client = LlamaClient::new(&url);
    let body = serde_json::json!({"messages": [{"role": "user", "content": "x"}]});
    assert_eq!(
        client.chat(&body, Duration::from_secs(5)).unwrap(),
        "Un título"
    );
    assert!(bodies.lock().unwrap()[0].get("stream").is_none());
}

#[test]
fn llama_timeout_is_an_error() {
    let (url, _) = fake_server("late", Duration::from_secs(3));
    let mut client = LlamaClient::new(&url);
    let started = Instant::now();
    let err = client
        .polish(&hola(), Duration::from_millis(2_500), &mut |_| true)
        .unwrap_err();
    let took = started.elapsed();
    assert_eq!(err.failure, VoiceFailure::Other);
    assert!(took < Duration::from_millis(2_900), "{took:?}");
}

#[test]
fn llama_unreachable_is_an_error() {
    // A port that was free a moment ago: nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut client = LlamaClient::new(&format!("http://127.0.0.1:{port}"));
    assert!(client
        .polish(&hola(), Duration::from_secs(2), &mut |_| true)
        .is_err());
}

#[test]
fn llama_server_without_its_program_is_models_missing() {
    let dir = tempfile::tempdir().unwrap();
    let err = LlamaServer::start(
        &dir.path().join("llama-server.exe"),
        Path::new("model.gguf"),
        None,
        4,
    )
    .err()
    .unwrap();
    assert_eq!(err.failure, VoiceFailure::ModelsMissing);
}

#[test]
fn llama_server_without_its_draft_is_models_missing() {
    let dir = tempfile::tempdir().unwrap();
    let (exe, model) = (
        dir.path().join("llama-server.exe"),
        dir.path().join("m.gguf"),
    );
    std::fs::write(&exe, b"").unwrap();
    std::fs::write(&model, b"").unwrap();
    let err = LlamaServer::start(&exe, &model, Some(&dir.path().join("mtp.gguf")), 4)
        .err()
        .unwrap();
    assert_eq!(err.failure, VoiceFailure::ModelsMissing);
    assert!(err.message.contains("draft"), "{}", err.message);
}

#[test]
fn the_discrete_gpu_is_picked_over_an_integrated_one() {
    let log = "\
0.00.004 I load_backend: loaded RPC backend from ggml-rpc.dll
0.00.095 D ggml_vulkan: Found 2 Vulkan devices:
0.00.098 D ggml_vulkan: 0 = AMD Radeon(TM) Graphics (AMD proprietary driver) | uma: 1 | fp16: 1 | warp size: 32
0.00.099 D ggml_vulkan: 1 = AMD Radeon RX 7900 XTX (AMD proprietary driver) | uma: 0 | fp16: 1 | warp size: 64
Available devices:
  Vulkan0: AMD Radeon(TM) Graphics (48261 MiB, 45848 MiB free)
  Vulkan1: AMD Radeon RX 7900 XTX (24560 MiB, 23748 MiB free)
";
    assert_eq!(discrete_gpu(log).as_deref(), Some("Vulkan1"));
}

#[test]
fn an_integrated_gpu_alone_or_none_runs_on_the_cpu() {
    let integrated = "ggml_vulkan: 0 = Intel(R) UHD Graphics | uma: 1 | fp16: 1 |\n";
    assert_eq!(discrete_gpu(integrated), None);
    assert_eq!(discrete_gpu("Available devices:\n"), None);
    assert_eq!(discrete_gpu(""), None);
}
