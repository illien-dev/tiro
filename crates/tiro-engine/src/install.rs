//! Downloads the models of a part: resumable, verified by SHA-256, renamed into place only
//! when whole.

use crate::manifest::{self, ModelFile};
use crate::types::{VoiceInstallState, VoicePart};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const CHUNK: usize = 1024 * 1024;
const PROGRESS_STEP: u64 = 256 * 1024;

type Progress<'a> = &'a mut dyn FnMut(VoiceInstallState, u64, u64);

/// How a run ended when it did not fail.
enum Outcome {
    Done,
    Cancelled,
}

/// Installs a part. The terminal state (`Installed`, `Cancelled` or `Failed`) is also given
/// to `progress`, with the bytes done and the total; `Err` carries the reason for a failure
/// and `"cancelled"` for a cancel, which keeps the `.part` file for the next try.
pub fn install(
    home: &Path,
    part: VoicePart,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<(), String> {
    install_files(home, &manifest::resolve(part), cancel, progress)
}

/// [`install`] for an explicit list of files.
pub fn install_files(
    home: &Path,
    files: &[ModelFile],
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<(), String> {
    let total: u64 = files.iter().map(|file| file.size).sum();
    let mut done = 0u64;
    match run(home, files, total, &mut done, cancel, progress) {
        Ok(Outcome::Done) => {
            progress(VoiceInstallState::Installed, total, total);
            Ok(())
        }
        Ok(Outcome::Cancelled) => {
            progress(VoiceInstallState::Cancelled, done, total);
            Err("cancelled".to_string())
        }
        Err(message) => {
            progress(VoiceInstallState::Failed, done, total);
            Err(message)
        }
    }
}

fn run(
    home: &Path,
    files: &[ModelFile],
    total: u64,
    done: &mut u64,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Outcome, String> {
    let dir = manifest::models_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let agent = agent();
    for file in files {
        let dest = dir.join(file.name);
        if fs::metadata(&dest).is_ok_and(|meta| meta.len() == file.size) {
            *done += file.size;
            continue;
        }
        if let Outcome::Cancelled = fetch(&agent, file, &dest, total, done, cancel, progress)? {
            return Ok(Outcome::Cancelled);
        }
    }
    Ok(Outcome::Done)
}

pub(crate) fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("argoz/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        // The status is read here: a 416, or a 200 to a Range request, is handled, not an error.
        .http_status_as_error(false)
        // Hugging Face answers with a redirect to its CDN.
        .max_redirects(10)
        .build()
        .into()
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Opens `part` to write after its first `have` bytes, with room for `size` reserved on the
/// disk ([`crate::system::reserve`]); `have` 0 makes it empty.
fn open_part(part: &Path, have: u64, size: u64) -> io::Result<File> {
    let mut out = OpenOptions::new().write(true).create(true).truncate(have == 0).open(part)?;
    crate::system::reserve(&out, size);
    out.seek(SeekFrom::Start(have))?;
    Ok(out)
}

/// The SHA-256 of the first `have` bytes of `part`, to go on with: the hash of a resumed
/// download is made as it comes, like the rest. `None` when cancelled on the way.
fn hash_prefix(part: &Path, have: u64, cancel: &AtomicBool) -> io::Result<Option<Sha256>> {
    let mut hasher = Sha256::new();
    if have == 0 {
        return Ok(Some(hasher));
    }
    let mut file = File::open(part)?.take(have);
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let read = file.read(&mut buf)?;
        if read == 0 {
            return Ok(Some(hasher));
        }
        hasher.update(&buf[..read]);
    }
}

fn fetch(
    agent: &ureq::Agent,
    file: &ModelFile,
    dest: &Path,
    total: u64,
    done: &mut u64,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Outcome, String> {
    let part = part_path(dest);
    let base = *done;
    let mut have = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
    if have > file.size {
        let _ = fs::remove_file(&part);
        have = 0;
    }
    let cannot_read = |e: io::Error| format!("cannot read {}: {e}", part.display());
    let Some(mut hasher) = hash_prefix(&part, have, cancel).map_err(cannot_read)? else {
        *done = base + have;
        return Ok(Outcome::Cancelled);
    };
    if have < file.size {
        if let Outcome::Cancelled = single(agent, file, &part, have, &mut hasher, base, total, done, cancel, progress)? {
            return Ok(Outcome::Cancelled);
        }
        progress(VoiceInstallState::Downloading, base + file.size, total);
    }
    *done = base + file.size;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    // The hash was made as the bytes came: verifying reads nothing back from the disk.
    progress(VoiceInstallState::Verifying, *done, total);
    if hex(&hasher.finalize()) != file.sha256 {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "{} does not match its checksum; it was deleted",
            file.name
        ));
    }
    fs::rename(&part, dest).map_err(|e| format!("cannot move {} into place: {e}", file.name))?;
    Ok(Outcome::Done)
}

/// The rest of `file` from `have` on one connection, written and hashed as it comes.
#[allow(clippy::too_many_arguments)]
fn single(
    agent: &ureq::Agent,
    file: &ModelFile,
    part: &Path,
    mut have: u64,
    hasher: &mut Sha256,
    base: u64,
    total: u64,
    done: &mut u64,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Outcome, String> {
    let mut request = agent
        .get(file.url)
        // A compressed body would make the byte offsets and the size check meaningless.
        .header("Accept-Encoding", "identity");
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request
        .call()
        .map_err(|e| format!("cannot download {}: {e}", file.name))?;
    let status = response.status().as_u16();
    match status {
        206 if have > 0 => {}
        200 => {
            // The whole body: no Range was sent, or the server ignored it.
            have = 0;
            *hasher = Sha256::new();
        }
        _ => {
            if status == 416 {
                let _ = fs::remove_file(part);
            }
            return Err(format!("cannot download {}: HTTP {status}", file.name));
        }
    }
    let cannot_write = |e: io::Error| format!("cannot write {}: {e}", part.display());
    let mut out = open_part(part, have, file.size).map_err(cannot_write)?;
    let mut body = response.into_body().into_reader();
    let mut buf = vec![0u8; CHUNK];
    let mut written = have;
    let mut reported = written;
    progress(VoiceInstallState::Downloading, base + written, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = out.flush();
            *done = base + written;
            return Ok(Outcome::Cancelled);
        }
        if written >= file.size {
            break;
        }
        let read = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                *done = base + written;
                return Err(format!("download of {} was cut: {e}", file.name));
            }
        };
        // A read can block for long: a cancel that came meanwhile writes nothing more.
        if cancel.load(Ordering::Relaxed) {
            let _ = out.flush();
            *done = base + written;
            return Ok(Outcome::Cancelled);
        }
        // Never past the declared size: a longer body is not the file.
        let read = read.min((file.size - written) as usize);
        out.write_all(&buf[..read]).map_err(cannot_write)?;
        hasher.update(&buf[..read]);
        written += read as u64;
        if written - reported >= PROGRESS_STEP {
            reported = written;
            progress(VoiceInstallState::Downloading, base + written, total);
        }
    }
    out.flush().map_err(cannot_write)?;
    drop(out);
    *done = base + written;
    if written != file.size {
        return Err(format!(
            "download of {} ended at {written} of {} bytes; trying again resumes",
            file.name, file.size
        ));
    }
    Ok(Outcome::Done)
}

/// Removes the part's model files and unfinished downloads; nothing else in the directory.
pub fn uninstall(home: &Path, part: VoicePart) -> io::Result<()> {
    uninstall_files(home, &manifest::resolve(part))
}

/// Removes the files of models an earlier version downloaded and this one no longer uses
/// ([`manifest::OBSOLETE`]), with their unfinished downloads. Returns how many it removed.
pub fn remove_obsolete(home: &Path) -> io::Result<usize> {
    remove_named(home, manifest::OBSOLETE)
}

/// [`remove_obsolete`] for an explicit list of names.
pub fn remove_named(home: &Path, names: &[&str]) -> io::Result<usize> {
    let dir = manifest::models_dir(home);
    let mut removed = 0;
    for name in names {
        let dest = dir.join(name);
        for path in [part_path(&dest), dest] {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(removed)
}

/// [`uninstall`] for an explicit list of files.
pub fn uninstall_files(home: &Path, files: &[ModelFile]) -> io::Result<()> {
    let dir = manifest::models_dir(home);
    for file in files {
        let dest = dir.join(file.name);
        for path in [part_path(&dest), dest] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}
