//! The project's own words: file names, package names, the owner's terms. Which of them the
//! model is shown for a given text is [`crate::improve::candidates`]'s choice, by sound.

use std::path::Path;
use std::process::Command;

/// The most terms a glossary keeps.
const MAX_TERMS: usize = 5_000;

/// The terms of one project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glossary {
    pub terms: Vec<String>,
}

/// Edit distance between two sequences (characters or words).
pub(crate) fn levenshtein<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diag + usize::from(x != y)).min(above + 1).min(row[j] + 1);
            diag = above;
        }
    }
    row[b.len()]
}

/// Builds the glossary of `project` from its tracked files, its manifests and `owner_terms`.
/// A project outside git yields no file names.
pub fn build(project: &Path, owner_terms: &[String]) -> Glossary {
    let mut terms: Vec<String> = owner_terms.to_vec();
    let files = tracked_files(project);
    for file in &files {
        if let Some(name) = manifest_name(project, file) {
            terms.push(name);
        }
    }
    for file in &files {
        if let Some(base) = file.rsplit('/').next() {
            terms.push(base.to_string());
        }
    }
    let mut seen = std::collections::HashSet::new();
    terms.retain(|t| !t.trim().is_empty() && seen.insert(t.to_lowercase()));
    terms.truncate(MAX_TERMS);
    Glossary { terms }
}

fn tracked_files(project: &Path) -> Vec<String> {
    let mut command = Command::new("git");
    command
        .args(["ls-files", "-z"])
        .current_dir(project)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match command.output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// The package name a manifest declares, by simple line scanning.
fn manifest_name(project: &Path, file: &str) -> Option<String> {
    let base = file.rsplit('/').next()?;
    if !matches!(base, "Cargo.toml" | "pubspec.yaml" | "package.json") {
        return None;
    }
    let text = std::fs::read_to_string(project.join(file)).ok()?;
    match base {
        "Cargo.toml" => cargo_name(&text),
        "pubspec.yaml" => text
            .lines()
            .find_map(|l| l.strip_prefix("name:"))
            .map(unquote),
        _ => serde_json::from_str::<serde_json::Value>(&text)
            .ok()?
            .get("name")?
            .as_str()
            .map(str::to_string),
    }
    .filter(|n| !n.is_empty())
}

fn cargo_name(text: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(rest) = line.strip_prefix("name") {
                if let Some(value) = rest.trim_start().strip_prefix('=') {
                    return Some(unquote(value));
                }
            }
        }
    }
    None
}

fn unquote(value: &str) -> String {
    let value = value.split(" #").next().unwrap_or(value).trim();
    value.trim_matches(|c| c == '"' || c == '\'').to_string()
}
