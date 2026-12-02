//! The floating review after a dictation: the text, editable, where it will go, and
//! Insert, Copy or Discard.

use crate::lang::{tr, trf};
use crate::app::{self, App, Review};
use crate::dictation::Phase;
use crate::settings::Polish;
use crate::ui::widgets::{Variant, btn, label, motion, rise};
use nsh_base::{input, theme};
use nsh_core::prelude::*;

pub const WIDTH: f32 = 460.0;
pub const HEIGHT: f32 = 330.0;

pub fn review(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c, d, e) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let mode = move || match store.settings.with(|s| s.polish) {
        Polish::Off => tr("SIN PULIR"),
        Polish::Clean => tr("LIMPIO"),
        Polish::Format => tr("CON FORMATO"),
    };
    view().flex_1().bg(move || theme().popover).child(rise(
        0.0,
        view()
            .flex_1()
            .p(px(20.0))
            .gap(px(14.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .child(
                        text(tr("Tu dictado"))
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                    )
                    .child(view().flex_1())
                    .child(when(move || !store.editing.get(), move || {
                        let e = e.clone();
                        // The shortcut does the same: over a text under review it dictates a change.
                        btn(tr("Cambiar por voz"), Variant::Ghost, false, move || app::start_edit(&e))
                    }))
                    .child(label(mode)),
            )
            .child(
                input()
                    .multiline(true)
                    .value(move || store.review.get())
                    .on_change(move |t: &str| store.review.set(t.to_owned()))
                    .flex_1()
                    .p(px(12.0))
                    .text_size(px(15.0))
                    .rounded(px(14.0))
                    .bg(move || theme().muted)
                    .border_1()
                    .border_color(move || theme().border)
                    .transition_colors()
                    .duration(motion::FAST)
                    .hover(|s| s.border_color(theme().input))
                    .focus(|s| s.border_color(theme().muted_foreground))
                    .text_color(move || theme().foreground),
            )
            .child(
                text(move || match (store.editing.get(), store.phase.get(), store.target_name.get(), store.review_then.get()) {
                    (true, Phase::Recording, ..) => {
                        tr("Di el cambio: «hazlo más corto», «cambia martes por jueves»…").to_string()
                    }
                    (true, ..) => tr("Aplicando el cambio…").to_string(),
                    (_, _, Some(name), Some(key)) => {
                        trf("Se insertará en: {} · después, {}", &[&crate::dictation::tail(&name, 36), &key.name()])
                    }
                    (_, _, Some(name), None) => trf("Se insertará en: {}", &[&crate::dictation::tail(&name, 48)]),
                    (_, _, None, _) => tr("Sin destino: se copiará al portapapeles").to_string(),
                })
                .text_size(px(12.5))
                .text_color(move || theme().muted_foreground),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(btn(tr("Insertar"), Variant::Primary, true, move || app::review(&c, Review::Insert)))
                    .child(btn(tr("Copiar"), Variant::Outline, false, move || app::review(&b, Review::Copy)))
                    .child(when(move || store.review_other.with(|o| o.is_some()), move || {
                        let d = d.clone();
                        btn(
                            move || tr(store.review_swap.get()),
                            Variant::Ghost,
                            false,
                            move || app::swap_raw(&d),
                        )
                    }))
                    .child(btn(tr("Descartar"), Variant::Ghost, false, move || app::review(&a, Review::Discard))),
            )
            .child(label(if cfg!(target_os = "macos") {
                tr("⌘↩ inserta · Esc descarta (queda en el historial)")
            } else {
                tr("Ctrl+Enter inserta · Esc descarta (queda en el historial)")
            })),
    ).flex_1())
}
