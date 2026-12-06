//! The notice of a newer version of Tiro: a window of its own in the corner of the screen
//! (bottom right on Windows, over the taskbar; top right on macOS, under the menu bar), in the
//! floating widget's colours. It takes clicks but never the focus, so the app the owner writes
//! in keeps it. It offers the restart now or later, for a time the owner chooses; left alone
//! for a while or closed, it comes back in 15 minutes. On macOS it also says Tiro is closing while
//! the new version takes its place.

use crate::app::App;
use crate::lang::{tr, trf};
use crate::update::{self, DAY, HOUR, SOON, Update};
use crate::ui::widgets::{MONO, icon, icons, meter_bar, motion, tok, widget_mark};
use nsh_base::button;
use nsh_core::desktop::WindowFrame;
use nsh_core::element::desktop::{current_window, displays};
use nsh_core::prelude::*;
use std::time::Duration;

pub const WIDTH: f32 = 384.0;
/// The window's height in each of its states.
const IDLE_H: f32 = 214.0;
const MENU_H: f32 = 344.0;
const SNOOZED_H: f32 = 150.0;
const CLOSING_H: f32 = 150.0;
/// The gap to the edges of the screen.
const EDGE: f32 = 16.0;
/// A notice nobody answers is put away after this, until `SOON`.
const UNANSWERED: Duration = Duration::from_secs(30);
/// How long the notice says when it will come back before it goes.
const SAID: Duration = Duration::from_millis(3500);

/// The choices of "later": what the menu says and how long it waits.
const LATER: [(&str, u64); 4] = [("En 1 hora", HOUR), ("En 4 horas", 4 * HOUR), ("Mañana", DAY), ("En 1 semana", 7 * DAY)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Menu,
    /// Put away for the chosen time: says so, then goes.
    Snoozed(u64),
}

/// Where the window goes when it is `height` tall: in the corner of the primary display's
/// visible area, the one nearest the taskbar on Windows and the menu bar on macOS.
pub fn frame(height: f32) -> Option<WindowFrame> {
    let b = displays().into_iter().find(|d| d.primary)?.visible_bounds;
    let y = if cfg!(target_os = "macos") { b.origin.y + px(EDGE) } else { b.origin.y + b.size.height - px(height + EDGE) };
    Some(WindowFrame {
        x: Some(b.origin.x + b.size.width - px(WIDTH + EDGE)),
        y: Some(y),
        width: Some(px(WIDTH)),
        height: Some(px(height)),
        animated: None,
    })
}

/// What the notice's time "later" says once chosen.
fn when_text(after: u64) -> &'static str {
    match after {
        HOUR => tr("Te lo recuerdo en 1 hora."),
        h if h == 4 * HOUR => tr("Te lo recuerdo en 4 horas."),
        DAY => tr("Te lo recuerdo mañana."),
        _ => tr("Te lo recuerdo en una semana."),
    }
}

pub fn notice(app: App) -> impl IntoElement {
    let store = app.store;
    let state = signal(State::Idle);
    let closing = move || store.installing.get();
    let window = current_window();
    effect(move || {
        let height = match (closing(), state.get()) {
            (true, _) => CLOSING_H,
            (_, State::Idle) => IDLE_H,
            (_, State::Menu) => MENU_H,
            (_, State::Snoozed(_)) => SNOOZED_H,
        };
        if let Some(f) = frame(height) {
            window.set_bounds(f);
        }
    });
    // Each time it comes it starts over; unanswered, it goes for 15 minutes (a menu open is an
    // answer under way). A timer of an earlier showing does nothing.
    let shown = signal(0u32);
    let a = app.clone();
    effect(move || {
        if !store.prompt.get() {
            return;
        }
        untracked(|| {
            state.set(State::Idle);
            let this = shown.get() + 1;
            shown.set(this);
            let a = a.clone();
            set_timeout(UNANSWERED, move || {
                let waiting = shown.get_untracked() == this && state.get_untracked() == State::Idle;
                if waiting && !store.installing.get_untracked() && store.prompt.get_untracked() {
                    update::snooze(&a, SOON);
                }
            });
        });
    });
    let version = move || {
        store.update.with(|u| match u {
            Update::Ready { version, .. } | Update::Available { version, .. } => version.clone(),
            _ => String::new(),
        })
    };
    let ready = move || store.update.with(|u| matches!(u, Update::Ready { .. }));
    let later = {
        let app = app.clone();
        move |after: u64| {
            let app = app.clone();
            move || {
                state.set(State::Snoozed(after));
                let app = app.clone();
                set_timeout(SAID, move || update::snooze(&app, after));
            }
        }
    };
    let (a1, a2) = (app.clone(), app.clone());

    let head = move || {
        let a = a2.clone();
        view()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(widget_mark(30.0))
            .child(
                text(move || if closing() { tr("TIRO · ACTUALIZANDO") } else if ready() { tr("TIRO · ACTUALIZACIÓN LISTA") } else { tr("TIRO · VERSIÓN NUEVA") })
                    .flex_1()
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-muted")),
            )
            .child(when(move || !closing(), move || {
                let a = a.clone();
                quiet(icon(icons::CLOSE, 14.0, move || tok("widget-muted")), tr("Cerrar: te lo recuerdo en 15 minutos"), 32.0, 32.0, move || {
                    update::snooze(&a, SOON)
                })
            }))
    };

    let idle = move || {
        let (a, menu) = (a1.clone(), move || state.set(State::Menu));
        let st = a.store;
        view()
            .gap(px(12.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        text(move || if ready() { trf("Tiro {} está lista", &[&version()]) } else { trf("Tiro {} ya salió", &[&version()]) })
                            .text_size(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || tok("widget-fg")),
                    )
                    .child(chip(move || format!("{} → {}", env!("CARGO_PKG_VERSION"), version()))),
            )
            .child(
                text(move || {
                    if ready() {
                        tr("Ya está descargada. Tarda unos segundos y Tiro se vuelve a abrir solo.")
                    } else {
                        tr("Esta copia de Tiro no se actualiza sola: la nueva se descarga desde su página.")
                    }
                })
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(move || tok("widget-muted")),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(primary(move || update::button(&st), {
                        let a = a.clone();
                        // Not offered again before tomorrow, whatever the button does: a page
                        // opened, or a restart that waits for a dictation to end.
                        move || {
                            update::snooze(&a, DAY);
                            update::act(&a)
                        }
                    }))
                    .child(secondary(
                        false,
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(text(tr("Más tarde")).text_size(px(14.0)).text_color(move || tok("widget-fg")))
                            .child(icon(icons::DOWN, 12.0, move || tok("widget-fg"))),
                        menu,
                    )),
            )
    };

    let menu = move || {
        let later = later.clone();
        let choices = view().gap(px(6.0)).children(LATER.map(|(name, after)| {
            secondary(true, text(tr(name)).flex_1().text_size(px(14.0)).text_color(move || tok("widget-fg")), later(after))
        }));
        view()
            .gap(px(6.0))
            .child(
                text(tr("¿Cuándo te lo recuerdo?"))
                    .pb(px(4.0))
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || tok("widget-fg")),
            )
            .child(choices)
            .child(
                view().flex_row().child(quiet(
                    text(tr("← Volver")).text_size(px(13.0)).text_color(move || tok("widget-muted")),
                    tr("Volver"),
                    0.0,
                    36.0,
                    move || state.set(State::Idle),
                )),
            )
    };

    let snoozed = move || {
        view()
            .gap(px(6.0))
            .child(
                text(move || match state.get() {
                    State::Snoozed(after) => when_text(after),
                    _ => "",
                })
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || tok("widget-fg")),
            )
            .child(
                text(tr("Mientras tanto, la versión nueva espera en el panel de Tiro y en el menú de la bandeja."))
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(move || tok("widget-muted")),
            )
    };

    let closing_view = move || {
        view()
            .gap(px(10.0))
            .child(
                text(move || trf("Instalando Tiro {}…", &[&version()]))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || tok("widget-fg")),
            )
            .child(meter_bar(|| 0.6, || false, || true, true))
            .child(
                text(tr("Tiro se cierra unos segundos y se abre solo."))
                    .text_size(px(12.0))
                    .text_color(move || tok("widget-muted")),
            )
    };

    view().flex_1().child(
        view()
            .flex_1()
            .p(px(18.0))
            .gap(px(14.0))
            .rounded(px(22.0))
            .border_1()
            .border_color(move || tok("widget-border"))
            .bg(move || tok("widget"))
            .child(head())
            .child(when(move || closing(), closing_view))
            .child(when(move || !closing() && state.get() == State::Idle, idle))
            .child(when(move || !closing() && state.get() == State::Menu, menu))
            .child(when(move || !closing() && matches!(state.get(), State::Snoozed(_)), snoozed)),
    )
}

/// The version jump, small and in mono.
fn chip(t: impl Fn() -> String + 'static) -> impl IntoElement {
    text(t)
        .font_family(MONO)
        .text_size(px(11.0))
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(10.0))
        .bg(move || tok("widget-button"))
        .text_color(move || tok("widget-fg"))
}

/// The notice's main action, in the app's light.
pub(crate) fn primary(label: impl Fn() -> &'static str + 'static, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .cursor_pointer()
        .flex_1()
        .h(px(44.0))
        .rounded(px(14.0))
        .items_center()
        .justify_center()
        .bg(move || theme_primary())
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.bg(tok("primary-hover")))
        .active(|s| s.scale(0.97))
        .child(text(label).text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(|| nsh_base::theme().primary_foreground))
}

fn theme_primary() -> AdaptiveColor {
    nsh_base::theme().primary
}

/// A second action, on the widget's button colour; `wide` takes the whole row, its content
/// at the start.
pub(crate) fn secondary(wide: bool, content: impl IntoElement, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .cursor_pointer()
        .h(px(44.0))
        .px(px(14.0))
        .rounded(px(14.0))
        .flex_row()
        .items_center()
        .when(wide, |b| b.w_full().justify_start())
        .when(!wide, |b| b.justify_center())
        .bg(move || tok("widget-button"))
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.bg(tok("widget-button-hover")))
        .active(|s| s.scale(0.97))
        .child(content)
}

/// An action with no surface until hovered: closing, going back. `w` 0 is as wide as its
/// content.
fn quiet(content: impl IntoElement, name: &'static str, w: f32, h: f32, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(name)
        .cursor_pointer()
        .h(px(h))
        .when(w > 0.0, |b| b.w(px(w)))
        .px(px(4.0))
        .rounded(px(10.0))
        .items_center()
        .justify_center()
        .hover(|s| s.bg(tok("widget-button")))
        .child(content)
}
