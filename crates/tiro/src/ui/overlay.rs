//! The floating widget, in the look the app is not wearing (dark on a light app, light on a
//! dark one: the `widget-*` tokens of `theme.json`), so it stands out on any desktop: a small pill with Tiro's mark, the voice as a matrix of dots
//! that follows the microphone now (no history scrolling by), the time, and the stop button.
//! While the text is made it says so in the pill, where the dots were, and the pill keeps its
//! width: a long polish says what it does, a line at a time ([`phrases`]). Once the text is
//! in, a check says where it went; a failure shows under the pill. Over the pill,
//! when the settings want it, the text heard so far: three lines at most, gliding up as more
//! comes.

use crate::lang::{tr, trf};
use crate::app::{self, App};
use crate::dictation::Phase;
use crate::app::Store;
use crate::ui::widgets::{Dots, MONO, arrive, bezier, dot_matrix, float, icon, icons, motion, rise, tok, widget_mark};
use crate::ui::widgets::key_label;
use crate::ui::phrases;
use std::cell::Cell;
use std::rc::Rc;
use nsh_base::{button, tooltip};
use nsh_core::desktop::WindowFrame;
use nsh_core::element::desktop::{current_window, displays};
use nsh_core::{LayoutCurve, LayoutTransition};
use nsh_core::prelude::*;
use std::time::Duration;
use tiro_engine::types::VoiceState;

pub const WIDTH: f32 = 380.0;
/// The pill, one line over it and room under it for its glow; the stop button's tooltip is a
/// popup of its own.
pub const HEIGHT: f32 = 84.0;
const PILL_H: f32 = 32.0;
/// The pill keeps one width from the first word to the text pasted: the mark, the voice's 21
/// columns of dots, the time and the stop button, with a little room for a wider font.
const PILL_W: f32 = 216.0;
/// The live text: its lines, how many show at most, and the card around them.
const LINE_H: f32 = 20.0;
const LINES: u32 = 3;
const CARD_W: f32 = 340.0;
const CARD_PAD_X: f32 = 14.0;
const CARD_PAD_Y: f32 = 9.0;
/// The window with room for the live text over the pill: its lines, its card and the gap.
pub const TALL: f32 = HEIGHT + LINES as f32 * LINE_H + 2.0 * CARD_PAD_Y + 2.0 + 6.0;

/// Where the widget's window goes when it is `height` tall: centred near the bottom of the
/// primary display, or right under the review (`under_review`), which opens centred on it,
/// while a change to its text is dictated.
pub fn frame(height: f32, under_review: bool) -> Option<WindowFrame> {
    let b = displays().into_iter().find(|d| d.primary)?.visible_bounds;
    let y = if under_review {
        b.origin.y + (b.size.height + px(crate::ui::review::HEIGHT)) / 2.0 + px(2.0)
    } else {
        b.origin.y + b.size.height - px(height) - px(8.0)
    };
    Some(WindowFrame {
        x: Some(b.origin.x + (b.size.width - px(WIDTH)) / 2.0),
        y: Some(y),
        width: Some(px(WIDTH)),
        height: Some(px(height)),
        animated: None,
    })
}
/// The side of Tiro's mark at the start of the pill.
const MARK: f32 = 20.0;
/// The pencil that says a change is being dictated, and the room it takes in the pill.
const PENCIL: f32 = 13.0;

pub fn overlay(app: App) -> impl IntoElement {
    let store = app.store;
    // The window is only as tall as the live text needs: the room over the pill would take
    // the presses meant for what is under it.
    let shows_text = move || store.settings.with(|s| s.live_text);
    // A change to the text under review: the widget sits under the review, in the colour of
    // editing, with a pencil.
    let editing = move || store.editing.get();
    let window = current_window();
    effect(move || {
        if let Some(f) = frame(if shows_text() { TALL } else { HEIGHT }, editing()) {
            window.set_bounds(f);
        }
    });
    let bars = crate::ui::bars::animated(store);
    let recording = move || store.phase.get() == Phase::Recording;
    // What the pill says instead of the time: the models loading, the text being made.
    let doing = move || -> Option<&'static str> {
        match (store.phase.get(), store.engine_state.get()) {
            (Phase::Recording, Some(VoiceState::Preparing)) => Some(tr("Cargando modelos…")),
            (Phase::Finishing, Some(VoiceState::Polishing)) => Some(tr("Puliendo…")),
            (Phase::Finishing, _) => Some(tr("Transcribiendo…")),
            // The change heard is being made over the text under review.
            (Phase::Review, _) if store.editing.get() => Some(tr("Aplicando…")),
            _ => None,
        }
    };
    // A long polish (on a CPU) says what it does, a line at a time; one that is soon over
    // never gets past "Puliendo…". Each start of the polish begins its own run of lines.
    let polishing = computed(move || {
        store.phase.get() == Phase::Finishing && store.engine_state.get() == Some(VoiceState::Polishing)
    });
    let line = signal(None::<(u32, &'static str)>);
    let run = Rc::new(Cell::new(0_u32));
    let a = app.clone();
    effect(move || {
        let on = polishing.get();
        run.set(run.get() + 1);
        if line.with_untracked(|l| l.is_some()) {
            line.set(None);
        }
        if !on {
            return;
        }
        let (a, run, mine) = (a.clone(), run.clone(), run.get());
        spawn(async move {
            timer(phrases::FIRST_AFTER).await;
            let mut n = 0;
            while run.get() == mine {
                n += 1;
                let i = a.deck.borrow_mut().draw();
                line.set(Some((n, phrases::phrase(i))));
                timer(phrases::EVERY).await;
            }
        });
    });
    let rotating = move || line.with(|l| l.is_some());
    // Where the text went, for a moment after it is in.
    let finished = move || if store.phase.get() == Phase::Idle { store.done.get() } else { None };
    let seconds = signal(0_u64);
    let a = app.clone();
    set_interval(Duration::from_millis(500), move || {
        if a.store.phase.get_untracked() == Phase::Recording {
            let s = a.elapsed_ms() / 1000;
            if seconds.get_untracked() != s {
                seconds.set(s);
            }
        }
    });
    let clock = move || {
        let s = seconds.get();
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    let hint = move || {
        let keys = store.settings.with(|s| key_label(&s.shortcut));
        trf("Esc o {} para terminar", &[&keys])
    };

    let pill = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .w(move || px(if editing() { PILL_W + PENCIL + 10.0 } else { PILL_W }))
        .h(px(PILL_H))
        .pl(px((PILL_H - MARK) / 2.0))
        .pr(move || if recording() { px(4.0) } else { px(14.0) })
        .rounded(px(PILL_H / 2.0))
        .bg(move || tok("widget"))
        .border_1()
        .border_color(move || tok("widget-border"))
        .shadow_lg()
        // Always there, so the pill says whose it is.
        .child(widget_mark(MARK))
        // The voice while there is one; once it ends, what is being done takes its place.
        .child(when(move || doing().is_none() && finished().is_none(), move || {
            dot_matrix(bars, 5, 2.5, 2.0, move || if editing() { Dots::Edit } else { Dots::Widget })
        }))
        .child(when(editing, || icon(icons::PENCIL, PENCIL, || tok("widget-edit"))))
        .child(when(
            move || doing().is_some() && !rotating(),
            move || {
                text(move || doing().unwrap_or_default())
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-fg"))
                    .flex_1()
                    .truncate()
                    .when(!reduce_motion(), |t| t.animation(crate::ui::widgets::pulse(1600.0, 0.0)))
            },
        ))
        // Each line comes in as a new one, rising into place.
        .child(when(rotating, move || {
            view().flex_1().child(each(
                move || line.get().into_iter().collect::<Vec<_>>(),
                |l: &(u32, &'static str)| l.0,
                move |l: ReadSignal<(u32, &'static str)>, _| {
                    arrive(
                        motion::WORD,
                        motion::WORD_RISE,
                        0.0,
                        text(l.with_untracked(|l| l.1))
                            .font_family(MONO)
                            .text_size(px(11.0))
                            .text_color(move || tok("widget-fg"))
                            .truncate(),
                    )
                },
            ))
        }))
        .child(when(
            move || finished().is_some(),
            move || {
                arrive(
                    motion::WORD,
                    motion::WORD_RISE,
                    0.0,
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(icons::CHECK, 13.0, || tok("widget-glow")))
                        .child(
                            text(move || finished().unwrap_or_default())
                                .font_family(MONO)
                                .text_size(px(11.0))
                                .text_color(move || tok("widget-fg"))
                                .truncate(),
                        ),
                )
                .flex_1()
            },
        ))
        .child(when(
            move || recording() && doing().is_none(),
            move || {
                text(clock)
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-muted"))
                    .flex_1()
            },
        ))
        .child(when(recording, move || {
            let a = app.clone();
            // The keys that also end it, shown while the pointer rests on the button.
            view()
                .tooltip(
                    tooltip().delay(250.0).child(
                        view()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .bg(move || tok("widget"))
                            .border_1()
                            .border_color(move || tok("widget-border"))
                            .child(
                                text(move || hint())
                                    .font_family(MONO)
                                    .text_size(px(11.0))
                                    .text_color(move || tok("widget-muted")),
                            ),
                    ),
                )
                .child(
                    button()
                        .on_press(move || app::stop(&a))
                        .accessibility_label(tr("Terminar"))
                        .cursor_pointer()
                        .w(px(24.0))
                        .h(px(24.0))
                        .rounded(px(12.0))
                        .hit_slop(4.0)
                        .items_center()
                        .justify_center()
                        .bg(move || tok("widget-button"))
                        .transition_all()
                        .duration(motion::FAST)
                        .ease_out()
                        .hover(|s| s.bg(tok("widget-button-hover")).scale(1.08))
                        .active(|s| s.scale(0.92))
                        .child(
                            view()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded(px(1.75))
                                .bg(move || tok("widget-fg")),
                        ),
                )
        }));

    // The light that runs round the pill's edge, drawn over its border and outside it, where
    // it shines as strong as the voice is loud.
    let size = signal((0.0_f32, 0.0_f32));
    let glow = move || if editing() { "widget-edit" } else { "widget-glow" };
    let light = border_light(size, glow, move || {
        if recording() {
            Some(bars.get().into_iter().fold(0.0, f32::max))
        } else if store.phase.get() == Phase::Finishing || editing() {
            Some(0.0)
        } else {
            None
        }
    });
    let pill = view()
        .on_layout(move |b: &Bounds<Points>| {
            let s = (b.size.width.0, b.size.height.0);
            if size.get_untracked() != s {
                size.set(s);
            }
        })
        .child(pill)
        .child(light);

    // Under the review the widget hangs from its top, the keys that apply the change under it;
    // at the bottom of the screen it stands on its bottom.
    let apply_hint = move || {
        let keys = store.settings.with(|s| key_label(&s.shortcut));
        trf("Esc o {} aplican el cambio", &[&keys])
    };
    view()
        .w(px(WIDTH))
        .h(move || px(if shows_text() { TALL } else { HEIGHT }))
        .items_center()
        .gap(px(6.0))
        .pt(move || px(if editing() { 6.0 } else { 0.0 }))
        .pb(px(16.0))
        .child(when(move || !editing(), || view().flex_1()))
        .child(when(
            move || store.notice.with(|n| n.is_some()),
            move || {
                rise(
                    0.0,
                    view()
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(10.0))
                        .bg(move || tok("widget"))
                        .border_1()
                        .border_color(move || tok("widget-border"))
                        .child(
                            text(move || store.notice.get().unwrap_or_default())
                                .font_family(MONO)
                                .text_size(px(11.5))
                                .text_color(move || tok("widget-fg")),
                        ),
                )
            },
        ))
        .child(when(
            move || store.live.with(|(settled, open)| !settled.is_empty() || !open.is_empty()),
            move || rise(0.0, live_text(store)),
        ))
        .child(rise(0.0, float(pill)))
        .child(when(editing, move || {
            rise(
                0.0,
                view()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .bg(move || tok("widget"))
                    .border_1()
                    .border_color(move || tok("widget-border"))
                    .child(text(apply_hint).font_family(MONO).text_size(px(11.0)).text_color(move || tok("widget-muted"))),
            )
        }))
}

/// A word of the live text: its place among the words heard, and whether it is settled.
#[derive(Debug, Clone, PartialEq)]
struct Word {
    at: usize,
    text: String,
    settled: bool,
}

/// The text heard so far, in a card over the pill: settled words in the widget's ink, those
/// that may still change muted. Each word fades up into place; a word the models change comes
/// in again as a new one. Past three lines the text glides up a line and the top one fades.
fn live_text(store: Store) -> impl IntoElement {
    let still = reduce_motion();
    let words = computed(move || {
        store.live.with(|(settled, open)| {
            let settled = settled.split_whitespace().map(|w| (w, true));
            let open = open.split_whitespace().map(|w| (w, false));
            settled
                .chain(open)
                .enumerate()
                .map(|(at, (w, settled))| Word { at, text: w.to_string(), settled })
                .collect::<Vec<_>>()
        })
    });
    // The lines the words take, measured; the clip shows the last three of them.
    let lines = signal(1_u32);
    let shift = animated_value(0.0);
    let clip = element_ref();
    effect(move || {
        let n = lines.get();
        let to = -((n.saturating_sub(LINES)) as f32) * LINE_H;
        if still {
            shift.set(to);
        } else {
            clip.animate_layout(LayoutTransition::new(LayoutCurve::EaseOut, motion::SCROLL));
            Animation::timing(&shift, to, Timing::new(motion::SCROLL, bezier())).start();
        }
    });
    let word = move |w: ReadSignal<Word>, _| {
        let settled = move || w.with(|w| w.settled);
        arrive(
            motion::WORD,
            motion::WORD_RISE,
            0.0,
            text(w.with_untracked(|w| w.text.clone()))
                .text_size(px(13.5))
                .line_height(px(LINE_H))
                .text_color(move || tok(if settled() { "widget-fg" } else { "widget-muted" }))
                .transition_colors()
                .duration(motion::BASE),
        )
        .pr(px(4.0))
    };
    let flow = view()
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .bind_translate_y(&shift)
        .on_layout(move |b: &Bounds<Points>| {
            let n = ((b.size.height.0 / LINE_H).round() as u32).max(1);
            if lines.get_untracked() != n {
                lines.set(n);
            }
        })
        .child(each(move || words.get(), |w: &Word| (w.at, w.text.clone()), word));
    // Over the top line once some have gone by: the card's colour fading into the words.
    let fade = view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .h(px(LINE_H * 0.7))
        .bg_linear_to_b()
        .gradient_from(move || tok("widget"))
        .gradient_to(move || tok("widget").opacity(0.0))
        .opacity(move || if lines.get() > LINES { 1.0_f32 } else { 0.0 })
        .transition_opacity()
        .duration(motion::BASE)
        .pointer_events(PointerEvents::None);
    view()
        .w(px(CARD_W))
        .px(px(CARD_PAD_X))
        .py(px(CARD_PAD_Y))
        .rounded(px(14.0))
        .bg(move || tok("widget"))
        .border_1()
        .border_color(move || tok("widget-border"))
        .shadow_lg()
        .child(
            view()
                .element_ref(&clip)
                .h(move || px(lines.get().min(LINES) as f32 * LINE_H))
                .overflow_hidden()
                .child(flow)
                .child(fade),
        )
}

/// How far outside the pill its light shines.
const HALO: f32 = 6.0;
/// One lap of the light round the pill.
const LAP_MS: f32 = 2400.0;

/// The light that runs round the edge of a pill of `size`: a comet of the colour `glow` names
/// along the border, turned natively, and a halo outside it as strong as `level` (the voice,
/// 0 to 1; `None`: nothing to show). With reduced motion the whole border lights, still.
fn border_light(
    dims: Signal<(f32, f32)>,
    glow: impl Fn() -> &'static str + 'static,
    level: impl Fn() -> Option<f32> + 'static,
) -> impl IntoElement {
    use nsh_core::canvas::{CanvasGradient, FillRule};
    use std::f32::consts::TAU;
    let still = reduce_motion();
    let angle = animated_value(0.0);
    if !still {
        spawn(async move {
            next_frame().await;
            let t = Timing::new(LAP_MS, Easing::Linear).frame_rate(motion::AMBIENT_HZ);
            Animation::timing(&angle, TAU, t).looped(None).start();
        });
    }
    let paint = move || {
        let (w, h) = dims.get();
        let p = Painter::new();
        let Some(level) = level() else { return p };
        if w <= 0.0 {
            return p;
        }
        let glow = color(tok(glow()));
        let clear = glow.opacity(0.0);
        let (cx, cy) = (HALO + w / 2.0, HALO + h / 2.0);
        // Half the lap dark, then the tail rising to the head.
        let comet = || {
            CanvasGradient::conic(Radians(0.0), point(px(cx), px(cy)))
                .add_color_stop(percentage(0.0), clear)
                .add_color_stop(percentage(0.5), clear)
                .add_color_stop(percentage(0.92), glow)
                .add_color_stop(percentage(1.0), clear)
        };
        let pill = |grow: f32| {
            bounds(point(px(HALO - grow), px(HALO - grow)), size(px(w + 2.0 * grow), px(h + 2.0 * grow)))
        };
        let radius = |grow: f32| px(h / 2.0 + grow);
        // The border itself, then three widening bands outside it, each fainter.
        let bands = [(0.0, 1.5, 1.0), (0.0, 2.0, 0.5 * level), (2.0, 4.0, 0.25 * level), (4.0, HALO, 0.1 * level)];
        let mut p = p;
        for (i, (from, to, alpha)) in bands.into_iter().enumerate() {
            if alpha <= 0.01 {
                continue;
            }
            // The border band lies inside the pill's edge, the halo's outside it.
            let (outer, inner) = if i == 0 { (0.0, -to) } else { (to, from) };
            p = p
                .save()
                .begin_path()
                .round_rect(pill(outer), radius(outer))
                .round_rect(pill(inner), radius(inner))
                .clip_with(FillRule::EvenOdd)
                .global_alpha(alpha);
            p = if still {
                p.fill_color(glow)
            } else {
                p.translate(cx, cy).rotate(&angle).translate(-cx, -cy).fill_style(comet())
            };
            // Wide enough to cover the pill however it is turned.
            p = p.fill_rect(cx - w, cy - w, 2.0 * w, 2.0 * w).restore();
        }
        p
    };
    canvas(paint)
        .absolute()
        .top(px(-HALO))
        .left(px(-HALO))
        .w(move || px(dims.get().0 + 2.0 * HALO))
        .h(move || px(dims.get().1 + 2.0 * HALO))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
}
