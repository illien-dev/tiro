//! The floating widget: bars that follow the microphone now (no history scrolling by), the
//! last words heard above them, and a short status or failure under them.

use crate::app::Store;
use crate::dictation::{tail, Phase};
use nsh_core::prelude::*;
use tiro_engine::types::VoiceState;
use tiro_engine::wire::BANDS;

pub const WIDTH: f32 = 440.0;
pub const HEIGHT: f32 = 150.0;
const PILL_W: f32 = 168.0;
const PILL_H: f32 = 44.0;
const BAR_W: f32 = 5.0;
const BAR_BASE: f32 = 4.0;
const BAR_MAX: f32 = 28.0;
/// About three lines of the live text.
const LIVE_CHARS: usize = 150;

pub fn overlay(store: Store) -> impl IntoElement {
    let bars = crate::ui::bars::animated(store);
    let live = move || {
        let s = store.live.get();
        tail(&s, LIVE_CHARS).to_string()
    };
    let show_live = move || {
        store.settings.with(|s| s.live_text) && !store.live.with(|l| l.is_empty())
    };
    let status = move || -> Option<String> {
        if let Some(n) = store.notice.get() {
            return Some(n);
        }
        match (store.phase.get(), store.engine_state.get()) {
            (Phase::Recording, Some(VoiceState::Preparing)) => Some("Cargando modelos…".into()),
            (Phase::Finishing, Some(VoiceState::Polishing)) => Some("Puliendo…".into()),
            (Phase::Finishing, _) => Some("Transcribiendo…".into()),
            _ => None,
        }
    };
    view()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .pb(px(6.0))
        .child(when(show_live, move || {
            view()
                .max_w(px(WIDTH - 20.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .bg(rgba(0x111111e6))
                .child(
                    text(move || live())
                        .text_size(px(13.0))
                        .text_color(rgb(0xf2f2f2)),
                )
        }))
        .child(
            view()
                .w(px(PILL_W))
                .h(px(PILL_H))
                .rounded(px(PILL_H / 2.0))
                .bg(rgba(0x111111f0))
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .child(
                    (0..BANDS)
                        .map(move |i| {
                            view()
                                .w(px(BAR_W))
                                .rounded(px(BAR_W / 2.0))
                                .bg(rgb(0xffffff))
                                .h(move || {
                                    let v = bars.with(|b| b[i]);
                                    px(BAR_BASE + (BAR_MAX - BAR_BASE) * v)
                                })
                        })
                        .collect::<Vec<_>>(),
                ),
        )
        .child(when(move || status().is_some(), move || {
            view()
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .bg(rgba(0x111111e6))
                .child(
                    text(move || status().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(rgb(0xd0d0d0)),
                )
        }))
}
