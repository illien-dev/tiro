//! The floating review after a dictation: the text, editable, and Insert, Copy or Discard.

use crate::app::{self, App, Review};
use crate::ui::widgets::{btn, note};
use nsh_base::{input, theme};
use nsh_core::prelude::*;

pub const WIDTH: f32 = 480.0;
pub const HEIGHT: f32 = 280.0;

pub fn review(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    view()
        .flex_1()
        .p(px(16.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(move || theme().border)
        .gap(px(12.0))
        .bg(move || theme().background)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text("Tu dictado")
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(view().flex_1())
                .child(note(move || match store.target_name.get() {
                    Some(name) => format!("Se insertará en: {}", crate::dictation::tail(&name, 48)),
                    None => "Sin destino: se copiará al portapapeles".to_string(),
                })),
        )
        .child(
            input()
                .multiline(true)
                .value(move || store.review.get())
                .on_change(move |t: &str| store.review.set(t.to_owned()))
                .flex_1()
                .p(px(10.0))
                .text_size(px(14.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(move || theme().input)
                .text_color(move || theme().foreground),
        )
        .child(note(if cfg!(target_os = "macos") {
            "⌘↩ inserta · Esc descarta (queda en el historial)"
        } else {
            "Ctrl+Enter inserta · Esc descarta (queda en el historial)"
        }))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(view().flex_1())
                .child(btn("Descartar", false, move || app::review(&a, Review::Discard)))
                .child(btn("Copiar", false, move || app::review(&b, Review::Copy)))
                .child(btn("Insertar", true, move || app::review(&c, Review::Insert))),
        )
}
