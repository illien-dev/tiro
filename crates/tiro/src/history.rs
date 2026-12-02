//! Every dictation, inserted or not, as one JSON object per line in `history.jsonl`. A few
//! thousand lines are read at start and searched in memory: no database to ship.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dictation {
    pub id: u64,
    /// Unix milliseconds when it started.
    pub at: u64,
    pub duration_ms: u64,
    /// The final pass, as heard.
    pub heard: String,
    /// The polished text, when there was one.
    pub polished: Option<String>,
    /// What was inserted or copied (the owner may have edited it).
    pub used: Option<String>,
    /// Inserted into an app.
    pub inserted: bool,
    /// Cancelled or discarded: kept for when that was a mistake.
    pub cancelled: bool,
    /// Its text could not be made and its audio was kept ([`crate::paths::audio`]) to try
    /// again.
    #[serde(default)]
    pub audio: bool,
}

impl Dictation {
    /// The text to show: what was used, else the polished, else what was heard.
    pub fn text(&self) -> &str {
        self.used
            .as_deref()
            .or(self.polished.as_deref())
            .unwrap_or(&self.heard)
    }
}

pub struct History {
    path: PathBuf,
    items: Vec<Dictation>,
}

impl History {
    /// The history at `path`; lines that cannot be read are skipped.
    pub fn open(path: &Path) -> History {
        let items = std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        History {
            path: path.to_path_buf(),
            items,
        }
    }

    pub fn next_id(&self) -> u64 {
        self.items.iter().map(|d| d.id).max().unwrap_or(0) + 1
    }

    /// Appends `d`: one line at the end, the file never rewritten.
    pub fn add(&mut self, d: Dictation) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(&d)?;
        line.push(b'\n');
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(&line)?;
        self.items.push(d);
        Ok(())
    }

    /// Changes entry `id` and rewrites the file.
    pub fn update(&mut self, id: u64, f: impl FnOnce(&mut Dictation)) -> std::io::Result<()> {
        let Some(d) = self.items.iter_mut().find(|d| d.id == id) else {
            return Ok(());
        };
        f(d);
        let mut out = Vec::new();
        for d in &self.items {
            out.extend(serde_json::to_vec(d)?);
            out.push(b'\n');
        }
        write_atomic(&self.path, &out)
    }

    /// Drops the dictations started before `before` (Unix milliseconds) and returns their
    /// ids; the file is rewritten only when some went.
    pub fn prune(&mut self, before: u64) -> Vec<u64> {
        let gone: Vec<u64> = self.items.iter().filter(|d| d.at < before).map(|d| d.id).collect();
        if let Some(&last) = gone.last() {
            // `remove` rewrites the file without every one of them.
            self.items.retain(|d| d.at >= before || d.id == last);
            let _ = self.remove(last);
        }
        gone
    }

    pub fn remove(&mut self, id: u64) -> std::io::Result<()> {
        self.items.retain(|d| d.id != id);
        let mut out = Vec::new();
        for d in &self.items {
            out.extend(serde_json::to_vec(d)?);
            out.push(b'\n');
        }
        write_atomic(&self.path, &out)
    }

    /// The newest first, those whose text holds `query` (any case), at most `limit`.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Dictation> {
        let q = query.trim().to_lowercase();
        self.items
            .iter()
            .rev()
            .filter(|d| q.is_empty() || d.text().to_lowercase().contains(&q) || d.heard.to_lowercase().contains(&q))
            .take(limit)
            .cloned()
            .collect()
    }
}

/// Writes `bytes` to `path` through a temporary file beside it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
