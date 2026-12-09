//! New versions of Tiro itself, published as GitHub releases of its repository.
//!
//! There is no server of ours: one small request asks GitHub for the latest releases. The
//! newest is an update only when it is newer than the running version and carries this
//! system's installer with its SHA-256. The installer is downloaded into Tiro's home and
//! verified before it is kept; nothing here runs it. The notes of every release are kept there
//! too ([`crate::notes`]), for the app to show what changed.

use crate::json::Json;
use crate::types::UpdateState;
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// The latest releases, newest first. Drafts and pre-releases among them are passed over.
pub const RELEASES_URL: &str = "https://api.github.com/repos/illien-dev/tiro/releases?per_page=30";
/// An installer larger than this is not what we publish.
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const PROGRESS_STEP: u64 = 256 * 1024;

/// A version of Tiro: `major.minor.patch`, as its releases are tagged (`v0.3.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// The version of this build.
    pub fn running() -> Version {
        // To try an update by hand against the real releases.
        #[cfg(feature = "testing")]
        if let Some(v) = std::env::var("TIRO_TEST_VERSION").ok().and_then(|v| v.parse().ok()) {
            return v;
        }
        env!("CARGO_PKG_VERSION").parse().expect("the package version is major.minor.patch")
    }
}

impl FromStr for Version {
    type Err = String;

    /// Takes `1.2.3` or `v1.2.3`. A pre-release (`1.2.3-rc.1`) or anything else is refused.
    fn from_str(s: &str) -> Result<Self, String> {
        let bad = || format!("not a version: {s:?}");
        let text = s.trim();
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || -> Result<u64, String> {
            let part = parts.next().ok_or_else(bad)?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            part.parse().map_err(|_| bad())
        };
        let version = Version { major: next()?, minor: next()?, patch: next()? };
        if parts.next().is_some() {
            return Err(bad());
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A newer release that can be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    /// File name of the installer.
    pub name: String,
    pub url: String,
    /// SHA-256 of the installer, lowercase hexadecimal.
    pub sha256: String,
    pub size: u64,
    /// The release's page, with its notes.
    pub page: String,
}

struct RawAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
}

struct RawRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<RawAsset>,
    body: Option<String>,
    published_at: Option<String>,
}

impl RawRelease {
    /// A release as GitHub's API writes one: its tag, and each asset's name and address, must
    /// be there.
    fn read(j: &Json) -> Option<RawRelease> {
        let text = |j: &Json, key: &str| j.get(key).text().map(str::to_string);
        let asset = |a: &Json| {
            Some(RawAsset {
                name: text(a, "name")?,
                browser_download_url: text(a, "browser_download_url")?,
                digest: text(a, "digest"),
                size: a.get("size").u64().unwrap_or_default(),
            })
        };
        Some(RawRelease {
            tag_name: text(j, "tag_name")?,
            html_url: text(j, "html_url").unwrap_or_default(),
            draft: j.get("draft").bool().unwrap_or_default(),
            prerelease: j.get("prerelease").bool().unwrap_or_default(),
            assets: j.get("assets").list().unwrap_or_default().iter().map(asset).collect::<Option<_>>()?,
            body: text(j, "body"),
            published_at: text(j, "published_at"),
        })
    }

    /// Its version, when it is a published one.
    fn version(&self) -> Option<Version> {
        (!self.draft && !self.prerelease).then(|| self.tag_name.parse().ok()).flatten()
    }
}

/// GitHub's answer: the list of releases, or one release.
fn releases_in(json: &str) -> Result<Vec<RawRelease>, String> {
    let not = |why: &str| format!("GitHub's answer is not a release: {why}");
    let j = Json::parse(json).map_err(|e| not(&e))?;
    match j.list() {
        Some(list) => list.iter().map(RawRelease::read).collect(),
        None => RawRelease::read(&j).map(|r| vec![r]),
    }
    .ok_or_else(|| not("it lacks a tag or an asset's name"))
}

/// The notes of the published releases in GitHub's answer, newest first.
pub fn notes_in(json: &str) -> Result<Vec<crate::notes::Release>, String> {
    let mut found: Vec<(Version, crate::notes::Release)> = releases_in(json)?
        .into_iter()
        .filter_map(|r| {
            let version = r.version()?;
            let (en, es) = crate::notes::parse(r.body.as_deref().unwrap_or_default());
            let date = r.published_at.as_deref().unwrap_or_default().chars().take(10).collect();
            Some((version, crate::notes::Release { version: version.to_string(), date, en, es }))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(found.into_iter().map(|(_, r)| r).collect())
}

/// How the name of this system's installer ends: `Tiro-<version>-setup.exe` on Windows, the
/// zip of `Tiro.app` on macOS.
pub fn suffix() -> &'static str {
    if cfg!(windows) { "-setup.exe" } else { "-macos.zip" }
}

/// A file name that is safe to write in our folder as it is.
fn plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// What the newest published release in GitHub's answer (a list, or one release) offers a
/// build of `current`: `None` when it is not newer, or brings no installer whose name ends
/// in `suffix`.
pub fn offer_in(json: &str, current: Version, suffix: &str) -> Result<Option<Offer>, String> {
    let Some((version, release)) =
        releases_in(json)?.into_iter().filter_map(|r| Some((r.version()?, r))).max_by_key(|(v, _)| *v)
    else {
        return Ok(None);
    };
    if version <= current {
        return Ok(None);
    }
    let Some(asset) = release.assets.into_iter().find(|a| a.name.ends_with(suffix)) else {
        return Ok(None);
    };
    if !plain_file_name(&asset.name) {
        return Err(format!("unexpected installer name: {:?}", asset.name));
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{} has no SHA-256 to verify it with", asset.name))?;
    Ok(Some(Offer {
        version,
        name: asset.name,
        url: asset.browser_download_url,
        sha256,
        size: asset.size,
        page: release.html_url,
    }))
}

/// Where a downloaded installer is kept: `<home>/updates`.
pub fn dir(home: &Path) -> PathBuf {
    home.join("updates")
}

/// One step of [`run`].
pub struct Report<'a> {
    pub state: UpdateState,
    pub offer: Option<&'a Offer>,
    /// Bytes downloaded so far.
    pub done: u64,
    /// With `Ready`: what to install.
    pub path: Option<&'a Path>,
    /// With `Failed`: why.
    pub message: Option<&'a str>,
}

/// Looks at `url` for a release newer than `current` and, with `download`, brings its
/// installer into `home` and verifies it. Says where it stands through `report`, and ends
/// with `Current`, `Available` (without `download`), `Ready` or `Failed`.
pub fn run(
    home: &Path,
    url: &str,
    current: Version,
    suffix: &str,
    download: bool,
    report: &mut dyn FnMut(Report),
) {
    let mut tell = |state, offer: Option<&Offer>, path: Option<&Path>, message: Option<&str>| {
        report(Report { state, offer, done: offer.map_or(0, |o| o.size), path, message })
    };
    let offer = match look(home, url, current, suffix) {
        Ok(Some(offer)) => offer,
        Ok(None) => {
            // Nothing newer: an installer kept from before is this version's, or older.
            let _ = fs::remove_dir_all(dir(home));
            return tell(UpdateState::Current, None, None, None);
        }
        Err(message) => return tell(UpdateState::Failed, None, None, Some(&message)),
    };
    if !download {
        return tell(UpdateState::Available, Some(&offer), None, None);
    }
    match fetch(home, &offer, report) {
        Ok(path) => report(Report {
            state: UpdateState::Ready,
            offer: Some(&offer),
            done: offer.size,
            path: Some(&path),
            message: None,
        }),
        Err(message) => report(Report {
            state: UpdateState::Failed,
            offer: Some(&offer),
            done: 0,
            path: None,
            message: Some(&message),
        }),
    }
}

/// Asks `url` for the releases, keeps their notes in `home` and says what they offer.
fn look(home: &Path, url: &str, current: Version, suffix: &str) -> Result<Option<Offer>, String> {
    let response = crate::http::Request::remote(url)
        .header("Accept", "application/vnd.github+json")
        .get()
        .map_err(|e| format!("cannot reach GitHub: {e}"))?;
    let status = response.status;
    let mut body = String::new();
    response
        .take(4 * 1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|e| format!("cannot read GitHub's answer: {e}"))?;
    match status {
        200 => {
            // The notes are a help: a failure to keep them does not stop the update.
            if let Ok(notes) = notes_in(&body) {
                let _ = crate::notes::write(home, &notes);
            }
            offer_in(&body, current, suffix)
        }
        // No release published yet.
        404 => Ok(None),
        403 | 429 => Err("GitHub's limit of requests was reached; try later".into()),
        _ => Err(format!("GitHub answered {status}")),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `file` is there and whole.
fn verified(file: &Path, sha256: &str) -> bool {
    use std::io::Read;
    let Ok(mut file) = File::open(file) else { return false };
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    hex(&hasher.finalize()) == sha256
}

/// Brings the installer of `offer` into `dir(home)`, unless it is there and whole, and
/// leaves nothing else in that folder. Returns what to install.
fn fetch(home: &Path, offer: &Offer, report: &mut dyn FnMut(Report)) -> Result<PathBuf, String> {
    let dir = dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let file = dir.join(&offer.name);
    if !verified(&file, &offer.sha256) {
        let part = dir.join(format!("{}.part", offer.name));
        let saved = save(offer, &part, report).and_then(|()| {
            fs::rename(&part, &file).map_err(|e| format!("cannot keep {}: {e}", offer.name))
        });
        if let Err(message) = saved {
            let _ = fs::remove_file(&part);
            return Err(message);
        }
    }
    let unpacked = format!("{}.d", offer.name);
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name != offer.name.as_str() && name != unpacked.as_str() {
            let path = entry.path();
            let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        }
    }
    ready(&file, &dir.join(unpacked))
}

/// Downloads the installer of `offer` to `part`, and fails unless its SHA-256 is the
/// published one.
fn save(offer: &Offer, part: &Path, report: &mut dyn FnMut(Report)) -> Result<(), String> {
    let cut = |e: std::io::Error| format!("the download of {} did not end: {e}", offer.name);
    let mut body = crate::http::Request::remote(&offer.url)
        // A compressed body would not be the file whose hash was published.
        .header("Accept-Encoding", "identity")
        .get()
        .map_err(|e| format!("cannot download {}: {e}", offer.name))?;
    let status = body.status;
    if status != 200 {
        return Err(format!("cannot download {}: HTTP {status}", offer.name));
    }
    let mut out = File::create(part).map_err(|e| format!("cannot write {}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut written, mut reported) = (0u64, 0u64);
    loop {
        let read = match body.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(cut(e)),
        };
        written += read as u64;
        if written > MAX_BYTES {
            return Err(format!("{} is larger than an installer of Tiro", offer.name));
        }
        hasher.update(&buf[..read]);
        out.write_all(&buf[..read]).map_err(cut)?;
        if written - reported >= PROGRESS_STEP {
            reported = written;
            report(Report {
                state: UpdateState::Downloading,
                offer: Some(offer),
                done: written,
                path: None,
                message: None,
            });
        }
    }
    out.sync_all().map_err(cut)?;
    if hex(&hasher.finalize()) != offer.sha256 {
        return Err(format!("{} does not match its checksum; it was deleted", offer.name));
    }
    Ok(())
}

/// What to install from the verified `file`: the installer itself on Windows.
#[cfg(not(target_os = "macos"))]
fn ready(file: &Path, _unpacked: &Path) -> Result<PathBuf, String> {
    Ok(file.to_path_buf())
}

/// What to install from the verified `file`: the `Tiro.app` in the zip, unpacked beside it
/// so that a restart is only a swap.
#[cfg(target_os = "macos")]
fn ready(file: &Path, unpacked: &Path) -> Result<PathBuf, String> {
    let app = unpacked.join("Tiro.app");
    if !app.join("Contents/MacOS/Tiro").is_file() {
        let _ = fs::remove_dir_all(unpacked);
        // `ditto` keeps what `Tiro.app` needs to stay signed (links, attributes).
        let done = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(file)
            .arg(unpacked)
            .status()
            .map_err(|e| format!("cannot unpack {}: {e}", file.display()))?;
        if !done.success() || !app.join("Contents/MacOS/Tiro").is_file() {
            let _ = fs::remove_dir_all(unpacked);
            return Err(format!("{} does not hold Tiro.app", file.display()));
        }
    }
    Ok(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        text.parse().unwrap()
    }

    const DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn release(tag: &str, assets: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/illien-dev/tiro/releases/tag/{tag}","draft":false,"prerelease":false,"assets":[{assets}]}}"#
        )
    }

    fn asset(name: &str, digest: &str) -> String {
        format!(
            r#"{{"name":"{name}","browser_download_url":"https://example.invalid/{name}","size":3,"digest":"{digest}"}}"#
        )
    }

    fn both(version: &str) -> String {
        let digest = format!("sha256:{DIGEST}");
        [
            asset(&format!("Tiro-{version}-macos.dmg"), &digest),
            asset(&format!("Tiro-{version}-macos.zip"), &digest),
            asset(&format!("Tiro-{version}-setup.exe"), &digest),
            asset(&format!("Tiro-{version}.zip"), &digest),
        ]
        .join(",")
    }

    #[test]
    fn versions_parse_and_order_as_numbers() {
        assert_eq!(v("v0.10.2"), Version { major: 0, minor: 10, patch: 2 });
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v(" 1.2.3 ").to_string(), "1.2.3");
        for bad in ["", "1.2", "1.2.3.4", "1.2.3-rc.1", "v", "1..3", "a.b.c", "+1.2.3"] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
        Version::running();
    }

    #[test]
    fn a_newer_release_offers_the_installer_of_each_system() {
        let json = release("v0.4.0", &both("0.4.0"));
        let windows = offer_in(&json, v("0.3.0"), "-setup.exe").unwrap().unwrap();
        assert_eq!(windows.version, v("0.4.0"));
        assert_eq!(windows.name, "Tiro-0.4.0-setup.exe");
        assert_eq!(windows.sha256, DIGEST);
        assert!(windows.page.ends_with("/v0.4.0"));
        let mac = offer_in(&json, v("0.3.0"), "-macos.zip").unwrap().unwrap();
        assert_eq!(mac.name, "Tiro-0.4.0-macos.zip");
    }

    #[test]
    fn the_same_or_an_older_release_is_not_an_update() {
        let json = release("v0.3.0", &both("0.3.0"));
        assert_eq!(offer_in(&json, v("0.3.0"), "-setup.exe").unwrap(), None);
        assert_eq!(offer_in(&json, v("0.4.1"), "-setup.exe").unwrap(), None);
    }

    #[test]
    fn a_release_without_this_systems_installer_is_not_an_update() {
        let zip = asset("Tiro-0.4.0.zip", &format!("sha256:{DIGEST}"));
        assert_eq!(offer_in(&release("v0.4.0", &zip), v("0.3.0"), "-setup.exe").unwrap(), None);
    }

    #[test]
    fn drafts_pre_releases_and_odd_tags_are_ignored() {
        let assets = both("0.4.0");
        let pre = release("v0.4.0", &assets).replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert_eq!(offer_in(&pre, v("0.3.0"), "-setup.exe").unwrap(), None);
        let draft = release("v0.4.0", &assets).replace(r#""draft":false"#, r#""draft":true"#);
        assert_eq!(offer_in(&draft, v("0.3.0"), "-setup.exe").unwrap(), None);
        assert_eq!(offer_in(&release("nightly", &assets), v("0.3.0"), "-setup.exe").unwrap(), None);
    }

    #[test]
    fn an_installer_without_a_digest_is_refused() {
        for digest in ["", "md5:abc", "sha256:xyz"] {
            let json = release("v0.4.0", &asset("Tiro-0.4.0-setup.exe", digest));
            assert!(offer_in(&json, v("0.3.0"), "-setup.exe").is_err(), "{digest}");
        }
    }

    #[test]
    fn an_installer_name_with_a_path_is_refused() {
        let json = release("v0.4.0", &asset("..\\\\evil-setup.exe", &format!("sha256:{DIGEST}")));
        assert!(offer_in(&json, v("0.3.0"), "-setup.exe").is_err());
    }

    #[test]
    fn the_newest_published_release_of_a_list_is_the_offer() {
        let pre = release("v0.6.0", &both("0.6.0")).replace(r#""prerelease":false"#, r#""prerelease":true"#);
        let list = format!("[{},{},{}]", release("v0.4.0", &both("0.4.0")), pre, release("v0.5.0", &both("0.5.0")));
        assert_eq!(offer_in(&list, v("0.3.0"), "-setup.exe").unwrap().unwrap().version, v("0.5.0"));
        assert_eq!(offer_in("[]", v("0.3.0"), "-setup.exe").unwrap(), None);
    }

    #[test]
    fn the_notes_of_a_list_are_its_published_releases_newest_first() {
        let with = |tag: &str, body: &str| {
            release(tag, "[]").replace(r#""assets":[[]]"#, &format!(r#""assets":[],"body":{body:?},"published_at":"2026-12-04T10:00:00Z""#))
        };
        let draft = release("v0.6.0", "").replace(r#""draft":false"#, r#""draft":true"#);
        let list = format!("[{},{},{}]", with("v0.4.0", "### Features\n\n* four"), draft, with("v0.5.0", "### Bug Fixes\n\n* five"));
        let notes = notes_in(&list).unwrap();
        assert_eq!(notes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), ["0.5.0", "0.4.0"]);
        assert_eq!(notes[0].date, "2026-12-04");
        assert_eq!(notes[1].en[0].text, "Four");
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(offer_in("{not json", v("0.3.0"), "-setup.exe").is_err());
    }
}
