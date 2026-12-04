//! The floating review after a dictation: the text, editable, where it will go, and Insert or
//! Copy, each with its keys. A change can be dictated over the text: while it is heard and
//! made the review takes no other order, and once made it plays where it fell
//! ([`crate::ui::change`]); the arrows undo and redo the changes. Esc or the close button
//! discard the text (it stays in the history).

use crate::app::{self, App, Review};
use crate::dictation::Phase;
use crate::lang::{tr, trf};
use crate::settings::Polish;
use crate::ui::change;
use crate::ui::widgets::{MONO, Variant, btn, btn_keys, icon, icon_btn, icons, key_label, keycap, label, motion, rise, tok};
use crate::voice::Piece;
use nsh_base::{button, input, theme};
use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;

pub const WIDTH: f32 = 520.0;
pub const HEIGHT: f32 = 330.0;

/// The review's keys as people read them on this system.
const fn keys(win: &'static str, mac: &'static str) -> &'static str {
    if cfg!(target_os = "macos") { mac } else { win }
}
const INSERT: &str = keys("Ctrl ↵", "⌘ ↩");
const COPY: &str = keys("Ctrl ⇧ C", "⌘ ⇧ C");
const UNDO: &str = keys("Ctrl Z", "⌘ Z");
const REDO: &str = keys("Ctrl ⇧ Z", "⌘ ⇧ Z");

pub fn review(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c, d, e, u, r) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let mode = move || match store.settings.with(|s| s.polish) {
        Polish::Off => tr("SIN PULIR"),
        Polish::Clean => tr("LIMPIO"),
        Polish::Format => tr("CON FORMATO"),
    };
    // A change is being dictated, made or played: nothing else is done meanwhile but close.
    let busy = move || store.editing.get() || store.change.with(|c| c.is_some());

    // Where the window is, for the widget to sit under it while a change is dictated.
    let window = current_window();
    effect(move || {
        if let Some(state) = window.state() {
            store.review_frame.set(Some(state.bounds));
        }
    });

    // The change made, played over the text.
    let pieces = signal(Vec::<Piece>::new());
    let frame = signal(None::<change::Frame>);
    let owner = Owner::current();
    effect(move || {
        let Some((before, after)) = store.change.get() else {
            frame.set(None);
            return;
        };
        let played = crate::voice::changes(&before, &after).and_then(|p| change::first(&p).map(|f| (p, f)));
        match played {
            Some((p, f)) if !reduce_motion() => {
                pieces.set(p);
                frame.set(Some(f));
                change::play(store, pieces, frame, f, owner.clone());
            }
            // Nothing to show where, or still motion asked: the text is there at once.
            _ => store.change.set(None),
        }
    });
    let playing = move || frame.with(|f| f.is_some());

    let voice_keys = move || store.settings.with(|s| key_label(&s.shortcut));
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            text(tr("Tu dictado"))
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(view().flex_1())
        .child(label(mode))
        .child(
            button()
                .on_press(move || app::review(&a, Review::Discard))
                .accessibility_label(tr("Cerrar (Esc)"))
                .disabled(busy)
                .disabled_style(|s| s.opacity(0.35))
                .cursor_pointer()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .h(px(28.0))
                .ml(px(4.0))
                .mr(px(-6.0))
                .pl(px(5.0))
                .pr(px(6.0))
                .rounded(px(14.0))
                .transition_all()
                .duration(motion::FAST)
                .hover(|s| s.bg(theme().secondary))
                .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
                // While a change is going on Esc applies it, so the key is not shown here.
                .child(when(move || !busy(), || keycap("Esc", false)))
                .child(icon(icons::CLOSE, 16.0, || theme().muted_foreground)),
        );

    let field = move || input()
        .multiline(true)
        .value(move || store.review.get())
        .on_change(move |t: &str| store.review.set(t.to_owned()))
        .disabled(busy)
        .flex_1()
        .p(px(12.0))
        .pb(px(46.0))
        .text_size(px(15.0))
        .rounded(px(14.0))
        .bg(move || theme().muted)
        .border_1()
        .border_color(move || theme().border)
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.border_color(theme().input))
        .focus(|s| s.border_color(theme().muted_foreground))
        .text_color(move || theme().foreground);
    let played = move || view()
        .flex_1()
        .p(px(12.0))
        .rounded(px(14.0))
        .bg(move || theme().muted)
        .border_1()
        .border_color(move || tok("edit"))
        .child(dynamic(move || {
            let shown = frame.get().map(|f| pieces.with(|p| change::segs(p, f))).unwrap_or_default();
            change::view_of(shown)
        }));
    // The way to dictate a change, in the box it changes, with its keys.
    let voice = move || {
        let e = e.clone();
        button()
        .on_press(move || app::start_edit(&e))
        .accessibility_label(tr("Cambiar por voz"))
        .cursor_pointer()
        .absolute()
        .right(px(8.0))
        .bottom(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .h(px(30.0))
        .pl(px(10.0))
        .pr(px(5.0))
        .rounded(px(15.0))
        .bg(move || theme().secondary)
        .border_1()
        .border_color(move || theme().input)
        .transition_all()
        .duration(motion::FAST)
        .hover(|s| s.bg(tok("hover")).border_color(theme().muted_foreground))
        .active(|s| s.scale(0.96))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
        .child(icon(icons::MIC, 15.0, || theme().foreground))
        .child(text(tr("Cambiar por voz")).text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(move || theme().foreground))
        .child(keycap(voice_keys, false))
    };
    let text_box = view()
        .flex_1()
        .relative()
        .child(when(move || !playing(), field))
        .child(when(playing, played))
        .child(when(move || !busy(), voice));

    view().flex_1().bg(move || theme().popover).child(rise(
        0.0,
        view()
            .flex_1()
            .p(px(20.0))
            .gap(px(14.0))
            .child(header)
            .child(text_box)
            .child(
                text(move || match (store.editing.get(), store.phase.get(), store.target_name.get(), store.review_then.get()) {
                    (true, Phase::Recording, ..) => {
                        tr("Di el cambio: «hazlo más corto», «cambia martes por jueves»…").to_string()
                    }
                    (true, ..) => tr("Aplicando el cambio…").to_string(),
                    _ if playing() => tr("Aplicando el cambio…").to_string(),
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
                    .child(btn_keys(tr("Insertar"), INSERT, Variant::Primary, busy, move || app::review(&c, Review::Insert)))
                    .child(btn_keys(tr("Copiar"), COPY, Variant::Outline, busy, move || app::review(&b, Review::Copy)))
                    .child(when(move || store.review_other.with(|o| o.is_some()) && !busy(), move || {
                        let d = d.clone();
                        btn(move || tr(store.review_swap.get()), Variant::Ghost, false, move || app::swap_raw(&d))
                    }))
                    .child(view().flex_1())
                    .child(icon_btn(
                        icons::UNDO,
                        tr("Deshacer cambio"),
                        UNDO,
                        move || busy() || !store.can_undo.get(),
                        move || app::step_change(&u, true),
                    ))
                    .child(icon_btn(
                        icons::REDO,
                        tr("Rehacer cambio"),
                        REDO,
                        move || busy() || !store.can_redo.get(),
                        move || app::step_change(&r, false),
                    )),
            )
            .child(
                text(move || {
                    if store.editing.get() {
                        tr("Mientras corriges: Esc aplica el cambio")
                    } else {
                        tr("Esc o × cierran · el dictado queda en el historial")
                    }
                })
                .font_family(MONO)
                .text_size(px(11.0))
                .text_color(move || theme().muted_foreground),
            ),
    ).flex_1())
}
