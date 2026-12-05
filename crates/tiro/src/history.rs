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

/// The owner's day so far, as the dashboard opens on it: today's dictations and what they
/// add up to. A dictation counts when it was not dropped and gave a text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Day {
    /// Today's dictations, dropped ones too, the newest first.
    pub list: Vec<Dictation>,
    pub words: usize,
    /// Words a minute while speaking; 0 before a dictation of a second or more.
    pub wpm: u32,
    /// Days in a row with a dictation, up to today, or up to yesterday while today has none.
    pub streak: u32,
    /// Whether each of the last seven days had a dictation, today last.
    pub week: [bool; 7],
    /// Today's weekday, Monday 0.
    pub weekday: u8,
}

const DAY_MS: i64 = 86_400_000;

/// The local day of a Unix time in milliseconds, as days since 1970-01-01.
fn local_day(ms: u64, offset_ms: i64) -> i64 {
    (ms as i64 + offset_ms).div_euclid(DAY_MS)
}

/// `hh:mm` of a Unix time in milliseconds, `offset_ms` east of UTC.
pub fn clock(ms: u64, offset_ms: i64) -> String {
    let min = (ms as i64 + offset_ms).rem_euclid(DAY_MS) / 60_000;
    format!("{:02}:{:02}", min / 60, min % 60)
}

impl History {
    /// The day `now_ms` falls in, `offset_ms` east of UTC.
    pub fn day(&self, now_ms: u64, offset_ms: i64) -> Day {
        let today = local_day(now_ms, offset_ms);
        let mut days = std::collections::HashSet::new();
        let (mut words, mut spoke_ms) = (0, 0);
        let mut list = Vec::new();
        for d in self.items.iter().rev() {
            let day = local_day(d.at, offset_ms);
            let counts = !d.cancelled && !d.audio;
            if counts {
                days.insert(day);
            }
            if day == today {
                if counts {
                    words += d.text().split_whitespace().count();
                    spoke_ms += d.duration_ms;
                }
                list.push(d.clone());
            }
        }
        let mut streak = 0;
        let mut day = if days.contains(&today) { today } else { today - 1 };
        while days.contains(&day) {
            streak += 1;
            day -= 1;
        }
        Day {
            list,
            words,
            wpm: if spoke_ms >= 1000 { (words as u64 * 60_000 / spoke_ms) as u32 } else { 0 },
            streak,
            week: std::array::from_fn(|i| days.contains(&(today - 6 + i as i64))),
            // 1970-01-01 was a Thursday.
            weekday: (today + 3).rem_euclid(7) as u8,
        }
    }
}

/// How far the system's clock is east of UTC now, in milliseconds.
pub fn utc_offset_ms() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime([u16; 8]);
        #[repr(C)]
        struct TimeZone {
            bias: i32,
            standard_name: [u16; 32],
            standard_date: SystemTime,
            standard_bias: i32,
            daylight_name: [u16; 32],
            daylight_date: SystemTime,
            daylight_bias: i32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetTimeZoneInformation(info: *mut TimeZone) -> u32;
        }
        // SAFETY: the struct is the system's TIME_ZONE_INFORMATION, all integers, written
        // whole by the call.
        let mut tz: TimeZone = unsafe { std::mem::zeroed() };
        let extra = match unsafe { GetTimeZoneInformation(&mut tz) } {
            1 => tz.standard_bias,
            2 => tz.daylight_bias,
            _ => 0,
        };
        -((tz.bias + extra) as i64) * 60_000
    }
    #[cfg(target_os = "macos")]
    {
        #[repr(C)]
        struct Tm {
            fields: [i32; 9],
            gmtoff: i64,
            zone: *const std::ffi::c_char,
        }
        unsafe extern "C" {
            fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        // SAFETY: `struct tm` as macOS lays it out, filled whole by the call.
        let mut tm: Tm = unsafe { std::mem::zeroed() };
        if unsafe { localtime_r(&now, &mut tm) }.is_null() { 0 } else { tm.gmtoff * 1000 }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        0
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

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400_000;

    fn said(id: u64, at: u64, words: &str, secs: u64, cancelled: bool) -> Dictation {
        Dictation {
            id,
            at,
            duration_ms: secs * 1000,
            heard: words.into(),
            polished: None,
            used: None,
            inserted: !cancelled,
            cancelled,
            audio: false,
        }
    }

    fn history(items: Vec<Dictation>) -> History {
        History { path: PathBuf::new(), items, stale: 0 }
    }

    #[test]
    fn the_day_counts_only_todays_words() {
        // 2026-12-05 (a Saturday) at 12:00 UTC.
        let now = 20_792 * DAY + 12 * 3_600_000;
        let h = history(vec![
            said(1, now - DAY, "ayer uno dos", 10, false),
            said(2, now - 2 * 3_600_000, "uno dos tres cuatro", 2, false),
            said(3, now - 3_600_000, "esto se descartó", 3, true),
            said(4, now - 60_000, "cinco seis", 1, false),
        ]);
        let day = h.day(now, 0);
        assert_eq!(day.list.iter().map(|d| d.id).collect::<Vec<_>>(), vec![4, 3, 2]);
        assert_eq!(day.words, 6);
        // Six words in three seconds of speech.
        assert_eq!(day.wpm, 120);
        assert_eq!(day.streak, 2);
        assert_eq!(day.week, [false, false, false, false, false, true, true]);
        assert_eq!(day.weekday, 5);
    }

    #[test]
    fn the_local_offset_moves_the_day() {
        // 23:30 UTC is already the next day two hours east.
        let now = 20_792 * DAY + 23 * 3_600_000 + 30 * 60_000;
        let h = history(vec![said(1, now - 2 * 3_600_000, "hola", 1, false)]);
        assert_eq!(h.day(now, 0).list.len(), 1);
        assert!(h.day(now, 2 * 3_600_000).list.is_empty());
        assert_eq!(clock(now, 2 * 3_600_000), "01:30");
    }

    #[test]
    fn a_streak_waits_for_today() {
        let now = 20_792 * DAY + 9 * 3_600_000;
        let h = history(vec![
            said(1, now - 3 * DAY, "a", 1, false),
            said(2, now - 2 * DAY, "b", 1, false),
            said(3, now - DAY, "c", 1, false),
        ]);
        let day = h.day(now, 0);
        assert!(day.list.is_empty());
        assert_eq!(day.wpm, 0);
        assert_eq!(day.streak, 3);
    }
}
