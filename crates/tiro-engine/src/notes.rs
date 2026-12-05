//! What changed in each version of Tiro, from the notes of its GitHub releases: kept by
//! `tiro-engine --update` in Tiro's home, so the app shows them without a network of its own.
//!
//! release-please writes the English notes (`### Features`, `### Bug Fixes`, `### Performance`,
//! one `*` line a change). `.github/workflows/release-notes-es.yml` adds the same changes in
//! Spanish under `## En español` (`### Funciones`, `### Correcciones`, `### Rendimiento`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What kind of change, as the Conventional Commit types that publish a version say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Feature,
    Performance,
    Fix,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub kind: Kind,
    pub text: String,
}

/// One published version and what it changed, in English and, when its notes carry it, in
/// Spanish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// `major.minor.patch`.
    pub version: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    #[serde(default)]
    pub en: Vec<Change>,
    #[serde(default)]
    pub es: Vec<Change>,
}

/// Where the notes are kept in Tiro's home.
pub fn file(home: &Path) -> PathBuf {
    home.join("releases.json")
}

/// The notes kept in `home`, newest first; none when there are none yet.
pub fn read(home: &Path) -> Vec<Release> {
    std::fs::read(file(home)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Keeps `releases` in `home`, written whole or not at all.
pub fn write(home: &Path, releases: &[Release]) -> std::io::Result<()> {
    let json = serde_json::to_vec(releases).map_err(std::io::Error::other)?;
    let part = home.join("releases.json.part");
    std::fs::write(&part, json)?;
    std::fs::rename(&part, file(home))
}

/// The heading that opens the Spanish notes.
pub const SPANISH: &str = "## En español";

/// The changes a release's `body` lists, in English and in Spanish.
pub fn parse(body: &str) -> (Vec<Change>, Vec<Change>) {
    let (mut en, mut es) = (Vec::new(), Vec::new());
    let (mut spanish, mut kind) = (false, None);
    for line in body.lines().map(str::trim) {
        if line.starts_with("## ") {
            spanish = line == SPANISH;
            kind = None;
        } else if let Some(heading) = line.strip_prefix("### ") {
            kind = match heading.trim() {
                "Features" | "Funciones" => Some(Kind::Feature),
                "Bug Fixes" | "Reverts" | "Correcciones" => Some(Kind::Fix),
                "Performance" | "Rendimiento" => Some(Kind::Performance),
                _ => None,
            };
        } else if let (Some(kind), Some(item)) = (kind, line.strip_prefix("* ").or_else(|| line.strip_prefix("- "))) {
            let text = clean(item);
            if !text.is_empty() {
                (if spanish { &mut es } else { &mut en }).push(Change { kind, text });
            }
        }
    }
    (en, es)
}

/// A change's line without its links to the pull request and the commit, without a bold
/// scope, and with a capital first letter.
fn clean(item: &str) -> String {
    let mut text = item.split(" ([").next().unwrap_or(item).trim();
    if let Some(rest) = text.strip_prefix("**").and_then(|t| t.split_once(":**")) {
        text = rest.1.trim();
    }
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The releases newer than `from` up to `to` (both `major.minor.patch`), newest first. With
/// `from` unknown, only `to` itself: not every version there ever was.
pub fn between<'a>(releases: &'a [Release], from: &str, to: &str) -> Vec<&'a Release> {
    let (from, to) = (key(from), key(to));
    releases
        .iter()
        .filter(|r| key(&r.version).is_some_and(|v| Some(v) <= to && from.map_or(Some(v) == to, |f| v > f)))
        .collect()
}

fn key(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "## [0.7.2](https://github.com/illien-dev/tiro/compare/v0.7.1...v0.7.2) (2026-12-04)\n\n\n### Features\n\n* review and correct the dictation from the keyboard ([#21](https://x)) ([bf93d24](https://y))\n* **widget:** a light round the pill ([#5](https://x))\n\n### Bug Fixes\n\n* open the dashboard on every start but the one at login ([#27](https://x)) ([38af3bf](https://y))\n\n## En español\n\n### Funciones\n\n* Revisa y corrige el dictado desde el teclado.\n\n### Correcciones\n\n* El panel se abre en cada arranque.\n";

    #[test]
    fn the_notes_give_each_change_in_both_languages() {
        let (en, es) = parse(BODY);
        assert_eq!(
            en,
            vec![
                Change { kind: Kind::Feature, text: "Review and correct the dictation from the keyboard".into() },
                Change { kind: Kind::Feature, text: "A light round the pill".into() },
                Change { kind: Kind::Fix, text: "Open the dashboard on every start but the one at login".into() },
            ]
        );
        assert_eq!(es[0], Change { kind: Kind::Feature, text: "Revisa y corrige el dictado desde el teclado.".into() });
        assert_eq!(es[1].kind, Kind::Fix);
    }

    #[test]
    fn notes_without_spanish_or_changes_say_so() {
        let (en, es) = parse("### Features\n\n* one thing\n");
        assert_eq!((en.len(), es.len()), (1, 0));
        assert_eq!(parse("### Documentation\n\n* a doc\n"), (vec![], vec![]));
    }

    #[test]
    fn the_releases_between_two_versions_are_the_newer_ones() {
        let r = |v: &str| Release { version: v.into(), date: String::new(), en: vec![], es: vec![] };
        let all = [r("0.10.0"), r("0.7.2"), r("0.7.1"), r("0.6.2")];
        let got: Vec<&str> = between(&all, "0.6.2", "0.7.2").iter().map(|r| r.version.as_str()).collect();
        assert_eq!(got, ["0.7.2", "0.7.1"]);
        let only: Vec<&str> = between(&all, "", "0.7.1").iter().map(|r| r.version.as_str()).collect();
        assert_eq!(only, ["0.7.1"], "no known start: the version reached alone");
    }

    #[test]
    fn the_notes_are_kept_and_read_back() {
        let home = std::env::temp_dir().join(format!("tiro-notes-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let kept = vec![Release { version: "0.7.2".into(), date: "2026-12-04".into(), en: parse(BODY).0, es: vec![] }];
        write(&home, &kept).unwrap();
        assert_eq!(read(&home), kept);
        let _ = std::fs::remove_dir_all(&home);
        assert!(read(&home).is_empty());
    }
}
