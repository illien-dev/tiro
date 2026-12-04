//! Every dictation, inserted or not, as one JSON object per line in `history.jsonl`. A few
//! thousand lines are read at start and searched in memory: no database to ship.
//!
//! The file is only appended to: a change to an entry adds the entry again (the last line of
//! an id is the one that counts) and a removal adds `{"id":N,"removed":true}`. It is written
//! whole again only when its lines no longer in use outnumber the entries, or after pruning:
//! a change no longer rewrites thousands of lines.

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
    /// Lines of the file no longer in use: older forms of an entry, removals.
    stale: usize,
}

/// A removal, as its line says it.
#[derive(Deserialize)]
struct Removed {
    id: u64,
    removed: bool,
}

/// Stale lines tolerated beyond the number of entries before the file is written again.
const STALE_SLACK: usize = 64;

impl History {
    /// The history at `path`; lines that cannot be read are skipped.
    pub fn open(path: &Path) -> History {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut items: Vec<Dictation> = Vec::new();
        // Where each id is in `items`: an entry keeps the place it was first written at.
        let mut at: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
        let mut stale = 0;
        for line in text.lines() {
            if line.contains("\"removed\":true") {
                if let Ok(Removed { id, removed: true }) = serde_json::from_str(line) {
                    if let Some(i) = at.remove(&id) {
                        items[i].id = u64::MAX;
                        stale += 1;
                    }
                    stale += 1;
                    continue;
                }
            }
            let Ok(d) = serde_json::from_str::<Dictation>(line) else {
                continue;
            };
            match at.get(&d.id) {
                Some(&i) => {
                    items[i] = d;
                    stale += 1;
                }
                None => {
                    at.insert(d.id, items.len());
                    items.push(d);
                }
            }
        }
        items.retain(|d| d.id != u64::MAX);
        let mut history = History {
            path: path.to_path_buf(),
            items,
            stale,
        };
        history.compact_if_stale();
        history
    }

    /// Writes the file again, one line per entry, when its stale lines outnumber them.
    fn compact_if_stale(&mut self) {
        if self.stale > self.items.len() + STALE_SLACK {
            let _ = self.rewrite();
        }
    }

    /// The file written again, one line per entry.
    fn rewrite(&mut self) -> std::io::Result<()> {
        let mut out = Vec::new();
        for d in &self.items {
            out.extend(serde_json::to_vec(d)?);
            out.push(b'\n');
        }
        write_atomic(&self.path, &out)?;
        self.stale = 0;
        Ok(())
    }

    /// `line` at the end of the file.
    fn append(&self, line: &[u8]) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(line)
    }

    pub fn next_id(&self) -> u64 {
        self.items.iter().map(|d| d.id).max().unwrap_or(0) + 1
    }

    /// Appends `d`: one line at the end, the file never rewritten.
    pub fn add(&mut self, d: Dictation) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(&d)?;
        line.push(b'\n');
        self.append(&line)?;
        self.items.push(d);
        Ok(())
    }

    /// Changes entry `id`: its new form is appended, the file is not written again.
    pub fn update(&mut self, id: u64, f: impl FnOnce(&mut Dictation)) -> std::io::Result<()> {
        let Some(d) = self.items.iter_mut().rev().find(|d| d.id == id) else {
            return Ok(());
        };
        f(d);
        let mut line = serde_json::to_vec(d)?;
        line.push(b'\n');
        self.append(&line)?;
        self.stale += 1;
        Ok(())
    }

    /// Drops the dictations started before `before` (Unix milliseconds) and returns their
    /// ids; the file is rewritten only when some went.
    pub fn prune(&mut self, before: u64) -> Vec<u64> {
        let gone: Vec<u64> = self.items.iter().filter(|d| d.at < before).map(|d| d.id).collect();
        if !gone.is_empty() {
            self.items.retain(|d| d.at >= before);
            let _ = self.rewrite();
        }
        gone
    }

    /// Removes entry `id`: a removal line is appended.
    pub fn remove(&mut self, id: u64) -> std::io::Result<()> {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        if self.items.len() == before {
            return Ok(());
        }
        self.append(format!("{{\"id\":{id},\"removed\":true}}\n").as_bytes())?;
        self.stale += 2;
        self.compact_if_stale();
        Ok(())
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
