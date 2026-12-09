//! The model install against a local HTTP server: no network, no real home.

use tiro_engine::types::{VoiceInstallState, VoicePart};
use tiro_engine::install::{install_files, remove_named, uninstall_files};
use tiro_engine::manifest::{files_for_test, installed_files, models_dir, test_body, ModelFile};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

type Event = (VoiceInstallState, u64, u64);

#[derive(Debug, Clone)]
struct Seen {
    path: String,
    range: Option<String>,
    accept_encoding: Option<String>,
}

#[derive(Default)]
struct State {
    seen: Mutex<Vec<Seen>>,
    /// Names whose body is replaced (same size, wrong bytes).
    corrupt: Mutex<HashMap<String, Vec<u8>>>,
    /// The next full (non-Range) response to this name is cut at half.
    cut_once: Mutex<Vec<String>>,
    /// The next full response to this name stops at half until the receiver hears, then
    /// sends the rest.
    stall: Mutex<Option<(String, mpsc::Receiver<()>)>>,
}

struct Server {
    base: String,
    state: Arc<State>,
}

fn serve() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::new(State::default());
    let shared = state.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let state = shared.clone();
            thread::spawn(move || handle(stream, &state));
        }
    });
    Server { base, state }
}

fn handle(mut stream: TcpStream, state: &State) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
        let (mut range, mut accept_encoding) = (None, None);
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).unwrap();
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((key, value)) = header.split_once(':') {
                match key.to_ascii_lowercase().as_str() {
                    "range" => range = Some(value.trim().to_string()),
                    "accept-encoding" => accept_encoding = Some(value.trim().to_string()),
                    _ => {}
                }
            }
        }
        state.seen.lock().unwrap().push(Seen {
            path: path.clone(),
            range: range.clone(),
            accept_encoding,
        });
        if let Some(name) = path.strip_prefix("/files/") {
            // The CDN hop: a Range request must survive it.
            let head =
                format!("HTTP/1.1 302 Found\r\nLocation: /cdn/{name}\r\nContent-Length: 0\r\n\r\n");
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            continue;
        }
        let name = path.strip_prefix("/cdn/").unwrap_or("").to_string();
        let body = state
            .corrupt
            .lock()
            .unwrap()
            .get(&name)
            .cloned()
            .unwrap_or_else(|| test_body(&name));
        let (head, payload, cut) = match range.as_deref().and_then(parse_range) {
            Some(start) if start < body.len() => (
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\n\r\n",
                    body.len() - 1,
                    body.len(),
                    body.len() - start
                ),
                body[start..].to_vec(),
                false,
            ),
            _ => {
                let mut cuts = state.cut_once.lock().unwrap();
                let cut = cuts.iter().position(|n| *n == name).map(|i| cuts.remove(i)).is_some();
                (
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()),
                    body,
                    cut,
                )
            }
        };
        let _ = stream.write_all(head.as_bytes());
        let stalled = {
            let mut stall = state.stall.lock().unwrap();
            match stall.take() {
                Some((stalled, held)) if stalled == name && range.is_none() => Some(held),
                other => {
                    *stall = other;
                    None
                }
            }
        };
        if let Some(held) = stalled {
            let half = payload.len() / 2;
            let _ = stream.write_all(&payload[..half]);
            let _ = stream.flush();
            let _ = held.recv();
            if stream.write_all(&payload[half..]).is_err() {
                return;
            }
            continue;
        }
        if cut {
            let _ = stream.write_all(&payload[..payload.len() / 2]);
            return; // closes the connection mid-body
        }
        if stream.write_all(&payload).is_err() {
            return;
        }
    }
}

fn parse_range(value: &str) -> Option<usize> {
    value
        .strip_prefix("bytes=")?
        .strip_suffix('-')?
        .parse()
        .ok()
}

fn run(
    home: &std::path::Path,
    files: &[ModelFile],
    cancel: &AtomicBool,
) -> (Result<(), String>, Vec<Event>) {
    let mut events = Vec::new();
    let result = install_files(home, files, cancel, &mut |state, done, total| {
        events.push((state, done, total))
    });
    (result, events)
}

#[test]
fn install_verifies_and_renames() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let (result, events) = run(home.path(), &files, &AtomicBool::new(false));
    assert_eq!(result, Ok(()));
    for file in &files {
        let path = models_dir(home.path()).join(file.name);
        assert_eq!(std::fs::read(&path).unwrap(), test_body(file.name));
        assert!(!models_dir(home.path())
            .join(format!("{}.part", file.name))
            .exists());
    }
    assert!(installed_files(home.path(), &files));
    let total: u64 = files.iter().map(|f| f.size).sum();
    assert_eq!(
        events.last(),
        Some(&(VoiceInstallState::Installed, total, total))
    );
    assert!(events.iter().any(|e| e.0 == VoiceInstallState::Verifying));
    let downloading: Vec<u64> = events
        .iter()
        .filter(|e| e.0 == VoiceInstallState::Downloading)
        .map(|e| e.1)
        .collect();
    assert!(
        downloading.windows(2).all(|w| w[0] <= w[1]),
        "{downloading:?}"
    );
    // Throttled: far fewer events than 1000 reads, one per 256 KiB at most (plus file edges).
    assert!(events.len() <= 16, "{} events", events.len());
    // The body is requested as it is, not compressed.
    let seen = server.state.seen.lock().unwrap();
    assert!(seen
        .iter()
        .all(|s| s.accept_encoding.as_deref() == Some("identity")));
}

#[test]
fn checksum_mismatch_fails_and_removes_part() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let mut bad = test_body("alpha.bin");
    bad[10] ^= 0xff;
    server
        .state
        .corrupt
        .lock()
        .unwrap()
        .insert("alpha.bin".into(), bad);
    let (result, events) = run(home.path(), &files, &AtomicBool::new(false));
    assert!(result.unwrap_err().contains("checksum"));
    assert_eq!(events.last().map(|e| e.0), Some(VoiceInstallState::Failed));
    let dir = models_dir(home.path());
    assert!(!dir.join("alpha.bin").exists());
    assert!(!dir.join("alpha.bin.part").exists());
    assert!(!installed_files(home.path(), &files));
}

#[test]
fn resume_sends_range_and_completes() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    server
        .state
        .cut_once
        .lock()
        .unwrap()
        .push("alpha.bin".into());
    let (first, events) = run(home.path(), &files, &AtomicBool::new(false));
    assert!(first.is_err());
    assert_eq!(events.last().map(|e| e.0), Some(VoiceInstallState::Failed));
    let part = models_dir(home.path()).join("alpha.bin.part");
    let kept = std::fs::metadata(&part).unwrap().len();
    assert!(kept > 0 && kept < 700_000, "kept {kept}");

    let (second, _) = run(home.path(), &files, &AtomicBool::new(false));
    assert_eq!(second, Ok(()));
    assert_eq!(
        std::fs::read(models_dir(home.path()).join("alpha.bin")).unwrap(),
        test_body("alpha.bin")
    );
    let seen = server.state.seen.lock().unwrap();
    let ranges: Vec<_> = seen
        .iter()
        .filter(|s| s.path == "/cdn/alpha.bin")
        .map(|s| s.range.clone())
        .collect();
    assert_eq!(ranges, vec![None, Some(format!("bytes={kept}-"))]);
}

#[test]
fn cancel_keeps_part() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    let result = install_files(home.path(), &files, &cancel, &mut |state, done, total| {
        events.push((state, done, total));
        if state == VoiceInstallState::Downloading && done > 0 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(result.is_err());
    assert_eq!(
        events.last().map(|e| e.0),
        Some(VoiceInstallState::Cancelled)
    );
    let dir = models_dir(home.path());
    let kept = std::fs::metadata(dir.join("alpha.bin.part")).unwrap().len();
    assert!(kept > 0);
    assert!(!dir.join("alpha.bin").exists());
    assert!(!installed_files(home.path(), &files));
}

#[test]
fn a_cancel_during_a_read_writes_nothing_more() {
    let server = serve();
    let (release, held) = mpsc::channel();
    *server.state.stall.lock().unwrap() = Some(("alpha.bin".into(), held));
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let cancel = AtomicBool::new(false);
    let part = models_dir(home.path()).join("alpha.bin.part");
    let half = test_body("alpha.bin").len() as u64 / 2;
    let result = thread::scope(|scope| {
        let installing =
            scope.spawn(|| install_files(home.path(), &files, &cancel, &mut |_, _, _| {}));
        // The first half is on disk, and the download waits for the rest in a read.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) < half {
            assert!(std::time::Instant::now() < deadline, "the half never came");
            thread::sleep(std::time::Duration::from_millis(10));
        }
        cancel.store(true, Ordering::Relaxed);
        release.send(()).unwrap();
        installing.join().unwrap()
    });
    assert_eq!(result, Err("cancelled".to_string()));
    assert_eq!(
        std::fs::metadata(&part).unwrap().len(),
        half,
        "what the read brought after the cancel is not written"
    );
}

#[test]
fn installed_requires_every_file() {
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test("http://unused");
    assert!(!installed_files(home.path(), &files));
    let dir = models_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.bin"), test_body("alpha.bin")).unwrap();
    assert!(!installed_files(home.path(), &files));
    std::fs::write(dir.join("beta.bin"), b"short").unwrap();
    assert!(!installed_files(home.path(), &files), "wrong size");
    std::fs::write(dir.join("beta.bin"), test_body("beta.bin")).unwrap();
    assert!(installed_files(home.path(), &files));
}

#[test]
fn uninstall_removes_models_only() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let (result, _) = run(home.path(), &files, &AtomicBool::new(false));
    assert_eq!(result, Ok(()));
    let dir = models_dir(home.path());
    std::fs::write(dir.join("alpha.bin.part"), b"x").unwrap();
    std::fs::write(dir.join("other.gguf"), b"keep").unwrap();
    std::fs::write(home.path().join("settings.json"), b"{}").unwrap();
    uninstall_files(home.path(), &files).unwrap();
    assert!(!installed_files(home.path(), &files));
    assert!(!dir.join("alpha.bin.part").exists());
    assert!(dir.join("other.gguf").exists());
    assert!(home.path().join("settings.json").exists());
    // Removing again is not an error.
    uninstall_files(home.path(), &files).unwrap();
}

#[test]
fn obsolete_models_are_removed_and_nothing_else() {
    let home = tempfile::tempdir().unwrap();
    let dir = tiro_engine::manifest::models_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("old.gguf"), b"old").unwrap();
    std::fs::write(dir.join("old.gguf.part"), b"o").unwrap();
    std::fs::write(dir.join("current.gguf"), b"keep").unwrap();
    assert_eq!(
        remove_named(home.path(), &["old.gguf", "gone.gguf"]).unwrap(),
        2
    );
    assert!(!dir.join("old.gguf").exists());
    assert!(!dir.join("old.gguf.part").exists());
    assert!(dir.join("current.gguf").exists());
    // Nothing left to remove, and no models folder at all, are not errors.
    assert_eq!(remove_named(home.path(), &["old.gguf"]).unwrap(), 0);
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        tiro_engine::install::remove_obsolete(empty.path()).unwrap(),
        0
    );
}

#[test]
fn no_obsolete_name_is_a_current_file() {
    for part in [VoicePart::Speech, VoicePart::Polish] {
        for file in tiro_engine::manifest::files(part) {
            assert!(
                !tiro_engine::manifest::OBSOLETE.contains(&file.name),
                "{}",
                file.name
            );
        }
    }
}

#[test]
fn every_real_file_has_a_unique_name_and_a_hash() {
    let mut names = Vec::new();
    for part in [VoicePart::Speech, VoicePart::Polish] {
        for file in tiro_engine::manifest::files(part) {
            assert_eq!(file.sha256.len(), 64, "{}", file.name);
            // Models come from Hugging Face; a licence its repository lacks (Gemma 4's
            // Apache-2.0) comes from the licence's own publisher.
            assert!(
                file.url.starts_with("https://huggingface.co/")
                    || (file.name.ends_with(".LICENSE")
                        && file.url.starts_with("https://www.apache.org/licenses/")),
                "{}",
                file.name
            );
            names.push(file.name);
        }
    }
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn the_final_pass_model_is_parakeet_ultra_and_the_one_before_is_removed() {
    // Parakeet Ultra: Parakeet v3 trained further, with fewer words wrong in Spanish (4.6 %
    // against 5.5 % on 12 recordings; 4.9 % against 8.3 % in pieces). At Q5_K_M it is as
    // exact as at Q8_0, a fifth faster on a CPU and 190 MB smaller.
    use tiro_engine::manifest::{model_path, OBSOLETE};
    let home = std::path::Path::new("home");
    assert_eq!(
        model_path(home, VoicePart::Speech, "parakeet"),
        home.join("models").join("parakeet-ultra-Q5_K_M.gguf")
    );
    for old in [
        "parakeet-tdt-0.6b-v3-Q8_0.gguf",
        "parakeet-tdt-0.6b-v3.LICENSE",
        "parakeet-tdt-0.6b-v3.NOTICE",
    ] {
        assert!(OBSOLETE.contains(&old), "{old}");
    }
}

#[test]
fn the_polish_model_has_every_weight_at_four_bits_and_the_one_before_is_removed() {
    // Every weight at Q4_K, where Q4_K_M keeps some at Q6_K: 198 texts on four cores in
    // 294 and 285 s against 315 and 313 s, with 188 cases right against 189.
    use tiro_engine::manifest::{model_path, OBSOLETE};
    let home = std::path::Path::new("home");
    assert_eq!(
        model_path(home, VoicePart::Polish, "gemma"),
        home.join("models").join("gemma-4-E4B-it-Q4_K.gguf")
    );
    assert!(OBSOLETE.contains(&"gemma-4-E4B-it-Q4_K_M.gguf"));
}

#[test]
fn the_quality_part_holds_the_models_a_gpu_runs() {
    // Chosen by the owner of a discrete GPU: Cohere Transcribe for the final pass (about a
    // point fewer words wrong) and Gemma 4 12B for the polish (180 of 186 cases against 175).
    use tiro_engine::manifest::{files, model_path, QUALITY_DRAFT, QUALITY_MODEL};
    let names: Vec<&str> = files(VoicePart::Quality).iter().map(|f| f.name).collect();
    for name in ["cohere-transcribe-03-2026-Q4_K_M.gguf", QUALITY_MODEL, QUALITY_DRAFT] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    let home = std::path::Path::new("home");
    assert_eq!(
        model_path(home, VoicePart::Quality, "cohere"),
        home.join("models").join("cohere-transcribe-03-2026-Q4_K_M.gguf")
    );
    // No file of it is a file of another part.
    for other in [VoicePart::Speech, VoicePart::Polish] {
        assert!(files(other).iter().all(|f| !names.contains(&f.name)));
    }
}

#[test]
fn a_resumed_download_checks_the_bytes_already_on_disk() {
    let server = serve();
    let home = tempfile::tempdir().unwrap();
    let files = files_for_test(&server.base);
    let dir = models_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    // The bytes kept from before are wrong: the hash, made as the rest comes, includes them.
    let mut kept = test_body("alpha.bin")[..100_000].to_vec();
    kept[10] ^= 0xff;
    std::fs::write(dir.join("alpha.bin.part"), &kept).unwrap();
    let (result, _) = run(home.path(), &files, &AtomicBool::new(false));
    assert!(result.unwrap_err().contains("checksum"));
    assert!(!dir.join("alpha.bin.part").exists());
    // The next attempt starts over and gets the file.
    let (again, _) = run(home.path(), &files, &AtomicBool::new(false));
    assert_eq!(again, Ok(()));
    assert_eq!(std::fs::read(dir.join("alpha.bin")).unwrap(), test_body("alpha.bin"));
}
