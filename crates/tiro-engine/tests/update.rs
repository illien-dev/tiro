//! The look for a newer Tiro and the download of its installer, against a local HTTP server:
//! no network, no real home.

use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use tiro_engine::types::UpdateState;
use tiro_engine::update::{dir, run, Version};

const SUFFIX: &str = "-setup.exe";
const NAME: &str = "Tiro-0.4.0-setup.exe";

struct Server {
    base: String,
    /// The paths asked for, in order.
    seen: Arc<Mutex<Vec<String>>>,
}

/// Answers `/latest` with `status` and `latest`, and `/asset` with `body`.
fn serve(status: u16, latest: impl Fn(&str) -> String + Send + 'static, body: Vec<u8>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (shared, origin) = (seen.clone(), base.clone());
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let mut header = String::new();
            while reader.read_line(&mut header).unwrap_or(0) > 2 {
                header.clear();
            }
            shared.lock().unwrap().push(path.clone());
            let (code, payload) = match path.as_str() {
                "/latest" => (status, latest(&origin).into_bytes()),
                "/asset" => (200, body.clone()),
                _ => (404, Vec::new()),
            };
            let head = format!(
                "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&payload);
        }
    });
    Server { base, seen }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A release `tag` whose Windows installer is at `/asset`, with `digest`.
fn release(tag: &'static str, digest: String) -> impl Fn(&str) -> String + Send + 'static {
    move |base| {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://example.invalid/{tag}","assets":[{{"name":"{NAME}","browser_download_url":"{base}/asset","size":3,"digest":"sha256:{digest}"}}]}}"#
        )
    }
}

/// What a run said: its states, and the last step's path and message.
struct Said {
    states: Vec<UpdateState>,
    path: Option<PathBuf>,
    message: Option<String>,
}

fn update(home: &std::path::Path, server: &Server, download: bool) -> Said {
    let mut said = Said { states: Vec::new(), path: None, message: None };
    let current: Version = "0.3.0".parse().unwrap();
    run(home, &format!("{}/latest", server.base), current, SUFFIX, download, &mut |step| {
        said.states.push(step.state);
        said.path = step.path.map(|p| p.to_path_buf());
        said.message = step.message.map(str::to_string);
    });
    said
}

fn asked_for_the_asset(server: &Server) -> usize {
    server.seen.lock().unwrap().iter().filter(|p| *p == "/asset").count()
}

#[test]
fn a_look_tells_of_the_newer_version_and_downloads_nothing() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(200, release("v0.4.0", sha256(b"abc")), b"abc".to_vec());
    let said = update(home.path(), &server, false);
    assert_eq!(said.states, [UpdateState::Available]);
    assert_eq!(asked_for_the_asset(&server), 0);
    assert!(!dir(home.path()).exists());
}

#[test]
fn a_download_keeps_the_verified_installer_and_is_not_repeated() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(200, release("v0.4.0", sha256(b"abc")), b"abc".to_vec());
    // What an older update left is not kept.
    std::fs::create_dir_all(dir(home.path())).unwrap();
    std::fs::write(dir(home.path()).join("Tiro-0.3.5-setup.exe"), b"old").unwrap();

    let said = update(home.path(), &server, true);
    assert_eq!(said.states.last(), Some(&UpdateState::Ready));
    let path = said.path.unwrap();
    assert_eq!(path, dir(home.path()).join(NAME));
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
    let kept: Vec<_> = std::fs::read_dir(dir(home.path())).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(kept, [NAME], "only this version's installer stays");

    let again = update(home.path(), &server, true);
    assert_eq!(again.states, [UpdateState::Ready]);
    assert_eq!(asked_for_the_asset(&server), 1, "the installer on disk is whole: not asked for again");
}

#[test]
fn an_installer_that_does_not_match_its_checksum_is_deleted() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(200, release("v0.4.0", sha256(b"abc")), b"abd".to_vec());
    let said = update(home.path(), &server, true);
    assert_eq!(said.states.last(), Some(&UpdateState::Failed));
    assert!(said.message.unwrap().contains("checksum"));
    assert_eq!(std::fs::read_dir(dir(home.path())).unwrap().count(), 0);
}

#[test]
fn a_part_left_by_a_download_that_was_killed_is_not_the_installer() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(200, release("v0.4.0", sha256(b"abc")), b"abc".to_vec());
    std::fs::create_dir_all(dir(home.path())).unwrap();
    std::fs::write(dir(home.path()).join(format!("{NAME}.part")), b"a").unwrap();
    let said = update(home.path(), &server, true);
    assert_eq!(said.states.last(), Some(&UpdateState::Ready));
    assert_eq!(std::fs::read(said.path.unwrap()).unwrap(), b"abc");
    assert_eq!(asked_for_the_asset(&server), 1);
}

#[test]
fn the_running_version_is_current_and_an_old_installer_goes() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(200, release("v0.3.0", sha256(b"abc")), b"abc".to_vec());
    std::fs::create_dir_all(dir(home.path())).unwrap();
    std::fs::write(dir(home.path()).join("Tiro-0.3.0-setup.exe"), b"old").unwrap();
    let said = update(home.path(), &server, true);
    assert_eq!(said.states, [UpdateState::Current]);
    assert!(!dir(home.path()).exists());
}

#[test]
fn no_release_yet_is_current() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(404, |_| "{}".to_string(), Vec::new());
    assert_eq!(update(home.path(), &server, true).states, [UpdateState::Current]);
}

#[test]
fn githubs_limit_is_a_failure_that_says_so() {
    let home = tempfile::tempdir().unwrap();
    let server = serve(403, |_| "{}".to_string(), Vec::new());
    let said = update(home.path(), &server, true);
    assert_eq!(said.states, [UpdateState::Failed]);
    assert!(said.message.unwrap().contains("limit"));
}

#[test]
fn no_network_is_a_failure() {
    let home = tempfile::tempdir().unwrap();
    // A port nobody listens on.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let server = Server { base: format!("http://127.0.0.1:{port}"), seen: Arc::default() };
    assert_eq!(update(home.path(), &server, true).states, [UpdateState::Failed]);
}
