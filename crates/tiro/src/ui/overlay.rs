//! The floating widget, in the look the app is not wearing (dark on a light app, light on a
//! dark one: the `widget-*` tokens of `theme.json`), so it stands out on any desktop: a small pill with Tiro's mark, the voice as a matrix of dots
//! that follows the microphone now (no history scrolling by), the time, and the stop button.
//! While the text is made it says so in the pill; a failure shows under it.

use crate::lang::{tr, trf};
use crate::app::{self, App};
use crate::dictation::Phase;
use crate::ui::widgets::{MONO, dot_matrix, float, mark, motion, rise, tok};
use crate::ui::widgets::key_label;
use nsh_base::{button, tooltip};
use nsh_core::prelude::*;
use std::time::Duration;
use tiro_engine::types::VoiceState;

pub const WIDTH: f32 = 380.0;
/// The pill, one line over it and room under it for its glow; the stop button's tooltip is a
/// popup of its own.
pub const HEIGHT: f32 = 84.0;
const PILL_H: f32 = 32.0;
/// The side of Tiro's mark at the start of the pill.
const MARK: f32 = 20.0;

pub fn overlay(app: App) -> impl IntoElement {
    let store = app.store;
    let bars = crate::ui::bars::animated(store);
    let recording = move || store.phase.get() == Phase::Recording;
    // What the pill says instead of the time: the models loading, the text being made.
    let doing = move || -> Option<&'static str> {
        match (store.phase.get(), store.engine_state.get()) {
            (Phase::Recording, Some(VoiceState::Preparing)) => Some(tr("Cargando modelos…")),
            (Phase::Finishing, Some(VoiceState::Polishing)) => Some(tr("Puliendo…")),
            (Phase::Finishing, _) => Some(tr("Transcribiendo…")),
            _ => None,
        }
    };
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
        .h(px(PILL_H))
        .pl(px((PILL_H - MARK) / 2.0))
        .pr(move || if recording() { px(4.0) } else { px(14.0) })
        .rounded(px(PILL_H / 2.0))
        .bg(move || tok("widget"))
        .border_1()
        .border_color(move || tok(if recording() { "widget-rec" } else { "widget-border" }))
        .shadow_lg()
        // Always there, so the pill says whose it is.
        .child(mark(MARK))
        .child(dot_matrix(bars, 5, 2.5, 2.0, true))
        .child(when(
            move || doing().is_some(),
            move || {
                text(move || doing().unwrap_or_default())
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-fg"))
                    .when(!reduce_motion(), |t| t.animation(crate::ui::widgets::pulse(1600.0, 0.0)))
            },
        ))
        .child(when(
            move || recording() && doing().is_none(),
            move || {
                text(clock)
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-muted"))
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

    // A red glow behind the pill, as strong as the voice is loud, so the eye finds the pill
    // among other windows: one static shadow whose opacity follows the loudest band.
    let rec = nsh_core::Color::from(color(tok("widget-rec")));
    let glow = view()
        .absolute()
        .size_full()
        .rounded(px(PILL_H / 2.0))
        .shadow([
            BoxShadow { spread: px(1.5), color: rec, ..Default::default() },
            BoxShadow { blur: px(14.0), spread: px(2.0), color: rec, ..Default::default() },
        ])
        .opacity(move || if recording() { bars.get().into_iter().fold(0.0, f32::max) } else { 0.0 });
    let pill = view().child(glow).child(pill);

    view()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .pb(px(16.0))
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
        .child(rise(0.0, float(pill)))
}
