//! The owner's choices, kept as `settings.json` in Tiro's home.

use crate::lang::Lang;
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

/// Which of the two looks the app wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// The system's.
    System,
    Light,
    Dark,
}

/// The keys that paste: most apps take the first, some terminals only the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteKeys {
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The global shortcut, as NSH writes keystrokes (`ctrl+alt+space`).
    pub shortcut: String,
    pub polish: Polish,
    /// The microphone by name; `None` is the system's default.
    pub device: Option<String>,
    /// Minutes the models stay loaded after a dictation.
    pub keep_warm_min: u32,
    /// Minutes the polish model (the largest, 3 to 7 GB) stays loaded after its last use; at
    /// most `keep_warm_min`.
    pub polish_keep_warm_min: u32,
    /// Load the models a little after Tiro opens, so that the first dictation does not wait
    /// for them; they go again after the keep-warm time when nobody dictates.
    pub prepare_on_open: bool,
    /// The first run (`ui::setup`) was finished.
    pub first_run_done: bool,
    /// Show the text for a confirmation before inserting it; off: insert it at once.
    pub confirm: bool,
    /// Holding the shortcut dictates until it is released; a short press still toggles.
    pub hold: bool,
    /// Seconds of silence after speech that end the dictation by themselves; 0 never.
    pub auto_stop_s: u32,
    /// A second shortcut (the first one with Shift, or Alt) that dictates without the polish.
    pub raw_shortcut: bool,
    /// A shortcut that pastes the last dictation again where the owner is now.
    pub paste_last: bool,
    /// Spoken keys: "pulsa enter" at the end, "punto y aparte", and whole-utterance orders
    /// ([`crate::voice`]).
    pub voice_keys: bool,
    /// Press Enter after every insertion.
    pub auto_submit: bool,
    pub paste_keys: PasteKeys,
    /// The owner's words, one per line: `Término` or `Término=como se oye|otra forma`.
    pub dictionary: String,
    /// Texts by a spoken trigger, one per line: `disparador => texto` (`\n` is a line break).
    pub snippets: String,
    /// Words the owner put right in the review, as (heard, written), offered for the
    /// dictionary.
    pub suggestions: Vec<(String, String)>,
    /// A short sound when a dictation starts and when it stops.
    pub sounds: bool,
    /// Mute the speakers while dictating.
    pub mute: bool,
    /// Days a dictation stays in the history; 0 keeps them all.
    pub keep_days: u32,
    /// A program of the owner's that every text goes through before it is shown: the text
    /// on its input, the text to use on its output.
    pub hook: String,
    /// What changes for one app, one per line: `Code: sin pulir, enter`.
    pub apps: String,
    /// A shortcut that changes by voice the text selected in the app in front.
    pub edit_shortcut: bool,
    /// Light or dark. The floating widget wears the other one, to stand out on both.
    pub look: Look,
    /// The text heard so far, up to three lines over the floating widget while dictating.
    pub live_text: bool,
    /// The quality level: larger models that run on a dedicated GPU, once downloaded.
    pub best_quality: bool,
    /// The language of the interface; what is dictated is in whichever the models hear.
    pub lang: Lang,
    /// Start as administrator (Windows), to write into windows opened as administrator
    /// ([`crate::elevate`]).
    pub elevated: bool,
    /// Look for a newer version of Tiro by itself, at GitHub ([`crate::update`]). Off, Tiro
    /// calls nobody unless the owner presses the button.
    pub auto_update: bool,
    /// Unix time in milliseconds before which the notice of a newer version is not shown
    /// again: the owner asked to be reminded later.
    pub remind_after: u64,
    /// The app the text goes to is a terminal: set by [`Settings::for_app`], never saved.
    #[serde(skip)]
    pub terminal: bool,
}

/// The paste keys of the terminals Tiro knows, by the program's name (`exe`, with or without
/// `.exe`) or, for the classic console of Windows, whose program is the shell in it, by its
/// window's class. `None` for every other app. Measured on Windows 11 for Alacritty, Windows
/// Terminal, the classic console and mintty; WezTerm by its documentation; the others are
/// names of macOS, where every app pastes with Cmd+V. The classic console's keys are those of
/// its prompt: [`crate::insert`] pastes into it through its own menu, since a program in it
/// takes none.
pub fn terminal_keys(exe: Option<&str>, class: Option<&str>) -> Option<PasteKeys> {
    if class == Some("ConsoleWindowClass") {
        return Some(PasteKeys::CtrlV);
    }
    let exe = exe?.trim().to_lowercase();
    match exe.trim_end_matches(".exe") {
        "windowsterminal" | "alacritty" | "wezterm-gui" | "wezterm" | "kitty" | "ghostty" | "warp"
        | "terminal" | "iterm2" => Some(PasteKeys::CtrlShiftV),
        "mintty" => Some(PasteKeys::ShiftInsert),
        _ => None,
    }
}

/// Caps Lock dictates (Windows): two taps, or held ([`crate::caps`]). `shortcut` is the
/// dictation's keys elsewhere.
pub const CAPS_LOCK: bool = cfg!(windows);

impl Settings {
    /// The keys that dictate, as [`crate::ui::widgets::key_label`] reads them.
    pub fn dictate_keys(&self) -> &str {
        if CAPS_LOCK { "capslock" } else { &self.shortcut }
    }

    /// The keys that dictate without the polish: Caps Lock with Shift, or [`Self::raw_keys`].
    pub fn raw_dictate_keys(&self) -> String {
        if CAPS_LOCK { "shift+capslock".into() } else { self.raw_keys() }
    }

    /// The shortcut that dictates without the polish: the main one with Shift (with Alt when
    /// it has Shift already).
    pub fn raw_keys(&self) -> String {
        let extra = if self.shortcut.split('+').any(|k| k == "shift") { "alt" } else { "shift" };
        match self.shortcut.rsplit_once('+') {
            Some((mods, key)) if !mods.split('+').any(|k| k == extra) => format!("{mods}+{extra}+{key}"),
            _ => String::new(),
        }
    }
}

impl Settings {
    /// These settings as they are for the app whose program is `exe` and whose window's
    /// class is `class`. A terminal Tiro knows ([`terminal_keys`]) brings its paste keys;
    /// then the app's line of `apps` names what differs (`sin pulir`, `limpio`,
    /// `con formato`, `enter`, `sin enter`, `revisar`, `sin revisar`, `terminal`,
    /// `sin terminal`, `ctrl+v`, `ctrl+shift+v`, `shift+insert`; in English `raw`, `clean`,
    /// `formatted`, `no enter`, `review`, `no review`, `no terminal`).
    pub fn for_app(&self, exe: Option<&str>, class: Option<&str>) -> Settings {
        let mut s = self.clone();
        if let Some(keys) = terminal_keys(exe, class) {
            s.terminal = true;
            s.paste_keys = keys;
        }
        let name = |n: &str| n.trim().to_lowercase().trim_end_matches(".exe").to_string();
        let Some(exe) = exe.map(name) else { return s };
        for (_, options) in self.apps.lines().filter_map(|l| l.split_once(':')).filter(|(app, _)| name(app) == exe) {
            for option in options.split(',') {
                match option.trim().to_lowercase().as_str() {
                    "sin pulir" | "raw" => s.polish = Polish::Off,
                    "limpio" | "clean" => s.polish = Polish::Clean,
                    "con formato" | "formato" | "formatted" => s.polish = Polish::Format,
                    "enter" => s.auto_submit = true,
                    "sin enter" | "no enter" => s.auto_submit = false,
                    "revisar" | "review" => s.confirm = true,
                    "sin revisar" | "no review" => s.confirm = false,
                    "terminal" => s.terminal = true,
                    "sin terminal" | "no terminal" => s.terminal = false,
                    "ctrl+v" => s.paste_keys = PasteKeys::CtrlV,
                    "ctrl+shift+v" => s.paste_keys = PasteKeys::CtrlShiftV,
                    "shift+insert" => s.paste_keys = PasteKeys::ShiftInsert,
                    _ => {}
                }
            }
        }
        s
    }
}

/// The shortcut that changes the selected text by voice.
pub const EDIT_KEYS: &str = if cfg!(target_os = "macos") {
    "ctrl+alt+cmd+e"
} else {
    "ctrl+alt+shift+e"
};

/// The shortcut that pastes the last dictation again.
pub const PASTE_LAST_KEYS: &str = if cfg!(target_os = "macos") {
    "ctrl+alt+cmd+v"
} else {
    "ctrl+alt+shift+v"
};

/// The default shortcut: one no common app uses. Its Alt is masked when it fires
/// ([`crate::insert::mask_menu_key`]).
pub const DEFAULT_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "ctrl+alt+cmd+space"
} else {
    "ctrl+alt+space"
};

/// The shortcuts offered to dictate with, the default first.
pub const SHORTCUTS: [&str; 3] = if cfg!(target_os = "macos") {
    ["ctrl+alt+cmd+space", "ctrl+alt+space", "ctrl+shift+space"]
} else {
    ["ctrl+alt+space", "ctrl+shift+space", "ctrl+shift+f12"]
};

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.into(),
            polish: Polish::Clean,
            device: None,
            keep_warm_min: 10,
            polish_keep_warm_min: 5,
            prepare_on_open: true,
            first_run_done: false,
            confirm: true,
            hold: true,
            auto_stop_s: 0,
            raw_shortcut: true,
            paste_last: true,
            voice_keys: true,
            auto_submit: false,
            paste_keys: PasteKeys::CtrlV,
            dictionary: String::new(),
            snippets: String::new(),
            suggestions: Vec::new(),
            sounds: false,
            mute: false,
            keep_days: 0,
            hook: String::new(),
            apps: String::new(),
            edit_shortcut: true,
            look: Look::System,
            live_text: true,
            best_quality: false,
            lang: Lang::system(),
            elevated: false,
            auto_update: true,
            remind_after: 0,
            terminal: false,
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
            .unwrap_or_default()
    }

    /// Writes them whole, through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::history::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}
