//! A change dictated over the text under review, played over it so the owner sees where it
//! fell: the places it touches marked, then one by one the words that go selected and
//! deleted, and the new ones typed after a caret; a word added where there was none waits
//! behind a caret first. Each step waits a moment, so nothing appears all at once. What to
//! show at each step is worked out here, pure; the review plays it ([`play`]).

use crate::app::Store;
use crate::ui::widgets::{pulse, tok};
use crate::voice::Piece;
use nsh_base::theme;
use nsh_core::prelude::*;
use std::time::Duration;

/// Where the playing stands: the piece of the change being played and its step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub at: usize,
    pub step: Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Every place the change touches is marked.
    Mark,
    /// So many of the words that go are selected.
    Select(usize),
    /// They are gone: a caret where they were.
    Gone,
    /// A caret where words will be added.
    Wait,
    /// So many characters of the new words are typed.
    Type(usize),
    /// This place is done.
    Rest,
    /// Every place is done; the new words still lit.
    Done,
}

/// How a stretch of the text shows while the change plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// A word the change will take away or replace.
    Marked,
    Selected,
    /// A word the change brought.
    Added,
    Caret,
    /// Where words will be added, before their turn.
    Waiting,
    /// A line break of the text.
    Break,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    pub look: Look,
}

fn is_change(p: &Piece) -> bool {
    matches!(p, Piece::Change { .. })
}

/// The words of `s`, with a [`Look::Break`] for each line break between them.
fn words(s: &str, look: Look, out: &mut Vec<Seg>) {
    let mut word = String::new();
    for c in s.chars() {
        if c.is_whitespace() {
            if !word.is_empty() {
                out.push(Seg { text: std::mem::take(&mut word), look });
            }
            if c == '\n' {
                out.push(Seg { text: String::new(), look: Look::Break });
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        out.push(Seg { text: word, look });
    }
}

fn count_words(s: &str) -> usize {
    s.split_whitespace().count()
}

/// The first frame of a change: every place marked. `None` when nothing changed.
pub fn first(pieces: &[Piece]) -> Option<Frame> {
    pieces.iter().position(is_change).map(|at| Frame { at, step: Step::Mark })
}

/// The frame after `f`, and how long `f` shows before it, in milliseconds; `None` after the
/// last ([`Step::Done`]).
pub fn next(pieces: &[Piece], f: Frame) -> Option<(Frame, u32)> {
    let Some(Piece::Change { old, new }) = pieces.get(f.at) else { return None };
    let (old_n, new_n) = (count_words(old), new.trim_end().chars().count());
    // Quick per word and per character, but a long change takes no longer than about a second.
    let select_ms = (600 / old_n.max(1) as u32).clamp(25, 90);
    let type_ms = (1200 / new_n.max(1) as u32).clamp(8, 38);
    let at = |step| Frame { at: f.at, step };
    let start = |at: usize| {
        let step = match &pieces[at] {
            Piece::Change { old, .. } if count_words(old) > 0 => Step::Select(1),
            _ => Step::Wait,
        };
        Frame { at, step }
    };
    let typed = |after| if new_n > 0 { (at(Step::Type(1)), after) } else { (at(Step::Rest), after) };
    Some(match f.step {
        Step::Mark => (start(f.at), 500),
        Step::Select(k) if k < old_n => (at(Step::Select(k + 1)), select_ms),
        Step::Select(_) => (at(Step::Gone), 480),
        Step::Gone => typed(340),
        Step::Wait => typed(950),
        Step::Type(k) if k < new_n => (at(Step::Type(k + 1)), type_ms),
        Step::Type(_) => (at(Step::Rest), 260),
        Step::Rest => match pieces.iter().enumerate().skip(f.at + 1).find(|(_, p)| is_change(p)) {
            Some((i, _)) => (start(i), 420),
            None => (at(Step::Done), 420),
        },
        Step::Done => return None,
    })
}

/// What the text shows at `f`.
pub fn segs(pieces: &[Piece], f: Frame) -> Vec<Seg> {
    let mut out = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let (old, new) = match p {
            Piece::Same(s) => {
                words(s, Look::Plain, &mut out);
                continue;
            }
            Piece::Change { old, new } => (old.as_str(), new.as_str()),
        };
        let pending = |out: &mut Vec<Seg>| {
            if count_words(old) > 0 {
                words(old, Look::Marked, out);
            } else {
                out.push(Seg { text: String::new(), look: Look::Waiting });
            }
        };
        let caret = |out: &mut Vec<Seg>| out.push(Seg { text: String::new(), look: Look::Caret });
        if f.step == Step::Done || i < f.at {
            words(new, Look::Added, &mut out);
            continue;
        }
        if i > f.at {
            pending(&mut out);
            continue;
        }
        match f.step {
            Step::Mark => pending(&mut out),
            Step::Select(k) => {
                let mut olds = Vec::new();
                words(old, Look::Marked, &mut olds);
                let mut n = 0;
                for mut s in olds {
                    if s.look == Look::Marked && n < k {
                        s.look = Look::Selected;
                        n += 1;
                    }
                    out.push(s);
                }
            }
            Step::Gone | Step::Wait => caret(&mut out),
            Step::Type(k) => {
                let typed: String = new.trim_end().chars().take(k).collect();
                words(&typed, Look::Added, &mut out);
                caret(&mut out);
            }
            Step::Rest | Step::Done => words(new, Look::Added, &mut out),
        }
    }
    out
}

/// The longest text a change plays over: what fits in the review's box. A longer one shows
/// the text after at once, as playing it would rebuild hundreds of words each step.
const MAX_WORDS: usize = 70;

/// Whether a change that leaves `after` is played, or shown at once.
pub fn worth_playing(after: &str) -> bool {
    count_words(after) <= MAX_WORDS
}

/// How long the new words stay lit once the change has played.
const LIT_MS: u64 = 1500;

/// Plays the change the store holds, frame after frame, and clears it at the end. A frame
/// that is no longer the one shown (the review closed, another change) stops the playing.
pub fn play(store: Store, pieces: Signal<Vec<Piece>>, frame: Signal<Option<Frame>>, f: Frame, owner: Owner) {
    let after = pieces.with_untracked(|p| next(p, f));
    let o = owner.clone();
    owner.run(move || {
        let (wait, then) = match after {
            Some((nf, ms)) => (ms as u64, Some(nf)),
            None => (LIT_MS, None),
        };
        set_timeout(Duration::from_millis(wait), move || {
            if frame.get_untracked() != Some(f) {
                return;
            }
            match then {
                Some(nf) => {
                    frame.set(Some(nf));
                    play(store, pieces, frame, nf, o);
                }
                None => {
                    frame.set(None);
                    store.change.set(None);
                }
            }
        });
    });
}

/// The text as `segs` gives it, in the review's box: words that wrap as the box is wide.
pub fn view_of(segs: Vec<Seg>) -> impl IntoElement {
    view().flex_row().flex_wrap().items_center().child(
        segs.into_iter()
            .map(|s| -> View {
                match s.look {
                    Look::Break => view().w(relative(1.0)).h(px(0.0)),
                    Look::Caret | Look::Waiting => {
                        let still = s.look == Look::Waiting || reduce_motion();
                        view()
                            .w(px(2.0))
                            .h(px(18.0))
                            .mr(px(3.0))
                            .rounded(px(1.0))
                            .bg(move || tok("edit"))
                            .opacity(if s.look == Look::Waiting { 0.45 } else { 1.0 })
                            .when(!still, |v| v.animation(pulse(900.0, 0.0)))
                    }
                    look => view()
                        .mr(px(4.0))
                        .px(px(1.0))
                        .rounded(px(3.0))
                        .bg(move || match look {
                            Look::Selected => tok("edit-select"),
                            Look::Added => tok("edit-added"),
                            _ => tok("clear"),
                        })
                        .child(
                            text(s.text)
                                .text_size(px(15.0))
                                .line_height(px(22.0))
                                .text_color(move || if look == Look::Marked { tok("edit") } else { theme().foreground }),
                        ),
                }
            })
            .collect::<Vec<_>>(),
    )
}
