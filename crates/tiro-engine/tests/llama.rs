use tiro_engine::types::VoiceFailure;
use tiro_engine::engine::Polisher;
use tiro_engine::improve::{Ask, Role};
use tiro_engine::llama::{discrete_gpu, gpu_memory, LlamaClient, LlamaServer};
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
        fixed: 0,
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
        fixed: 0,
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
    let (url, bodies) = fake_server("  Un tÃ­tulo  ", Duration::ZERO);
    let client = LlamaClient::new(&url);
    let body = serde_json::json!({"messages": [{"role": "user", "content": "x"}]});
    assert_eq!(
        client.chat(&body.to_string(), Duration::from_secs(5)).unwrap(),
        "Un tÃ­tulo"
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
        None,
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
    let err = LlamaServer::start(&exe, &model, Some(&dir.path().join("mtp.gguf")), 4, None)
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

type Calls = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

/// A llama-server stand-in that keeps slots: a saved slot is a file it writes in `dir`, and
/// it restores only a file it wrote. Every POST is kept, as its path and its body.
fn fake_slots(dir: &Path) -> (String, Calls) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let calls: Calls = Arc::default();
    let (seen, dir) = (calls.clone(), dir.to_path_buf());
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut conn) = conn else { continue };
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).is_err() {
                continue;
            }
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let path = request_line.split(' ').nth(1).unwrap_or_default().to_string();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let file = dir.join(body["filename"].as_str().unwrap_or("none"));
            let (status, reply) = match path.as_str() {
                "/health" => ("200 OK", "{}".to_string()),
                "/apply-template" => {
                    let prompt = format!(
                        "<s>{}|{}",
                        body["messages"][0]["content"].as_str().unwrap(),
                        body["messages"][1]["content"].as_str().unwrap()
                    );
                    ("200 OK", serde_json::json!({"prompt": prompt}).to_string())
                }
                "/completion" => ("200 OK", r#"{"content":""}"#.to_string()),
                "/slots/0?action=save" => {
                    std::fs::write(&file, "state").unwrap();
                    ("200 OK", r#"{"n_saved":1}"#.to_string())
                }
                "/slots/0?action=restore" => {
                    if std::fs::read(&file).is_ok_and(|kept| kept == b"state") {
                        ("200 OK", r#"{"n_restored":1}"#.to_string())
                    } else {
                        ("500 Internal Server Error", "{}".to_string())
                    }
                }
                "/v1/chat/completions" => {
                    let chunk = serde_json::json!({"choices": [{"delta": {"content": "Listo."}}]});
                    ("200 OK", format!("data: {chunk}\n\ndata: [DONE]\n\n"))
                }
                _ => ("404 Not Found", "{}".to_string()),
            };
            if request_line.starts_with("POST ") {
                seen.lock().unwrap().push((path, body));
            }
            let _ = write!(
                conn,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (url, calls)
}

/// A question whose instructions start with `fixed`, which every text of its form shares.
fn ask_of(fixed: &str, text: &str) -> Ask {
    Ask {
        system: format!("{fixed}El mensaje está en español."),
        turns: vec![(Role::User, text.into())],
        max_tokens: 50,
        fixed: fixed.len(),
    }
}

/// The paths posted since `from`, in order.
fn paths(calls: &Calls, from: usize) -> Vec<String> {
    calls.lock().unwrap()[from..].iter().map(|(path, _)| path.clone()).collect()
}

const READ_AND_SAVED: [&str; 4] = [
    "/apply-template",
    "/completion",
    "/slots/0?action=save",
    "/v1/chat/completions",
];

fn asked(client: &mut LlamaClient, ask: &Ask) {
    assert_eq!(client.polish(ask, Duration::from_secs(5), &mut |_| true).unwrap(), "Listo.");
}

#[test]
fn the_fixed_instructions_are_read_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    let mut client = LlamaClient::new(&url).keeping(dir.path(), "v1");
    asked(&mut client, &ask_of("Instrucciones.\n\n", "uno"));
    assert_eq!(paths(&calls, 0), READ_AND_SAVED);
    {
        let calls = calls.lock().unwrap();
        // The server reads the prompt as its template writes it, up to where the fixed part
        // ends, and writes nothing.
        assert_eq!(calls[1].1["prompt"], "<s>Instrucciones.\n\n");
        assert_eq!(calls[1].1["n_predict"], 0);
        assert_eq!(calls[1].1["cache_prompt"], true);
        let name = calls[2].1["filename"].as_str().unwrap();
        assert!(name.starts_with("v1-") && name.ends_with(".bin"), "{name}");
        assert!(dir.path().join(name).is_file());
    }
    // The next text of the same form finds them in the server.
    asked(&mut client, &ask_of("Instrucciones.\n\n", "dos"));
    assert_eq!(paths(&calls, 4), ["/v1/chat/completions"]);
}

#[test]
fn kept_instructions_are_restored_by_a_new_server() {
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    asked(
        &mut LlamaClient::new(&url).keeping(dir.path(), "v1"),
        &ask_of("Instrucciones.\n\n", "uno"),
    );
    let mut again = LlamaClient::new(&url).keeping(dir.path(), "v1");
    asked(&mut again, &ask_of("Instrucciones.\n\n", "dos"));
    assert_eq!(paths(&calls, 4), ["/slots/0?action=restore", "/v1/chat/completions"]);
    let calls = calls.lock().unwrap();
    assert_eq!(calls[4].1["filename"], calls[2].1["filename"]);
}

#[test]
fn another_form_takes_the_place_of_the_one_the_server_holds() {
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    let mut client = LlamaClient::new(&url).keeping(dir.path(), "v1");
    asked(&mut client, &ask_of("Corto.\n\n", "uno"));
    asked(&mut client, &ask_of("Largo.\n\n", "dos"));
    assert_eq!(paths(&calls, 4), READ_AND_SAVED);
    asked(&mut client, &ask_of("Corto.\n\n", "tres"));
    assert_eq!(paths(&calls, 8), ["/slots/0?action=restore", "/v1/chat/completions"]);
    let calls = calls.lock().unwrap();
    assert_eq!(calls[8].1["filename"], calls[2].1["filename"]);
    assert_ne!(calls[6].1["filename"], calls[2].1["filename"]);
}

#[test]
fn kept_instructions_that_do_not_restore_are_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    asked(
        &mut LlamaClient::new(&url).keeping(dir.path(), "v1"),
        &ask_of("Instrucciones.\n\n", "uno"),
    );
    let name = calls.lock().unwrap()[2].1["filename"].as_str().unwrap().to_string();
    std::fs::write(dir.path().join(&name), "cut short").unwrap();
    let mut again = LlamaClient::new(&url).keeping(dir.path(), "v1");
    asked(&mut again, &ask_of("Instrucciones.\n\n", "dos"));
    let mut expected = vec!["/slots/0?action=restore"];
    expected.extend(READ_AND_SAVED);
    assert_eq!(paths(&calls, 4), expected);
    assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), b"state");
}

#[test]
fn what_another_build_kept_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let (old, ours) = (dir.path().join("v0-00ff.bin"), dir.path().join("v1-00ff.bin"));
    std::fs::write(&old, "x").unwrap();
    std::fs::write(&ours, "x").unwrap();
    let _ = LlamaClient::new("http://127.0.0.1:1").keeping(dir.path(), "v1");
    assert!(!old.exists() && ours.exists());
}

#[test]
fn nothing_is_kept_without_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    asked(&mut LlamaClient::new(&url), &ask_of("Instrucciones.\n\n", "uno"));
    assert_eq!(paths(&calls, 0), ["/v1/chat/completions"]);
}

#[test]
fn the_instructions_are_read_ahead_of_the_first_text() {
    // The warm-up: with or without a folder, the server reads the fixed part before any text.
    let dir = tempfile::tempdir().unwrap();
    let (url, calls) = fake_slots(dir.path());
    let mut client = LlamaClient::new(&url);
    client.prepare("Instrucciones.\n\n", Duration::from_secs(5)).unwrap();
    assert_eq!(paths(&calls, 0), ["/apply-template", "/completion"]);
}

#[test]
fn the_memory_of_a_gpu_is_read_from_the_device_list() {
    let log = "Available devices:
  Vulkan0: AMD Radeon RX 7900 XTX (24560 MiB, 23748 MiB free)
                 Vulkan1: AMD Radeon(TM) Graphics (48261 MiB, 45848 MiB free)
";
    assert_eq!(gpu_memory(log, "Vulkan0"), Some(24560));
    assert_eq!(gpu_memory(log, "Vulkan1"), Some(48261));
    assert_eq!(gpu_memory(log, "Vulkan2"), None);
    assert_eq!(gpu_memory("", "Vulkan0"), None);
}

#[test]
fn the_request_is_the_json_serde_would_write() {
    let hard = "di \"hola\"\n\t\\ / \u{1} \u{1F600}";
    let ask = Ask {
        system: hard.into(),
        turns: vec![(Role::User, "uno".into()), (Role::Assistant, hard.into()), (Role::User, String::new())],
        max_tokens: 77,
        fixed: 0,
    };
    let body: serde_json::Value = serde_json::from_str(&tiro_engine::llama::request(&ask)).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "messages": [
                {"role": "system", "content": hard},
                {"role": "user", "content": "uno"},
                {"role": "assistant", "content": hard},
                {"role": "user", "content": ""},
            ],
            "temperature": 0,
            "max_tokens": 77,
            "cache_prompt": true,
            "chat_template_kwargs": {"enable_thinking": false},
        })
    );
}
