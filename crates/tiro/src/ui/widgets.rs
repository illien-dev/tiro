//! The app's styled controls and its motion, drawn with the theme's tokens (`theme.json`):
//! the "Matriz" look, graphite and dots. Every window is built from these.

use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::rc::Rc;
use tiro_engine::wire::BANDS;

/// Motion tokens: how long and on which curve things move.
pub mod motion {
    /// Hover washes and presses.
    pub const FAST: f32 = 150.0;
    /// A switch's knob, a chosen segment.
    pub const BASE: f32 = 250.0;
    /// A block appearing.
    pub const ENTER: f32 = 600.0;
    /// Out of the way fast, settling softly.
    pub const OUT: (f32, f32, f32, f32) = (0.2, 0.8, 0.2, 1.0);
    /// What a looping, ambient animation asks of the display at most: they never need 120 Hz.
    pub const AMBIENT_HZ: f32 = 30.0;
}

/// The monospaced face of labels and numbers: one every system has, so no font ships.
pub const MONO: &str = if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" };

/// A colour of the app's own (`rec`, `ok`, `dot-on`…), from the theme file.
pub fn tok(name: &'static str) -> AdaptiveColor {
    let t = theme();
    t.color(name).unwrap_or(t.foreground)
}

fn bezier() -> Easing {
    let (a, b, c, d) = motion::OUT;
    Easing::Bezier(a, b, c, d)
}

/// Fades to half and back forever, `delay_ms` late: a live dot, a quiet matrix.
pub fn pulse(period_ms: f32, delay_ms: f32) -> KeyframeAnimation {
    KeyframeAnimation::new(Keyframes::Pulse)
        .duration(period_ms)
        .delay(delay_ms)
        .easing([0.4, 0.0, 0.6, 1.0])
        .frame_rate(motion::AMBIENT_HZ)
}

/// `child`, rising into place `delay_ms` after it appears (still when the system asks for
/// reduced motion).
pub fn rise(delay_ms: f32, child: impl IntoElement) -> View {
    let still = reduce_motion();
    let opacity = animated_value(if still { 1.0 } else { 0.0 });
    let y = animated_value(if still { 0.0 } else { 10.0 });
    if !still {
        spawn(async move {
            next_frame().await;
            let mut t = Timing::new(motion::ENTER, bezier());
            t.delay_ms = delay_ms;
            Animation::parallel([Animation::timing(&opacity, 1.0, t), Animation::timing(&y, 0.0, t)])
                .start();
        });
    }
    view().bind_opacity(&opacity).bind_translate_y(&y).child(child)
}

/// `child`, drifting up and down by two points, slowly, forever.
pub fn float(child: impl IntoElement) -> View {
    let y = animated_value(0.0);
    if !reduce_motion() {
        spawn(async move {
            next_frame().await;
            let t = Timing::new(2200.0, Easing::EaseInOut).frame_rate(motion::AMBIENT_HZ);
            Animation::sequence([Animation::timing(&y, -2.0, t), Animation::timing(&y, 0.0, t)])
                .looped(None)
                .start();
        });
    }
    view().bind_translate_y(&y).child(child)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The one action that matters: light on graphite.
    Primary,
    /// A second action: an outline.
    Outline,
    /// A quiet action: text only until hovered.
    Ghost,
}

/// A pill button with its hover, press and focus. `wide` lets it take the free width.
pub fn btn(
    label: impl IntoReactive<SharedString>,
    variant: Variant,
    wide: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    button()
        .on_press(on_press)
        .cursor_pointer()
        .h(px(40.0))
        .px(px(18.0))
        .items_center()
        .justify_center()
        .rounded(px(20.0))
        .border_1()
        .when(wide, |b| b.flex_1())
        .border_color(move || match variant {
            Variant::Outline => theme().input,
            _ => tok("clear"),
        })
        .bg(move || match variant {
            Variant::Primary => theme().primary,
            Variant::Outline | Variant::Ghost => tok("clear"),
        })
        .transition_all()
        .duration(motion::FAST)
        .ease_out()
        .hover(move |s| match variant {
            Variant::Primary => s.bg(tok("primary-hover")).translate_y(px(-1.0)),
            Variant::Outline => s.bg(tok("hover")).border_color(theme().muted_foreground),
            Variant::Ghost => s.bg(theme().secondary),
        })
        .active(|s| s.scale(0.96))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            text(label)
                .text_size(px(13.5))
                .font_weight(if variant == Variant::Primary { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(move || match variant {
                    Variant::Primary => theme().primary_foreground,
                    Variant::Ghost => theme().muted_foreground,
                    _ => theme().foreground,
                }),
        )
}

/// One of several choices, side by side; the chosen one is lit, and the light slides.
pub fn segmented<T: Copy + PartialEq + 'static>(
    choices: Vec<(T, &'static str)>,
    current: impl Fn() -> T + Copy + 'static,
    on_pick: impl Fn(T) + 'static,
) -> impl IntoElement {
    let on_pick = Rc::new(on_pick);
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(18.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().muted)
        .child(
            choices
                .into_iter()
                .map(move |(value, label)| {
                    let on_pick = on_pick.clone();
                    let on = move || current() == value;
                    button()
                        .on_press(move || on_pick(value))
                        .cursor_pointer()
                        .h(px(30.0))
                        .px(px(12.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(15.0))
                        .bg(move || if on() { theme().primary } else { theme().muted })
                        .transition_colors()
                        .duration(motion::BASE)
                        .hover(move |s| if on() { s } else { s.bg(theme().secondary) })
                        .active(|s| s.scale(0.97))
                        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
                        .child(text(label).text_size(px(12.5)).text_color(move || {
                            if on() { theme().primary_foreground } else { theme().muted_foreground }
                        }))
                })
                .collect::<Vec<_>>(),
        )
}

/// A switch: a pill whose knob slides.
pub fn toggle(on: impl Fn() -> bool + Copy + 'static, flip: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(flip)
        .cursor_pointer()
        .accessibility_label("switch")
        .w(px(42.0))
        .h(px(24.0))
        .p(px(3.0))
        .rounded(px(12.0))
        .bg(move || if on() { theme().primary } else { theme().input })
        .transition_colors()
        .duration(motion::BASE)
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(9.0))
                .bg(move || if on() { theme().primary_foreground } else { theme().foreground })
                .translate_x(move || if on() { px(18.0) } else { px(0.0) })
                .transition_all()
                .duration(motion::BASE)
                .ease_out(),
        )
}

/// A block of the dashboard with its title; its edge lights up under the pointer.
pub fn card(title: impl IntoReactive<SharedString>, body: impl IntoElement) -> impl IntoElement {
    view()
        .gap(px(14.0))
        .p(px(22.0))
        .rounded(px(22.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .transition_colors()
        .duration(motion::BASE)
        .hover(|s| s.border_color(theme().input))
        .child(
            text(title)
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().card_foreground),
        )
        .child(body)
}

/// A line of secondary text.
pub fn note(t: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(t)
        .text_size(px(13.0))
        .line_height(px(19.0))
        .text_color(move || theme().muted_foreground)
}

/// A small label in capitals and the monospaced face (`DICTADO LOCAL`, `INSERTADO`).
pub fn label(t: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(t)
        .font_family(MONO)
        .text_size(px(11.0))
        .text_color(move || theme().muted_foreground)
}

/// A setting: its label and explanation on the left, its control on the right.
pub fn row(label: &'static str, help: &'static str, control: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(16.0))
        .py(px(4.0))
        .child(
            view()
                .flex_1()
                .min_w(px(220.0))
                .gap(px(3.0))
                .child(text(label).text_size(px(14.0)).text_color(move || theme().foreground))
                .child(note(help)),
        )
        .child(control)
}

/// A state's dot: green and breathing when all is well, amber when something is missing.
pub fn status_dot(ok: impl Fn() -> bool + Copy + 'static, delay_ms: f32) -> impl IntoElement {
    view()
        .w(px(7.0))
        .h(px(7.0))
        .rounded(px(4.0))
        .bg(move || if ok() { tok("ok") } else { tok("warn") })
        .when(!reduce_motion(), |v| v.animation(pulse(1800.0, delay_ms)))
}

/// The recording dot: red, beating. On the floating widget it takes the widget's red.
pub fn rec_dot(widget: bool) -> impl IntoElement {
    view()
        .w(px(7.0))
        .h(px(7.0))
        .rounded(px(4.0))
        .bg(move || tok(if widget { "widget-rec" } else { "rec" }))
        .when(!reduce_motion(), |v| v.animation(pulse(1400.0, 0.0)))
}

/// The voice as a matrix of dots: three columns per band (the band's own in the middle,
/// dimmer at its sides), lit from the centre row out by how loud the band is. The dot at a
/// column's edge comes in by its opacity, so a column grows without steps. One canvas,
/// drawn again when the levels move. In silence a slow wave of light runs along the centre
/// row, natively. On the floating widget (`widget`) the dots take the widget's colours, the
/// other look's.
pub fn dot_matrix(levels: Signal<[f32; BANDS]>, rows: usize, dot: f32, gap: f32, widget: bool) -> impl IntoElement {
    const SIDES: [f32; 3] = [0.6, 1.0, 0.6];
    let cols = BANDS * 3;
    let mid = rows / 2;
    let step = dot + gap;
    let r = dot / 2.0;
    let wave: Rc<[AnimatedValue]> = (0..cols).map(|_| animated_value(1.0)).collect();
    if !reduce_motion() {
        for (col, a) in wave.iter().copied().enumerate() {
            spawn(async move {
                next_frame().await;
                let t = Timing::new(1100.0, Easing::Bezier(0.4, 0.0, 0.6, 1.0)).frame_rate(motion::AMBIENT_HZ);
                let pulse = Animation::sequence([Animation::timing(&a, 0.45, t), Animation::timing(&a, 1.0, t)]);
                Animation::sequence([Animation::delay(col as f32 * 70.0), pulse.looped(None)]).start();
            });
        }
    }
    let paint = move || {
        let l = levels.get();
        let quiet = l.iter().all(|v| *v < 0.03);
        let (on, dim, off) = if widget {
            (color(tok("widget-dot-on")), color(tok("widget-dot-dim")), color(tok("widget-dot-off")))
        } else {
            (color(tok("dot-on")), color(tok("dot-dim")), color(tok("dot-off")))
        };
        let mut p = Painter::new();
        for col in 0..cols {
            let lit_color = if col % 3 == 1 { on } else { dim };
            // How many rows are lit, 1 to `rows`, as a continuous number.
            let n = 1.0 + l[col / 3] * SIDES[col % 3] * (rows - 1) as f32;
            let x = col as f32 * step + r;
            for row in 0..rows {
                let y = row as f32 * step + r;
                let d = row.abs_diff(mid);
                let lit = if d == 0 { 1.0 } else { ((n - (2 * d - 1) as f32) / 2.0).clamp(0.0, 1.0) };
                p = p.fill_color(off).begin_path().arc(x, y, r, 0.0, std::f32::consts::TAU).fill();
                if lit > 0.0 {
                    p = p.fill_color(lit_color);
                    p = if d == 0 && quiet { p.global_alpha(&wave[col]) } else { p.global_alpha(lit) };
                    p = p.begin_path().arc(x, y, r, 0.0, std::f32::consts::TAU).fill().global_alpha(1.0);
                }
            }
        }
        p
    };
    canvas(paint)
        .w(px(cols as f32 * step - gap))
        .h(px(rows as f32 * step - gap))
        .accessibility_elements_hidden(true)
}

/// The app's mark, `side` wide: the T written as a Tironian note with the dot of the voice
/// before it, on its block of ink (the icon's drawing, `assets/tiro.ico`).
pub fn mark(side: f32) -> impl IntoElement {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let paint = move || {
        let k = side / 256.0;
        // The T and the dot sit at 0.8 of the block, centred.
        let at = |x: f32, y: f32| ((25.6 + 0.8 * x) * k, (25.6 + 0.8 * y) * k);
        let (w, r) = (side, 56.0 * k);
        let mut p = Painter::new()
            .fill_color(color(tok("mark-block")))
            .begin_path()
            .arc(r, r, r, PI, PI + FRAC_PI_2)
            .arc(w - r, r, r, -FRAC_PI_2, 0.0)
            .arc(w - r, w - r, r, 0.0, FRAC_PI_2)
            .arc(r, w - r, r, FRAC_PI_2, PI)
            .close_path()
            .fill()
            .fill_color(color(tok("mark-ink")))
            .begin_path();
        for (i, (x, y)) in [(63.0, 46.0), (211.0, 46.0), (201.5, 82.0), (175.5, 82.0), (141.8, 210.0), (104.6, 210.0), (138.3, 82.0), (63.0, 82.0)]
            .into_iter()
            .enumerate()
        {
            let (x, y) = at(x, y);
            p = if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) };
        }
        let (cx, cy) = at(63.0, 64.0);
        let (dx, dy) = at(69.0, 186.0);
        p.arc(cx, cy, 14.4 * k, FRAC_PI_2, PI + FRAC_PI_2)
            .close_path()
            .fill()
            .fill_color(color(theme().primary))
            .begin_path()
            .arc(dx, dy, 19.2 * k, 0.0, TAU)
            .fill()
    };
    canvas(paint).w(px(side)).h(px(side)).accessibility_elements_hidden(true)
}

/// `ctrl+alt+space` as people read it.
pub fn key_label(keys: &str) -> String {
    keys.split('+')
        .map(|k| match k {
            "ctrl" => "Ctrl".to_string(),
            "alt" => if cfg!(target_os = "macos") { "⌥" } else { "Alt" }.to_string(),
            "cmd" => "⌘".to_string(),
            "shift" => "Shift".to_string(),
            "space" => "Espacio".to_string(),
            other if other.len() == 1 => other.to_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}
