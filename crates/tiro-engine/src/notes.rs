//! What changed in each version of Tiro, from the notes of its GitHub releases: kept by
//! `tiro-engine --update` in Tiro's home, so the app shows them without a network of its own.
//!
//! release-please writes the English notes (`### Features`, `### Bug Fixes`, `### Performance`,
//! one `*` line a change). `.github/workflows/release-notes-es.yml` adds the same changes in
//! Spanish under `## En español` (`### Funciones`, `### Correcciones`, `### Rendimiento`).

use crate::json::{quote, Json};
use std::path::{Path, PathBuf};

/// What kind of change, as the Conventional Commit types that publish a version say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Feature,
    Performance,
    Fix,
}

impl Kind {
    /// Its name in the file.
    fn name(self) -> &'static str {
        match self {
            Kind::Feature => "feature",
            Kind::Performance => "performance",
            Kind::Fix => "fix",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: Kind,
    pub text: String,
}

/// One published version and what it changed, in English and, when its notes carry it, in
/// Spanish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// `major.minor.patch`.
    pub version: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub en: Vec<Change>,
    pub es: Vec<Change>,
}

/// Where the notes are kept in Tiro's home.
pub fn file(home: &Path) -> PathBuf {
    home.join("releases.json")
}

/// The notes kept in `home`, newest first; none when there are none yet.
pub fn read(home: &Path) -> Vec<Release> {
    let changes = |j: &Json| -> Option<Vec<Change>> {
        let change = |c: &Json| {
            let kind = [Kind::Feature, Kind::Performance, Kind::Fix].into_iter().find(|k| Some(k.name()) == c.get("kind").text())?;
            Some(Change { kind, text: c.get("text").text()?.to_string() })
        };
        j.list().unwrap_or_default().iter().map(change).collect()
    };
    let release = |r: &Json| {
        let text = |key: &str| r.get(key).text().map(str::to_string);
        Some(Release { version: text("version")?, date: text("date")?, en: changes(r.get("en"))?, es: changes(r.get("es"))? })
    };
    std::fs::read_to_string(file(home))
        .ok()
        .and_then(|text| Json::parse(&text).ok())
        .and_then(|j| j.list()?.iter().map(release).collect())
        .unwrap_or_default()
}

/// Keeps `releases` in `home`, written whole or not at all.
pub fn write(home: &Path, releases: &[Release]) -> std::io::Result<()> {
    let mut json = String::new();
    for (i, r) in releases.iter().enumerate() {
        json.push_str(if i == 0 { "[{\"version\":" } else { ",{\"version\":" });
        quote(&mut json, &r.version);
        json.push_str(",\"date\":");
        quote(&mut json, &r.date);
        for (language, changes) in [("en", &r.en), ("es", &r.es)] {
            json.push_str(&format!(",\"{language}\":["));
            for (i, c) in changes.iter().enumerate() {
                json.push_str(&format!("{}{{\"kind\":\"{}\",\"text\":", if i == 0 { "" } else { "," }, c.kind.name()));
                quote(&mut json, &c.text);
                json.push('}');
            }
            json.push(']');
        }
        json.push('}');
    }
    json.push_str(if releases.is_empty() { "[]" } else { "]" });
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

    #[test]
    fn the_notes_kept_are_read_back_and_serde_s_too() {
        let home = tempfile::tempdir().unwrap();
        assert!(read(home.path()).is_empty());
        let hard = "él dijo \"hola\"\n\t\\ \u{1} \u{1F600}";
        let releases = vec![
            Release {
                version: "0.7.2".into(),
                date: "2026-12-04".into(),
                en: vec![Change { kind: Kind::Feature, text: hard.into() }, Change { kind: Kind::Fix, text: "b".into() }],
                es: vec![Change { kind: Kind::Performance, text: "c".into() }],
            },
            Release { version: "0.7.1".into(), date: String::new(), en: vec![], es: vec![] },
        ];
        for kept in [&releases[..], &[]] {
            write(home.path(), kept).unwrap();
            assert_eq!(read(home.path()), kept);
        }
        // As the versions before this one wrote it, with serde.
        write(home.path(), &releases).unwrap();
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(file(home.path())).unwrap()).unwrap();
        assert_eq!(
            written,
            serde_json::json!([
                {"version": "0.7.2", "date": "2026-12-04", "en": [{"kind": "feature", "text": hard}, {"kind": "fix", "text": "b"}], "es": [{"kind": "performance", "text": "c"}]},
                {"version": "0.7.1", "date": "", "en": [], "es": []},
            ])
        );
        std::fs::write(file(home.path()), serde_json::to_vec_pretty(&written).unwrap()).unwrap();
        assert_eq!(read(home.path()), releases);
        // A release without its lists has none; a file that is not the notes gives none.
        std::fs::write(file(home.path()), r#"[{"version":"1.0.0","date":"x"}]"#).unwrap();
        assert_eq!(read(home.path()), vec![Release { version: "1.0.0".into(), date: "x".into(), en: vec![], es: vec![] }]);
        std::fs::write(file(home.path()), r#"[{"version":1}]"#).unwrap();
        assert!(read(home.path()).is_empty());
    }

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
