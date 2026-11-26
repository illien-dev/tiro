//! The owner's choices, kept as `settings.json` in Tiro's home.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// What is done to the final text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Polish {
    /// The text as it was heard.
    Off,
    /// Punctuation, fillers, self-corrections and misheard words fixed; prose kept.
    Clean,
    /// As `Clean`, and lists and paragraphs where the owner enumerated or changed topic.
    Format,
}

impl Polish {
    /// The engine's `polish` and `format` flags.
    pub fn flags(self) -> (bool, bool) {
        match self {
            Polish::Off => (false, false),
            Polish::Clean => (true, false),
            Polish::Format => (true, true),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The global shortcut, as NSH writes keystrokes (`ctrl+alt+space`).
    pub shortcut: String,
    pub polish: Polish,
    /// Show the words while they are said, above the bars.
    pub live_text: bool,
    /// The microphone by name; `None` is the system's default.
    pub device: Option<String>,
    /// Minutes the models stay loaded after a dictation.
    pub keep_warm_min: u32,
    /// The first-run question about starting with the system was answered.
    pub first_run_done: bool,
}

/// The default shortcut: one no common app uses. On Windows it holds no Alt: releasing Alt
/// moves the focus of the app in front (Notepad, browsers) to its menu bar, and the paste
/// is lost.
pub const DEFAULT_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "ctrl+alt+cmd+space"
} else {
    "ctrl+shift+space"
};

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.into(),
            polish: Polish::Clean,
            live_text: true,
            device: None,
            keep_warm_min: 10,
            first_run_done: false,
        }
    }
}

impl Settings {
    /// The settings at `path`; the defaults when it is missing or unreadable.
    pub fn load(path: &Path) -> Settings {
        std::fs::read(path)
            .ok()
            // A file saved by Windows tools may start with a byte order mark.
            .and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok())
            .map(|mut s: Settings| {
                if cfg!(windows) && s.shortcut.split('+').any(|k| k == "alt") {
                    s.shortcut = DEFAULT_SHORTCUT.into();
                }
                s
            })
            .unwrap_or_default()
    }

    /// Writes them whole, through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::history::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}
