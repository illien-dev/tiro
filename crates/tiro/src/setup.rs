//! The first run: its steps, what the choices made in them download, and how sizes and
//! times are said. The window is `ui::setup`.

use crate::lang::{tr, trf};
use crate::app::Download;
use crate::settings::{Polish, SHORTCUTS};
use tiro_engine::manifest;
use tiro_engine::types::VoicePart;

/// The steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Language,
    Welcome,
    Microphone,
    Shortcut,
    Text,
    Models,
    Download,
    Ready,
}

impl Step {
    pub const ALL: [Step; 8] = [
        Step::Language,
        Step::Welcome,
        Step::Microphone,
        Step::Shortcut,
        Step::Text,
        Step::Models,
        Step::Download,
        Step::Ready,
    ];

    /// Its place, from 1.
    pub fn number(self) -> usize {
        self as usize + 1
    }

    pub fn name(self) -> &'static str {
        [tr("Idioma"), tr("Bienvenida"), tr("Micrófono"), tr("Atajo"), tr("Texto"), tr("Modelos"), tr("Descarga"), tr("Listo")][self as usize]
    }

    /// The step after this one; the last one stays.
    pub fn next(self) -> Step {
        Step::ALL[(self as usize + 1).min(Step::ALL.len() - 1)]
    }

    /// The step before this one; the first one stays.
    pub fn back(self) -> Step {
        Step::ALL[(self as usize).saturating_sub(1)]
    }
}

/// The parts those choices need, in the order they come down. `quality` is the quality level
/// chosen on a computer whose dedicated GPU holds it; it keeps both fast parts, which Tiro
/// uses when the GPU is not there.
pub fn parts(polish: Polish, best: bool, gpu: bool) -> Vec<VoicePart> {
    let quality = best && gpu;
    let mut parts = vec![VoicePart::Speech];
    if polish != Polish::Off || quality {
        parts.push(VoicePart::Polish);
    }
    if quality {
        parts.push(VoicePart::Quality);
    }
    parts
}

/// The bytes of a part's files.
pub fn size(part: VoicePart) -> u64 {
    manifest::files(part).iter().map(|f| f.size).sum()
}

/// `bytes` as `6,4 GB` (`6.4 GB` in English).
pub fn gb(bytes: u64) -> String {
    crate::lang::number(format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ","))
}

/// `bytes` as the whole gigabytes they go over: `+14 GB`.
pub fn over(bytes: u64) -> String {
    format!("+{} GB", bytes / 1_000_000_000)
}

/// The download to show: the one coming down (`now`) once it says where it is, and until
/// then what had come of that part when it was stopped (`kept`).
pub fn coming(now: Option<Download>, kept: Option<Download>) -> Option<Download> {
    match (now, kept) {
        (Some(now), Some(kept)) if now.total == 0 && now.part == kept.part => Some(kept),
        (None, kept) => kept,
        (now, _) => now,
    }
}

/// The bytes on disk and the bytes in all of `plan`: the parts `installed`, and what has
/// come of the one coming down (`current`, with its bytes) when it is one of them.
pub fn progress(
    plan: &[VoicePart],
    installed: impl Fn(VoicePart) -> bool,
    current: Option<(VoicePart, u64)>,
) -> (u64, u64) {
    let done = plan
        .iter()
        .map(|&part| match current {
            _ if installed(part) => size(part),
            Some((coming, bytes)) if coming == part => bytes.min(size(part)),
            _ => 0,
        })
        .sum();
    (done, plan.iter().map(|&p| size(p)).sum())
}

/// How long `bytes` take at `rate` bytes a second, as people say it; `None` while nothing
/// has come to measure the rate by.
pub fn left(bytes: u64, rate: f64) -> Option<String> {
    if rate <= 0.0 {
        return None;
    }
    let secs = bytes as f64 / rate;
    let mins = (secs / 60.0).ceil() as u64;
    Some(match mins {
        _ if secs < 60.0 => tr("queda menos de 1 min").to_string(),
        1 => tr("queda 1 min").to_string(),
        2..=59 => trf("quedan {} min", &[&mins]),
        _ => trf("quedan {} h {} min", &[&(mins / 60), &(mins % 60)]),
    })
}

/// The shortcut offered after `current`, round and round; the default after one that is
/// not among them.
pub fn next_shortcut(current: &str) -> &'static str {
    let at = SHORTCUTS.iter().position(|k| *k == current);
    SHORTCUTS[at.map_or(0, |i| (i + 1) % SHORTCUTS.len())]
}
