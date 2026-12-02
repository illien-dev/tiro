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
        .border_color(move || tok("widget-border"))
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

    // The light that runs round the pill's edge, drawn over its border and outside it, where
    // it shines as strong as the voice is loud.
    let size = signal((0.0_f32, 0.0_f32));
    let light = border_light(size, move || {
        if recording() {
            Some(bars.get().into_iter().fold(0.0, f32::max))
        } else if store.phase.get() == Phase::Finishing {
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

/// How far outside the pill its light shines.
const HALO: f32 = 6.0;
/// One lap of the light round the pill.
const LAP_MS: f32 = 2400.0;

/// The light that runs round the edge of a pill of `size`: a comet of `widget-glow` along the
/// border, turned natively, and a halo outside it as strong as `level` (the voice, 0 to 1;
/// `None`: nothing to show). With reduced motion the whole border lights, still.
fn border_light(dims: Signal<(f32, f32)>, level: impl Fn() -> Option<f32> + 'static) -> impl IntoElement {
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
        let glow = color(tok("widget-glow"));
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
