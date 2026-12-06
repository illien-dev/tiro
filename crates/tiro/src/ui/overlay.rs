//! The floating widget, in the look the app is not wearing (dark on a light app, light on a
//! dark one: the `widget-*` tokens of `theme.json`), so it stands out on any desktop.
//!
//! At rest it is a small bar at the bottom of the screen: Tiro is ready. Under the pointer it
//! grows into a microphone, with the keys that dictate over it, and pressed it dictates.
//! While dictating it is a pill: the × that drops the dictation, the voice as a matrix of
//! dots that follows the microphone now (no history scrolling by), and the check that ends
//! it. Escape (or the ×) asks first, in the pill's place; once dropped, the widget says so
//! for a moment, with a button that takes it back. While the text is made the pill says so,
//! where the dots were, and keeps its width: a long polish says what it does, a line at a
//! time ([`phrases`]). Once the text is in, a check says where it went; a failure shows over
//! the pill. Over the pill, when the settings want it, the text heard so far: three lines at
//! most, gliding up as more comes. A text Tiro could not paste waits in a card over the pill,
//! to be copied from there, until the ring round its × runs out.

use crate::lang::tr;
use crate::app::{self, App, Unpasted};
use crate::dictation::Phase;
use crate::app::Store;
use crate::ui::widgets::{Dots, MONO, arrive, bezier, dot_matrix, float, icon, icons, motion, rise, tok, widget_mark, wtok};
use crate::ui::widgets::key_label;
use crate::ui::phrases;
use std::cell::Cell;
use std::rc::Rc;
use nsh_base::{button, tooltip};
use nsh_core::desktop::WindowFrame;
use nsh_core::element::desktop::{current_window, displays};
use nsh_core::{LayoutCurve, LayoutTransition};
use nsh_core::prelude::*;
use tiro_engine::types::VoiceState;

pub const WIDTH: f32 = 380.0;
/// The pill, one line over it and room under it for its glow; the buttons' tooltips are
/// popups of their own.
pub const HEIGHT: f32 = 84.0;
const PILL_H: f32 = 32.0;
/// The pill keeps one width from the first word to the text pasted: the ×, the voice's 21
/// columns of dots and the check, with a little room for a wider font.
const PILL_W: f32 = 176.0;
/// The pill's round buttons.
const BUTTON: f32 = 24.0;
/// The live text: its lines, how many show at most, and the card around them.
const LINE_H: f32 = 20.0;
const LINES: u32 = 3;
const CARD_W: f32 = 340.0;
const CARD_PAD_X: f32 = 14.0;
const CARD_PAD_Y: f32 = 9.0;
/// The window with room for the live text over the pill: its lines, its card and the gap.
pub const TALL: f32 = HEIGHT + LINES as f32 * LINE_H + 2.0 * CARD_PAD_Y + 2.0 + 6.0;
/// The window while it offers the voice models: their card, and room under it for its shadow.
const OFFER_H: f32 = 232.0;
/// The card of a text that could not be pasted: its width, the window's while it shows (room
/// at its sides for its shadow), the lines of text it shows closed and open (it scrolls past
/// them), and the ring round its ×.
const UNPASTED_W: f32 = 440.0;
const UNPASTED_WINDOW_W: f32 = UNPASTED_W + 2.0 * UNDER;
const SHUT_LINES: f32 = 4.0;
const OPEN_LINES: f32 = 12.0;
const RING: f32 = 26.0;
/// The gap between the widget's cards and the pill.
const GAP: f32 = 6.0;
/// The window at rest: no wider than the microphone the bar grows into, so it takes no
/// presses meant for what is beside it.
pub const REST_W: f32 = 64.0;
pub const REST_H: f32 = 48.0;
/// The bar at rest, and the microphone it grows into under the pointer.
const BAR_W: f32 = 38.0;
const BAR_H: f32 = 8.0;
const MIC_W: f32 = 48.0;
const MIC_H: f32 = 28.0;
/// Room under the pill (or the bar) for its glow.
const UNDER: f32 = 16.0;
/// The hint over the microphone that names the keys: its gap from the microphone, its height
/// (a 12 px line, 6 px over and under it, its border) and the room it keeps from the window's
/// edges; wide enough for long keys, such as Ctrl + Shift + Space.
const HINT_GAP: f32 = 8.0;
const HINT_H: f32 = 30.0;
const HINT_EDGE: f32 = 4.0;
const HINT_W: f32 = 240.0;

/// The window at rest: the bar's own while the pointer is away, and while it is on the
/// microphone, room over it for the hint, centred and clear of it, so nothing is cut off.
fn rest_size(over: bool) -> (f32, f32) {
    if over { (HINT_W, REST_H + HINT_GAP + HINT_H + HINT_EDGE) } else { (REST_W, REST_H) }
}

/// Where the widget's window goes when it is `width` by `height`: centred near the bottom of
/// the primary display.
pub fn frame(width: f32, height: f32) -> Option<WindowFrame> {
    let b = displays().into_iter().find(|d| d.primary)?.visible_bounds;
    let y = b.origin.y + b.size.height - px(height) - px(8.0);
    Some(WindowFrame {
        x: Some(b.origin.x + (b.size.width - px(width)) / 2.0),
        y: Some(y),
        width: Some(px(width)),
        height: Some(px(height)),
        animated: None,
    })
}
/// The side of Tiro's mark at the start of the pill.
const MARK: f32 = 20.0;

pub fn overlay(app: App) -> impl IntoElement {
    let store = app.store;
    // The window is only as big as what it shows needs: the room around it would take the
    // presses meant for what is under it.
    // Nothing going on: the bar that says Tiro is ready.
    let resting = move || {
        store.phase.get() == Phase::Idle
            && !store.dropped.get()
            && store.notice.with(|n| n.is_none())
            && store.done.get().is_none()
            && !store.missing.get()
            && store.unpasted.with(|u| u.is_none())
    };
    // The pointer on the microphone at rest: the window grows to hold the hint over it.
    let over = signal(false);
    // The card of a text that could not be pasted, as tall as it was measured.
    let card_h = signal(0.0_f32);
    let window = current_window();
    effect(move || {
        let (w, h) = if resting() {
            rest_size(over.get())
        } else {
            // The press that dictates may leave no pointer event behind.
            if over.get_untracked() {
                over.set(false);
            }
            (working_w(store), working_h(store, card_h))
        };
        if let Some(f) = frame(w, h) {
            window.set_bounds(f);
        }
    });
    let (a, b) = (app.clone(), app);
    view()
        .child(when(resting, move || rest(a.clone(), over)))
        .child(when(move || !resting(), move || working(b.clone(), card_h)))
}

/// The card of a text that could not be pasted shows: nothing else asks for the widget.
fn unpasted_shown(store: Store) -> bool {
    store.unpasted.with(|u| u.is_some()) && !store.asking.get() && !store.dropped.get() && !store.missing.get()
}

/// The window's width while something goes on: wider while the card of a text that could
/// not be pasted shows.
fn working_w(store: Store) -> f32 {
    if unpasted_shown(store) { UNPASTED_WINDOW_W } else { WIDTH }
}

/// The window's height while something goes on: the offer of the models, or the pill with
/// room for the live text when the settings want it, or for the card of a text that could
/// not be pasted, `card_h` tall.
fn working_h(store: Store, card_h: Signal<f32>) -> f32 {
    if store.missing.get() {
        OFFER_H
    } else if unpasted_shown(store) {
        HEIGHT + card_h.get() + GAP
    } else if store.settings.with(|s| s.live_text) {
        TALL
    } else {
        HEIGHT
    }
}

/// The widget at rest: a small bar that grows into a microphone under the pointer, the keys
/// that dictate over it; pressed, it dictates. `over`: the pointer is on the microphone.
fn rest(app: App, over: Signal<bool>) -> impl IntoElement {
    let store = app.store;
    let keys = move || store.settings.with(|s| key_label(s.dictate_keys()));
    let tip = tooltip().delay(150.0).offset(px(HINT_GAP)).margin(px(HINT_EDGE)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(14.0))
            .bg(move || wtok("widget"))
            .border_1()
            .border_color(move || wtok("widget-border"))
            .child(text(tr("Dictar")).text_size(px(12.0)).text_color(move || wtok("widget-muted")))
            .child(
                text(keys)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || wtok("widget-fg")),
            ),
    );
    let bar = button()
        .on_press(move || app::toggle(&app, false))
        .accessibility_label(tr("Dictar"))
        .cursor_pointer()
        .w(move || px(if over.get() { MIC_W } else { BAR_W }))
        .h(move || px(if over.get() { MIC_H } else { BAR_H }))
        .rounded(px(MIC_H / 2.0))
        .items_center()
        .justify_center()
        .bg(move || if over.get() { wtok("widget") } else { wtok("widget").opacity(0.55) })
        .border_1()
        .border_color(move || wtok("widget-border"))
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .child(when(move || over.get(), || icon(icons::MIC, 15.0, || wtok("widget-fg"))));
    view()
        .w(move || px(rest_size(over.get()).0))
        .h(move || px(rest_size(over.get()).1))
        .items_center()
        .justify_end()
        .pb(px(UNDER + (PILL_H - MIC_H) / 2.0))
        .child(
            // The microphone's room catches the pointer, so the bar grows before it is reached.
            view()
                .w(px(MIC_W))
                .h(px(MIC_H))
                .items_center()
                .justify_center()
                .on_mouse_enter(move |_: &MouseEvent| over.set(true))
                .on_mouse_leave(move |_: &MouseEvent| over.set(false))
                .tooltip(tip)
                .child(bar),
        )
}

/// A round button of the pill: `path` drawn in it, `label` said, `tip` shown over it.
fn round(
    path: &'static str,
    label: &'static str,
    tip: impl Fn() -> String + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .tooltip(
            tooltip().delay(250.0).child(
                view()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(8.0))
                    .bg(move || wtok("widget"))
                    .border_1()
                    .border_color(move || wtok("widget-border"))
                    .child(text(tip).font_family(MONO).text_size(px(11.0)).text_color(move || wtok("widget-muted"))),
            ),
        )
        .child(
            button()
                .on_press(press)
                .accessibility_label(label)
                .cursor_pointer()
                .w(px(BUTTON))
                .h(px(BUTTON))
                .rounded(px(BUTTON / 2.0))
                .hit_slop(4.0)
                .items_center()
                .justify_center()
                .bg(move || wtok("widget-button"))
                .transition_all()
                .duration(motion::FAST)
                .ease_out()
                .hover(|s| s.bg(wtok("widget-button-hover")).scale(1.08))
                .active(|s| s.scale(0.92))
                .child(icon(path, 12.0, || wtok("widget-fg"))),
        )
}

/// A pill the size of the dictation's, for a question or a word after it: `words`, then
/// its buttons.
fn bubble(words: &'static str, buttons: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .h(px(PILL_H))
        .pl(px(14.0))
        .pr(px(4.0))
        .rounded(px(PILL_H / 2.0))
        .bg(move || wtok("widget"))
        .border_1()
        .border_color(move || wtok("widget-border"))
        .shadow_lg()
        .child(text(words).text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(move || wtok("widget-fg")))
        .child(view().flex_row().gap(px(4.0)).child(buttons))
}

/// A button of a [`bubble`]: words on a quiet wash.
fn chip(label: &'static str, keys: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(press)
        .accessibility_label(label)
        .cursor_pointer()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .h(px(PILL_H - 8.0))
        .px(px(10.0))
        .rounded(px((PILL_H - 8.0) / 2.0))
        .bg(move || wtok("widget-button"))
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .hover(|s| s.bg(wtok("widget-button-hover")))
        .active(|s| s.scale(0.96))
        .child(text(label).text_size(px(12.0)).text_color(move || wtok("widget-fg")))
        .child(when(move || !keys.is_empty(), move || {
            text(keys).font_family(MONO).text_size(px(10.5)).text_color(move || wtok("widget-muted"))
        }))
}

/// The widget while something goes on: the dictation's pill (or the question that drops it,
/// or the word that it was dropped), the text heard over it, a notice.
fn working(app: App, card_h: Signal<f32>) -> impl IntoElement {
    let store = app.store;
    let asking = move || store.asking.get();
    let dropped = move || store.dropped.get();
    let missing = move || store.missing.get();
    // At the bottom of the screen the widget stands on its bottom.
    let (a1, a2, a3, a4, a5, a6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    view()
        .w(move || px(working_w(store)))
        .h(move || px(working_h(store, card_h)))
        .items_center()
        .gap(px(GAP))
        .pb(px(UNDER))
        .child(view().flex_1())
        .child(when(
            move || store.notice.with(|n| n.is_some()),
            move || {
                rise(
                    0.0,
                    view()
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(10.0))
                        .bg(move || wtok("widget"))
                        .border_1()
                        .border_color(move || wtok("widget-border"))
                        .child(
                            text(move || store.notice.get().unwrap_or_default())
                                .font_family(MONO)
                                .text_size(px(11.5))
                                .text_color(move || wtok("widget-fg")),
                        ),
                )
            },
        ))
        .child(when(
            move || !dropped() && store.live.with(|(settled, open)| !settled.is_empty() || !open.is_empty()),
            move || rise(0.0, live_text(store)),
        ))
        .child(when(asking, move || {
            let (keep, drop) = (a1.clone(), a2.clone());
            arrive(
                motion::WORD,
                motion::WORD_RISE,
                0.0,
                bubble(
                    tr("¿Descartar el dictado?"),
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .child(chip(tr("Seguir"), "", move || app::keep_dictating(&keep)))
                        .child(chip(tr("Descartar"), "Esc", move || app::drop_dictation(&drop))),
                ),
            )
        }))
        .child(when(dropped, move || {
            let undo = a3.clone();
            arrive(
                motion::WORD,
                motion::WORD_RISE,
                0.0,
                bubble(tr("Dictado cancelado"), chip(tr("Deshacer"), "", move || app::undo_drop(&undo))),
            )
        }))
        .child(when(missing, move || rise(0.0, offer(a5.clone()))))
        // One card for each text that could not be pasted: a new one starts its ring again.
        .child(when(move || unpasted_shown(store), move || {
            let a = a6.clone();
            view().child(each(
                move || store.unpasted.get().into_iter().collect::<Vec<_>>(),
                |u: &Unpasted| u.seq,
                move |u: ReadSignal<Unpasted>, _| rise(0.0, unpasted(a.clone(), u.get_untracked(), card_h)),
            ))
        }))
        .child(when(move || !asking() && !dropped() && !missing(), move || rise(0.0, float(pill(a4.clone())))))
}

/// The keys asked to dictate and the voice models are not on disk: a card, where the pill
/// would be, that offers to download them. Taken, the dashboard opens with them coming down.
fn offer(app: App) -> impl IntoElement {
    use crate::ui::notice::{primary, secondary};
    let (get, skip) = (app.clone(), app);
    let again = if crate::settings::CAPS_LOCK {
        tr("Bloq Mayús dos veces: descargar").to_string()
    } else {
        crate::lang::trf("{}: descargar", &[&get.store.settings.with_untracked(|s| key_label(s.dictate_keys()))])
    };
    view()
        .w(px(CARD_W))
        .p(px(16.0))
        .gap(px(12.0))
        .rounded(px(20.0))
        .bg(move || wtok("widget"))
        .border_1()
        .border_color(move || wtok("widget-border"))
        .shadow_lg()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(widget_mark(24.0))
                .child(
                    text(tr("No se encontraron los modelos"))
                        .flex_1()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || wtok("widget-fg")),
                ),
        )
        .child(
            text(tr("¿Deseas descargarlos? Sin ellos Tiro no puede escuchar. La descarga se sigue en el panel de Tiro."))
                .text_size(px(12.5))
                .line_height(px(18.0))
                .text_color(move || wtok("widget-muted")),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(primary(|| tr("Descargar"), move || app::get_models(&get)))
                .child(secondary(
                    wtok,
                    false,
                    text(tr("Ahora no")).text_size(px(14.0)).text_color(move || wtok("widget-fg")),
                    move || app::skip_models(&skip),
                )),
        )
        .child(text(again).font_family(MONO).text_size(px(10.5)).text_color(move || wtok("widget-muted")))
}

/// The dictation's pill and the light round it.
fn pill(app: App) -> impl IntoElement {
    let store = app.store;
    let bars = crate::ui::bars::animated(store);
    let recording = move || store.phase.get() == Phase::Recording;
    // What the pill says instead of the voice: the models loading, the text being made.
    let doing = move || -> Option<&'static str> {
        match (store.phase.get(), store.engine_state.get()) {
            (Phase::Recording, Some(VoiceState::Preparing)) => Some(tr("Cargando modelos…")),
            (Phase::Finishing, Some(VoiceState::Polishing)) => Some(tr("Puliendo…")),
            (Phase::Finishing, _) => Some(tr("Transcribiendo…")),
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
    // Where the text went, for a moment after it is in, or while the card of a text that
    // could not be pasted is up.
    let finished = move || {
        if store.phase.get() != Phase::Idle {
            return None;
        }
        store.done.get().or_else(|| store.unpasted.with(|u| u.as_ref().map(|u| u.why.word())))
    };
    let keys = move || store.settings.with(|s| key_label(s.dictate_keys()));
    let (drop, end) = (app.clone(), app.clone());

    let pill = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .w(px(PILL_W))
        .h(px(PILL_H))
        .pl(move || px(if recording() { 4.0 } else { (PILL_H - MARK) / 2.0 }))
        .pr(move || if recording() { px(4.0) } else { px(14.0) })
        .rounded(px(PILL_H / 2.0))
        .bg(move || wtok("widget"))
        .border_1()
        .border_color(move || wtok("widget-border"))
        .shadow_lg()
        // Tiro's mark while the text is made and after; while dictating, the × that drops it.
        .child(when(move || !recording(), || widget_mark(MARK)))
        .child(when(recording, move || {
            let drop = drop.clone();
            round(icons::CLOSE, tr("Descartar"), || tr("Descartar · Esc").to_string(), move || app::ask_drop(&drop))
        }))
        // The voice while there is one; once it ends, what is being done takes its place.
        .child(when(move || doing().is_none() && finished().is_none(), move || {
            view().flex_1().items_center().child(dot_matrix(bars, 5, 2.5, 2.0, || Dots::Widget))
        }))
        .child(when(
            move || doing().is_some() && !rotating(),
            move || {
                text(move || doing().unwrap_or_default())
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || wtok("widget-fg"))
                    .flex_1()
                    .truncate()
                    .map(|t| crate::ui::widgets::pulsing(t, 1600.0, 0.0))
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
                            .text_color(move || wtok("widget-fg"))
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
                        .child(icon(icons::CHECK, 13.0, || wtok("widget-glow")))
                        .child(
                            text(move || finished().unwrap_or_default())
                                .font_family(MONO)
                                .text_size(px(11.0))
                                .text_color(move || wtok("widget-fg"))
                                .truncate(),
                        ),
                )
                .flex_1()
            },
        ))
        // The check that ends it: its text goes on to be made.
        .child(when(recording, move || {
            let end = end.clone();
            round(icons::CHECK, tr("Terminar"), move || crate::lang::trf("Terminar · {}", &[&keys()]), move || app::stop(&end))
        }));

    // The light that runs round the pill's edge, drawn over its border and outside it, where
    // it shines as strong as the voice is loud.
    let size = signal((0.0_f32, 0.0_f32));
    let light = border_light(size, || "widget-glow", move || {
        if recording() {
            Some(bars.get().into_iter().fold(0.0, f32::max))
        } else if store.phase.get() == Phase::Finishing {
            Some(0.0)
        } else {
            None
        }
    });
    view()
        .on_layout(move |b: &Bounds<Points>| {
            let s = (b.size.width.0, b.size.height.0);
            if size.get_untracked() != s {
                size.set(s);
            }
        })
        .child(pill)
        .child(light)
}

/// A text Tiro could not paste, in a card over the pill: what to do with it, how long it is,
/// the text itself (four lines, the rest a scroll or a press away) and the button that copies
/// it. The ring round its × runs out in [`app::unpasted_for`] and the card closes; it stops
/// while the pointer is on the card. `card_h` takes the card's height, for the window's.
fn unpasted(app: App, u: Unpasted, card_h: Signal<f32>) -> impl IntoElement {
    let store = app.store;
    let Unpasted { seq, text: words, why } = u;
    let count = words.split_whitespace().count();
    let total = app::unpasted_for(count).as_secs_f64();
    // How much of the ring is left, 0 to 1, and whether the pointer holds it.
    let left = signal(1.0_f32);
    let held = signal(false);
    let still = reduce_motion();
    let a = app.clone();
    spawn(async move {
        let tick = std::time::Duration::from_secs_f32(1.0 / motion::AMBIENT_HZ);
        let (mut gone, mut last) = (0.0_f64, std::time::Instant::now());
        loop {
            timer(tick).await;
            let now = std::time::Instant::now();
            if !held.get_untracked() {
                gone += (now - last).as_secs_f64();
            }
            last = now;
            let l = (1.0 - gone / total).max(0.0) as f32;
            if !still {
                left.set(l);
            }
            if l <= 0.0 {
                app::close_unpasted(&a, seq);
                break;
            }
        }
    });
    // The text is taller than the lines the card shows closed: it can open.
    let full = signal(0.0_f32);
    let long = move || full.get() > SHUT_LINES * LINE_H + 1.0;
    let open = signal(false);
    let copied = signal(false);
    let shown = move || if open.get() { OPEN_LINES } else { SHUT_LINES };
    let ring = canvas(move || {
        let l = left.get();
        let p = Painter::new();
        let r = RING / 2.0 - 1.0;
        let edge = bounds(point(px(1.0), px(1.0)), size(px(2.0 * r), px(2.0 * r)));
        let p = p.line_width(px(1.5)).stroke_color(color(wtok("widget-border"))).begin_path().round_rect(edge, px(r)).stroke();
        if l <= 0.001 {
            return p;
        }
        let lap = std::f32::consts::TAU * r;
        p.stroke_color(color(wtok("widget-fg")))
            .line_dash(&[px(lap * l), px(lap)])
            .begin_path()
            .round_rect(edge, px(r))
            .stroke()
    })
    .absolute()
    .top(px(0.0))
    .left(px(0.0))
    .w(px(RING))
    .h(px(RING))
    .pointer_events(PointerEvents::None)
    .accessibility_elements_hidden(true);
    let shut = app.clone();
    let close = button()
        .on_press(move || app::close_unpasted(&shut, seq))
        .accessibility_label(tr("Cerrar"))
        .cursor_pointer()
        .w(px(RING))
        .h(px(RING))
        .rounded(px(RING / 2.0))
        .items_center()
        .justify_center()
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .hover(|s| s.bg(wtok("widget-button")))
        .active(|s| s.scale(0.92))
        .child(ring)
        .child(icon(icons::CLOSE, 11.0, || wtok("widget-fg")));
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(widget_mark(18.0))
        .child(text(why.hint()).flex_1().truncate().text_size(px(12.5)).text_color(move || wtok("widget-muted")))
        .child(
            text(if count == 1 { tr("1 palabra").to_string() } else { crate::lang::trf("{} palabras", &[&count]) })
                .font_family(MONO)
                .text_size(px(11.0))
                .text_color(move || wtok("widget-muted")),
        )
        .child(close);
    let body = scroll().w_full().max_h(move || px(shown() * LINE_H)).child(
        view()
            .pr(px(6.0))
            .on_layout(move |b: &Bounds<Points>| {
                let h = b.size.height.0;
                if full.get_untracked() != h {
                    full.set(h);
                }
            })
            .child(text(words.clone()).text_size(px(14.0)).line_height(px(LINE_H)).text_color(move || wtok("widget-fg"))),
    );
    let more = move || button()
        .on_press(move || open.update(|o| *o = !*o))
        .cursor_pointer()
        .h(px(28.0))
        .px(px(8.0))
        .rounded(px(14.0))
        .items_center()
        .justify_center()
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .hover(|s| s.bg(wtok("widget-button")))
        .child(
            text(move || if open.get() { tr("Ver menos") } else { tr("Ver todo") })
                .text_size(px(12.0))
                .text_color(move || wtok("widget-muted")),
        );
    let again = move || store.settings.with(|s| s.paste_last);
    let copy = button()
        .on_press(move || {
            if crate::insert::copy(&words) {
                copied.set(true);
            }
        })
        .accessibility_label(tr("Copiar"))
        .cursor_pointer()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(32.0))
        .min_w(px(92.0))
        .px(px(16.0))
        .rounded(px(16.0))
        .bg(move || if copied.get() { wtok("widget-glow") } else { wtok("widget-button") })
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .hover(move |s| if copied.get_untracked() { s } else { s.bg(wtok("widget-button-hover")) })
        .active(|s| s.scale(0.96))
        .child(when(move || copied.get(), || icon(icons::CHECK, 13.0, || wtok("widget"))))
        .child(
            text(move || if copied.get() { tr("Copiado") } else { tr("Copiar") })
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || if copied.get() { wtok("widget") } else { wtok("widget-fg") }),
        );
    let footer = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(when(long, more))
        .child(view().flex_1())
        .child(when(again, || {
            text(crate::lang::trf("o {}", &[&key_label(crate::settings::PASTE_LAST_KEYS)]))
                .font_family(MONO)
                .text_size(px(10.5))
                .text_color(move || wtok("widget-muted"))
        }))
        .child(copy);
    view()
        .w(px(UNPASTED_W))
        .pl(px(16.0))
        .pr(px(12.0))
        .pt(px(12.0))
        .pb(px(12.0))
        .gap(px(10.0))
        .rounded(px(18.0))
        .test_id("unpasted")
        .bg(move || wtok("widget"))
        .border_1()
        .border_color(move || wtok("widget-border"))
        .shadow_lg()
        .on_mouse_enter(move |_: &MouseEvent| held.set(true))
        .on_mouse_leave(move |_: &MouseEvent| held.set(false))
        .on_layout(move |b: &Bounds<Points>| {
            let h = b.size.height.0;
            if card_h.get_untracked() != h {
                card_h.set(h);
            }
        })
        .child(header)
        .child(body)
        .child(footer)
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
    // The lines the card's shadow is cast for: the card's, once it has come to rest there.
    let cast = signal(1_u32);
    effect(move || {
        let n = lines.get();
        let to = -((n.saturating_sub(LINES)) as f32) * LINE_H;
        if still {
            shift.set(to);
            cast.set(n);
        } else {
            clip.animate_layout(LayoutTransition::new(LayoutCurve::EaseOut, motion::SCROLL));
            Animation::timing(&shift, to, Timing::new(motion::SCROLL, bezier())).start();
            set_timeout(std::time::Duration::from_millis(motion::SCROLL as u64 + 60), move || cast.set(n));
        }
    });
    let word = move |w: ReadSignal<Word>, _| {
        let settled = move || w.with(|w| w.settled);
        // How far its ink is from a word heard's to a settled one's, 0 to 1. On Windows the
        // app steps it, with the bars: NSH would fade the colour at the display's rate.
        let ink = signal(if settled() { 1.0_f32 } else { 0.0 });
        let stepped = cfg!(windows) && !still;
        effect(move || {
            if !settled() {
                ink.set(0.0);
            } else if !stepped {
                ink.set(1.0);
            } else if ink.get_untracked() < 1.0 {
                // In sixteenths, one for each step there is time for: NSH keeps what it makes
                // for every colour it draws, and a fade through colours never drawn again
                // left 8 kB behind for each word.
                let fade = move |ms: f64| ink.set((ms as f32 / motion::BASE * 16.0).round() / 16.0);
                crate::ui::widgets::every(motion::TRAVEL_HZ, f64::from(motion::BASE), fade);
            }
        });
        crate::ui::widgets::arrive_often(
            motion::WORD,
            motion::WORD_RISE,
            text(w.with_untracked(|w| w.text.clone()))
                .text_size(px(13.5))
                .line_height(px(LINE_H))
                .text_color(move || color(wtok("widget-fg")).mix(color(wtok("widget-muted")), ink.get()))
                .when(!stepped, |t| t.transition_colors().duration(motion::BASE)),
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
        .gradient_from(move || wtok("widget"))
        .gradient_to(move || wtok("widget").opacity(0.0))
        .opacity(move || if lines.get() > LINES { 1.0_f32 } else { 0.0 })
        .transition_opacity()
        .duration(motion::BASE)
        .pointer_events(PointerEvents::None);
    // The card's shadow, on a box of its own that takes the card's height once the card rests
    // at it: NSH draws a shadow anew, and keeps it, for every height of its box, and the card
    // glides through a hundred of them as a line comes in (60 MB of shadows after a few).
    let shadow = view()
        .absolute()
        .left(px(-1.0))
        .right(px(-1.0))
        .bottom(px(-1.0))
        .h(move || px(cast.get().min(LINES) as f32 * LINE_H + 2.0 * CARD_PAD_Y + 2.0))
        .rounded(px(14.0))
        .shadow_lg()
        .pointer_events(PointerEvents::None);
    view()
        .w(px(CARD_W))
        .px(px(CARD_PAD_X))
        .py(px(CARD_PAD_Y))
        .rounded(px(14.0))
        .bg(move || wtok("widget"))
        .border_1()
        .border_color(move || wtok("widget-border"))
        .child(shadow)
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
/// The bands of the light: how far inside the pill's edge the middle of each lies (outside
/// when negative), how wide it is, and how strong at its most (the border itself, then three
/// widening bands outside it, each fainter and as strong as the voice is loud).
const LIGHT: [(f32, f32, f32, bool); 4] =
    [(0.75, 1.5, 1.0, false), (-1.0, 2.0, 0.5, true), (-3.0, 2.0, 0.25, true), (-5.0, 2.0, 0.1, true)];
/// The comet, as shares of the lap: its tail rises from nothing over this much…
const TAIL: f32 = 0.42;
/// …in this many steps, and its head falls back to nothing over this much, in these.
const TAIL_STEPS: usize = 28;
const HEAD: f32 = 0.08;
const HEAD_STEPS: usize = 6;

/// The piece of the edge of a pill `w` by `h` at (`x`, `y`) that starts `start` along it and
/// is `len` long, as a path: the edge runs from the left end of its top to the right, round
/// that end, back along the bottom and round the left end, as a round rectangle's does.
fn piece(mut p: Painter, (x, y): (f32, f32), (w, h): (f32, f32), mut start: f32, mut len: f32) -> Painter {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (r, straight) = (h / 2.0, w - h);
    let sides = [straight, PI * r, straight, PI * r];
    let mut first = true;
    // A piece that starts on the last side ends at most on the one before it.
    for side in (0..4).cycle().take(8) {
        if start >= sides[side] {
            start -= sides[side];
            continue;
        }
        let take = (sides[side] - start).min(len);
        if side % 2 == 0 {
            let (from, to, y) = if side == 0 {
                (x + r + start, x + r + start + take, y)
            } else {
                (x + r + straight - start, x + r + straight - start - take, y + h)
            };
            if first {
                p = p.move_to(from, y);
            }
            p = p.line_to(to, y);
        } else {
            let (cx, top) = if side == 1 { (x + r + straight, -FRAC_PI_2) } else { (x + r, FRAC_PI_2) };
            let (from, to) = (top + start / r, top + (start + take) / r);
            if first {
                p = p.move_to(cx + r * from.cos(), y + r + r * from.sin());
            }
            p = p.arc(cx, y + r, r, from, to);
        }
        (first, start) = (false, 0.0);
        len -= take;
        if len <= 0.001 {
            break;
        }
    }
    p
}

/// The length of the pill's edge `inset` inside it, for a pill `w` by `h`.
fn lap(w: f32, h: f32, inset: f32) -> f32 {
    2.0 * (w - h) + std::f32::consts::PI * (h - 2.0 * inset)
}

/// The light that runs round the edge of a pill of `size`: a comet of the colour `glow` names
/// along the border, and a halo outside it as strong as `level` (the voice, 0 to 1; `None`:
/// nothing to show). With reduced motion the whole border lights, still.
///
/// The comet is the edge stroked in short pieces of one colour, each a little stronger than
/// the one behind it. On Windows each piece is a path of its own ([`piece`]): as dashes of the
/// whole edge, the same pieces cost a fifth more of what the pill takes while dictating.
/// Elsewhere they are dashes whose start an animated value moves, natively. (A conic gradient
/// turned round the pill cost half a processor while dictating.)
fn border_light(
    dims: Signal<(f32, f32)>,
    glow: impl Fn() -> &'static str + 'static,
    level: impl Fn() -> Option<f32> + 'static,
) -> impl IntoElement {
    let still = reduce_motion();
    // Where the dashes of each band start: a lap of its own edge, again and again. On Windows,
    // the part of the lap the comet has left.
    let run: [AnimatedValue; 4] = std::array::from_fn(|_| animated_value(0.0));
    let left = signal(1.0_f32);
    if still {
    } else if cfg!(windows) {
        crate::ui::widgets::every(motion::TRAVEL_HZ, f64::INFINITY, move |ms| {
            left.set(1.0 - (ms / f64::from(LAP_MS)).fract() as f32);
        });
    } else {
        effect(move || {
            let (w, h) = dims.get();
            if w <= 0.0 {
                return;
            }
            for (run, (inset, ..)) in run.into_iter().zip(LIGHT) {
                run.set(lap(w, h, inset));
                let t = Timing::new(LAP_MS, Easing::Linear).frame_rate(motion::AMBIENT_HZ);
                Animation::timing(&run, 0.0, t).looped(None).start();
            }
        });
    }
    let paint = move || {
        let (w, h) = dims.get();
        let p = Painter::new();
        let Some(level) = level() else { return p };
        if w <= 0.0 {
            return p;
        }
        let mut p = p.stroke_color(color(tok(glow())));
        for (run, (inset, width, most, by_voice)) in run.into_iter().zip(LIGHT) {
            let alpha = if by_voice { most * level } else { most };
            if alpha <= 0.01 {
                continue;
            }
            let at = point(px(HALO + inset), px(HALO + inset));
            let edge = bounds(at, size(px(w - 2.0 * inset), px(h - 2.0 * inset)));
            let radius = px(h / 2.0 - inset);
            p = p.line_width(px(width));
            if still {
                p = p.global_alpha(alpha).begin_path().round_rect(edge, radius).stroke();
                continue;
            }
            let lap = lap(w, h, inset);
            // Each piece: where it starts and ends along the comet, and how strong it is.
            // The faint bands outside the border take half the steps: theirs are as small.
            let halve = if by_voice { 2 } else { 1 };
            let (tail_steps, head_steps) = (TAIL_STEPS / halve, HEAD_STEPS / halve);
            let tail = (0..tail_steps).map(|i| {
                let step = TAIL / tail_steps as f32;
                (i as f32 * step, (i + 1) as f32 * step, (i as f32 + 0.5) / tail_steps as f32)
            });
            let head = (0..head_steps).map(|i| {
                let step = HEAD / head_steps as f32;
                let from = TAIL + i as f32 * step;
                (from, from + step, 1.0 - (i as f32 + 0.5) / head_steps as f32)
            });
            if cfg!(windows) {
                let (at, sides, moved) = ((HALO + inset, HALO + inset), (w - 2.0 * inset, h - 2.0 * inset), lap * left.get());
                for (from, to, share) in tail.chain(head) {
                    let start = (from * lap - moved).rem_euclid(lap);
                    p = piece(p.global_alpha(alpha * share).begin_path(), at, sides, start, (to - from) * lap).stroke();
                }
                continue;
            }
            for (from, to, share) in tail.chain(head) {
                let dashes = [px(0.0), px(from * lap), px((to - from) * lap), px((1.0 - to) * lap)];
                p = p
                    .global_alpha(alpha * share)
                    .line_dash(&dashes)
                    .line_dash_offset(&run)
                    .begin_path()
                    .round_rect(edge, radius)
                    .stroke();
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_at_rest_fits_over_the_microphone_and_the_bar_stays_small() {
        let (w, h) = rest_size(true);
        // The microphone's top, from the window's top: the hint, its gap and its edge fit over it.
        let mic_top = h - (UNDER + (PILL_H - MIC_H) / 2.0) - MIC_H;
        assert!(mic_top >= HINT_EDGE + HINT_H + HINT_GAP, "{mic_top}");
        assert!(w >= 2.0 * HINT_EDGE + 200.0, "{w}");
        assert_eq!(rest_size(false), (REST_W, REST_H));
    }

    #[test]
    fn the_card_of_a_text_not_pasted_fits_its_window_with_room_for_its_shadow() {
        assert!(UNPASTED_WINDOW_W >= UNPASTED_W + 2.0 * UNDER);
        assert!(UNPASTED_WINDOW_W >= WIDTH);
        // Closed it shows a few lines, open more, both a whole number of lines.
        assert!(SHUT_LINES < OPEN_LINES);
        assert_eq!(SHUT_LINES.fract(), 0.0);
    }
}
