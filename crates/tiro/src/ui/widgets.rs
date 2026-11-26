//! The few controls the windows share, drawn with the theme's tokens.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// A button; `primary` fills it with the accent colour.
pub fn btn(label: impl Into<SharedString>, primary: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .h(px(34.0))
        .px(px(14.0))
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(move || if primary { theme().primary } else { theme().secondary })
        .active(|s| s.opacity(0.8))
        .hover(|s| s.opacity(0.92))
        .child(text(label.into()).text_size(px(13.0)).text_color(move || {
            if primary {
                theme().primary_foreground
            } else {
                theme().secondary_foreground
            }
        }))
}

/// One of several choices, side by side; the chosen one is filled.
pub fn segmented<T: Copy + PartialEq + 'static>(
    choices: Vec<(T, &'static str)>,
    current: impl Fn() -> T + Copy + 'static,
    on_pick: impl Fn(T) + 'static,
) -> impl IntoElement {
    let on_pick = std::rc::Rc::new(on_pick);
    view()
        .flex_row()
        .gap(px(4.0))
        .p(px(3.0))
        .rounded(px(9.0))
        .bg(move || theme().muted)
        .child(
            choices
                .into_iter()
                .map(move |(value, label)| {
                    let on_pick = on_pick.clone();
                    button()
                        .on_press(move || on_pick(value))
                        .h(px(30.0))
                        .px(px(12.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(7.0))
                        .bg(move || {
                            if current() == value {
                                theme().background
                            } else {
                                theme().muted
                            }
                        })
                        .child(text(label).text_size(px(13.0)).text_color(move || {
                            if current() == value {
                                theme().foreground
                            } else {
                                theme().muted_foreground
                            }
                        }))
                })
                .collect::<Vec<_>>(),
        )
}

/// A switch: a pill with a knob.
pub fn toggle(on: impl Fn() -> bool + Copy + 'static, flip: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(flip)
        .accessibility_label("switch")
        .w(px(40.0))
        .h(px(22.0))
        .p(px(3.0))
        .rounded(px(11.0))
        .flex_row()
        .justify_start()
        .bg(move || if on() { theme().primary } else { theme().input })
        .child(
            view()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(8.0))
                .ml(move || if on() { px(18.0) } else { px(0.0) })
                .bg(move || theme().background),
        )
}

/// A titled block of the dashboard.
pub fn card(title: &'static str, body: impl IntoElement) -> impl IntoElement {
    view()
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            text(title)
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().card_foreground),
        )
        .child(body)
}

/// A line of secondary text.
pub fn note(t: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(t)
        .text_size(px(12.5))
        .text_color(move || theme().muted_foreground)
}

/// A setting: its label and explanation on the left, its control on the right.
pub fn row(label: &'static str, help: &'static str, control: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(text(label).text_size(px(13.5)).text_color(move || theme().foreground))
                .child(note(help)),
        )
        .child(control)
}

/// `ctrl+alt+space` as people read it.
pub fn key_label(keys: &str) -> String {
    keys.split('+')
        .map(|k| match k {
            "ctrl" => "Ctrl",
            "alt" => if cfg!(target_os = "macos") { "⌥" } else { "Alt" },
            "cmd" => "⌘",
            "shift" => "Shift",
            "space" => "Espacio",
            other => other,
        }
        .to_string())
        .collect::<Vec<_>>()
        .join("+")
}
