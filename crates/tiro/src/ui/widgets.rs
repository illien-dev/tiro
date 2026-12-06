//! The app's styled controls and its motion, drawn with the theme's tokens (`theme.json`):
//! the "Matriz" look, graphite and dots. Every window is built from these.

use nsh_base::{button, theme};
use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use tiro_engine::wire::BANDS;

/// Motion tokens: how long and on which curve things move.
pub mod motion {
    /// Hover washes and presses.
    pub const FAST: f32 = 150.0;
    /// A switch's knob, a chosen segment.
    pub const BASE: f32 = 250.0;
    /// A block appearing.
    pub const ENTER: f32 = 600.0;
    /// A word of the live text arriving, and how far below its place it starts.
    pub const WORD: f32 = 320.0;
    pub const WORD_RISE: f32 = 5.0;
    /// The live text gliding up a line.
    pub const SCROLL: f32 = 460.0;
    /// Out of the way fast, settling softly.
    pub const OUT: (f32, f32, f32, f32) = (0.2, 0.8, 0.2, 1.0);
    /// What a looping, ambient animation asks of the display at most: they never need 120 Hz.
    pub const AMBIENT_HZ: f32 = 30.0;
    /// What a light that travels asks at most: slower, its steps would show.
    pub const TRAVEL_HZ: f32 = 60.0;
}

/// Given to the content of a window that takes the focus (`provide_context`): its endless
/// motions rest while another window has it. Every window's rest while it is minimized or
/// hidden.
#[derive(Clone, Copy)]
pub struct RestsBehind;

/// How often a motion at rest looks whether its window shows it again.
const REST: std::time::Duration = std::time::Duration::from_millis(250);

/// Runs `step` `hz` times a second while the caller's owner lives, with the milliseconds
/// it has run, and for the last time once they reach `for_ms`: the clock of an animation
/// on Windows, where NSH draws one at the display's rate whatever rate it asks for. The beats
/// are the same for every caller, so what they move is drawn in the same frames. An endless
/// one (`for_ms` infinite) rests in its first pose while its window does not show it
/// ([`RestsBehind`]), and starts again from there: nothing is laid out or drawn for a motion
/// nobody sees.
pub fn every(hz: f32, for_ms: f64, step: impl Fn(f64) + 'static) {
    use std::time::{Duration, Instant};
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let (epoch, hz) = (*EPOCH.get_or_init(Instant::now), f64::from(hz));
    let (window, behind) = (current_window(), use_context::<RestsBehind>().is_some());
    let unseen = move || {
        for_ms.is_infinite()
            && untracked(|| window.state()).is_some_and(|s| s.minimized || !s.visible || (behind && !s.focused))
    };
    spawn(async move {
        let (mut last, mut ms) = (Instant::now(), 0.0);
        loop {
            let beats = epoch.elapsed().as_secs_f64() * hz;
            timer(Duration::from_secs_f64((beats.floor() + 1.0 - beats) / hz)).await;
            if unseen() {
                // Back in its first pose, and from there again once it is seen.
                ms = 0.0;
                step(ms);
                while unseen() {
                    timer(REST).await;
                }
                last = Instant::now();
                continue;
            }
            ms = (ms + last.elapsed().as_secs_f64() * 1000.0).min(for_ms);
            last = Instant::now();
            step(ms);
            if ms >= for_ms {
                break;
            }
        }
    });
}

/// The curve of a slow fade.
const FADE: (f32, f32, f32, f32) = (0.4, 0.0, 0.6, 1.0);

/// CSS's `cubic-bezier(x1, y1, x2, y2)` at `p` (0 to 1).
fn curve((x1, y1, x2, y2): (f32, f32, f32, f32), p: f32) -> f32 {
    // A coordinate of the curve at `s`, by those of its two handles, and its slope.
    let at = |a: f32, b: f32, s: f32| (((1.0 + 3.0 * a - 3.0 * b) * s + 3.0 * b - 6.0 * a) * s + 3.0 * a) * s;
    let slope = |a: f32, b: f32, s: f32| (3.0 * (1.0 + 3.0 * a - 3.0 * b) * s + 2.0 * (3.0 * b - 6.0 * a)) * s + 3.0 * a;
    // Newton finds the `s` whose x is `p`.
    let mut s = p;
    for _ in 0..6 {
        s = (s - (at(x1, x2, s) - p) / slope(x1, x2, s).max(1e-3)).clamp(0.0, 1.0);
    }
    at(y1, y2, s)
}

/// How far down a value that sinks and comes back is, 0 to 1, `ms` after it began: each way
/// takes `half_ms`, on the curve of [`ease`]. Before it began, 0.
pub fn sunk(ms: f64, half_ms: f32) -> f32 {
    if ms < 0.0 {
        return 0.0;
    }
    let p = (ms / f64::from(half_ms) % 2.0) as f32;
    if p < 1.0 { curve(FADE, p) } else { 1.0 - curve(FADE, p - 1.0) }
}

/// The monospaced face of labels and numbers: one every system has, so no font ships.
pub const MONO: &str = if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" };

/// A colour of the app's own (`rec`, `ok`, `dot-on`…), from the theme file.
pub fn tok(name: &'static str) -> AdaptiveColor {
    let t = theme();
    t.color(name).unwrap_or(t.foreground)
}

/// A colour of the floating widget's (`widget-fg`…) in the look the app wears: the widget
/// wears the other one, so its light colour is this one's dark and the other way round. For
/// what floats beside the owner's apps but follows the theme, like the notice of a newer
/// version.
pub fn own(name: &'static str) -> AdaptiveColor {
    let c = tok(name);
    AdaptiveColor { light: c.dark, dark: c.light }
}

pub fn bezier() -> Easing {
    let (a, b, c, d) = motion::OUT;
    Easing::Bezier(a, b, c, d)
}

/// `el` fading to half and back forever, `delay_ms` late: a live dot, words that wait (still
/// when the system asks for reduced motion).
pub fn pulsing<E: Element + Styled>(el: E, period_ms: f32, delay_ms: f32) -> E {
    if reduce_motion() {
        return el;
    }
    if !cfg!(windows) {
        return el.animation(
            KeyframeAnimation::new(Keyframes::Pulse)
                .duration(period_ms)
                .delay(delay_ms)
                .easing([0.4, 0.0, 0.6, 1.0])
                .frame_rate(motion::AMBIENT_HZ),
        );
    }
    let opacity = animated_value(1.0);
    let step = move |ms| opacity.set(1.0 - 0.5 * sunk(ms - f64::from(delay_ms), period_ms / 2.0));
    every(motion::AMBIENT_HZ, f64::INFINITY, step);
    el.bind_opacity(&opacity)
}

/// `child`, rising into place `delay_ms` after it appears (still when the system asks for
/// reduced motion).
pub fn rise(delay_ms: f32, child: impl IntoElement) -> View {
    arrive(motion::ENTER, 10.0, delay_ms, child)
}

/// `child`, fading in over `ms` from `distance` points below its place, `delay_ms` after it
/// appears (still when the system asks for reduced motion).
pub fn arrive(ms: f32, distance: f32, delay_ms: f32, child: impl IntoElement) -> View {
    let still = reduce_motion();
    let opacity = animated_value(if still { 1.0 } else { 0.0 });
    let y = animated_value(if still { 0.0 } else { distance });
    if !still {
        spawn(async move {
            next_frame().await;
            let mut t = Timing::new(ms, bezier());
            t.delay_ms = delay_ms;
            Animation::parallel([Animation::timing(&opacity, 1.0, t), Animation::timing(&y, 0.0, t)])
                .start();
        });
    }
    view().bind_opacity(&opacity).bind_translate_y(&y).child(child)
}

/// As [`arrive`] with no delay, for what arrives again and again while dictating (a word
/// heard): on Windows it steps with the bars and not at the display's rate.
pub fn arrive_often(ms: f32, distance: f32, child: impl IntoElement) -> View {
    if reduce_motion() || !cfg!(windows) {
        return arrive(ms, distance, 0.0, child);
    }
    let (opacity, y) = (animated_value(0.0), animated_value(distance));
    every(motion::TRAVEL_HZ, f64::from(ms), move |at| {
        let done = curve(motion::OUT, at as f32 / ms);
        opacity.set(done);
        y.set(distance * (1.0 - done));
    });
    view().bind_opacity(&opacity).bind_translate_y(&y).child(child)
}

/// `child`, drifting up and down by two points, slowly, forever.
pub fn float(child: impl IntoElement) -> View {
    let y = animated_value(0.0);
    if reduce_motion() {
    } else if cfg!(windows) {
        every(motion::AMBIENT_HZ, f64::INFINITY, move |ms| y.set(-2.0 * sunk(ms, 2200.0)));
    } else {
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
pub fn row(
    label: &'static str,
    help: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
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
        .map(|v| pulsing(v, 1800.0, delay_ms))
}

/// The recording dot: red, beating. On the floating widget it takes the widget's red.
pub fn rec_dot(widget: bool) -> impl IntoElement {
    view()
        .w(px(7.0))
        .h(px(7.0))
        .rounded(px(4.0))
        .bg(move || if widget { wtok("widget-rec") } else { tok("rec") })
        .map(|v| pulsing(v, 1400.0, 0.0))
}

/// The voice as a matrix of dots: three columns per band (the band's own in the middle,
/// dimmer at its sides), lit from the centre row out by how loud the band is. The dot at a
/// column's edge comes in by its opacity, so a column grows without steps. One canvas,
/// drawn again when the levels move. In silence a slow wave of light runs along the centre
/// row, natively. On the floating widget the dots take the widget's colours, the other
/// look's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dots {
    App,
    Widget,
}

/// The matrix of dots above, in the colours `look` names.
pub fn dot_matrix(
    levels: Signal<[f32; BANDS]>,
    rows: usize,
    dot: f32,
    gap: f32,
    look: impl Fn() -> Dots + 'static,
) -> impl IntoElement {
    const SIDES: [f32; 3] = [0.6, 1.0, 0.6];
    let cols = BANDS * 3;
    let mid = rows / 2;
    let step = dot + gap;
    let r = dot / 2.0;
    let wave: Rc<[AnimatedValue]> = (0..cols).map(|_| animated_value(1.0)).collect();
    if reduce_motion() {
    } else if cfg!(windows) {
        let wave = wave.clone();
        every(motion::AMBIENT_HZ, f64::INFINITY, move |ms| {
            for (col, a) in wave.iter().enumerate() {
                a.set(1.0 - 0.55 * sunk(ms - col as f64 * 70.0, 1100.0));
            }
        });
    } else {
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
        let (on, dim, off) = match look() {
            Dots::App => (color(tok("dot-on")), color(tok("dot-dim")), color(tok("dot-off"))),
            Dots::Widget => (color(wtok("widget-dot-on")), color(wtok("widget-dot-dim")), color(wtok("widget-dot-off"))),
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
    mark_in(side, None)
}

/// The mark on the floating widget: no block, the T in the widget's ink and the dot in its
/// light, so on a light widget it is not a black square.
pub fn widget_mark(side: f32) -> impl IntoElement {
    mark_in(side, Some(wtok))
}

/// The floating widget wears the other look ([`Settings::widget_contrast`]); set before its
/// window is built again (`ui::in_widget_look`).
///
/// [`Settings::widget_contrast`]: crate::settings::Settings::widget_contrast
static CONTRAST: AtomicBool = AtomicBool::new(true);

pub fn set_widget_contrast(on: bool) {
    CONTRAST.store(on, Ordering::Relaxed);
}

/// A colour of the floating widget's (`widget-fg`…) as the settings want it: in the look the
/// app does not wear ([`tok`]), or in its own ([`own`]).
pub fn wtok(name: &'static str) -> AdaptiveColor {
    if CONTRAST.load(Ordering::Relaxed) { tok(name) } else { own(name) }
}

/// The widget's mark in the look the app wears ([`own`]).
pub fn own_mark(side: f32) -> impl IntoElement {
    mark_in(side, Some(own))
}

/// The mark: on its block, or, with the colours `widget` gives the widget's names, without it.
fn mark_in(side: f32, widget: Option<fn(&'static str) -> AdaptiveColor>) -> impl IntoElement {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let paint = move || {
        let k = side / 256.0;
        // The T and the dot sit at 0.8 of the block, centred.
        let at = |x: f32, y: f32| ((25.6 + 0.8 * x) * k, (25.6 + 0.8 * y) * k);
        let (w, r) = (side, 56.0 * k);
        let mut p = Painter::new();
        if widget.is_none() {
            p = p
                .fill_color(color(tok("mark-block")))
                .begin_path()
                .arc(r, r, r, PI, PI + FRAC_PI_2)
                .arc(w - r, r, r, -FRAC_PI_2, 0.0)
                .arc(w - r, w - r, r, 0.0, FRAC_PI_2)
                .arc(r, w - r, r, FRAC_PI_2, PI)
                .close_path()
                .fill();
        }
        let (ink, dot) = if let Some(c) = widget {
            (color(c("widget-fg")), color(c("widget-glow")))
        } else {
            (color(tok("mark-ink")), color(theme().primary))
        };
        p = p.fill_color(ink).begin_path();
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
            .fill_color(dot)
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
            "space" => crate::lang::tr("Espacio").to_string(),
            "capslock" => crate::lang::tr("Bloq Mayús").to_string(),
            other if other.len() == 1 => other.to_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Line icons as SVG path data on a 24-unit square ([`icon`]).
pub mod icons {
    pub const MIC: &str = "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3zM5 11a7 7 0 0 0 14 0M12 18v3";
    pub const GLOBE: &str = "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18";
    pub const LOCK: &str = "M7 10h10a3 3 0 0 1 3 3v5a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3v-5a3 3 0 0 1 3-3zM8 10V7a4 4 0 0 1 8 0v3";
    pub const ARROW: &str = "M5 12h14M13 6l6 6-6 6";
    pub const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
    pub const DOWN: &str = "M6 9l6 6 6-6";
    pub const MINUS: &str = "M6 12h12";
    pub const CLOSE: &str = "M7 7l10 10M17 7L7 17";
    /// Three quarters of a ring: turned, it says something is being waited for.
    pub const RING: &str = "M12 3a9 9 0 1 0 9 9";
    /// An arrow turning back, and one going on: undo and redo.
    pub const UNDO: &str = "M8 8h7.5a4.5 4.5 0 0 1 0 9H11M11 5L8 8l3 3";
    pub const REDO: &str = "M16 8H8.5a4.5 4.5 0 0 0 0 9H13M13 5l3 3-3 3";
}

/// A shortcut written small in a key cap, beside what it does (`Ctrl ↵`). On the primary
/// button it takes that button's ink.
pub fn keycap(keys: impl IntoReactive<SharedString>, on_primary: bool) -> impl IntoElement {
    view()
        .px(px(5.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .bg(move || if on_primary { theme().primary_foreground.opacity(0.12) } else { theme().secondary })
        .child(
            text(keys)
                .font_family(MONO)
                .text_size(px(10.5))
                .text_color(move || if on_primary { theme().primary_foreground } else { theme().muted_foreground }),
        )
}

/// [`btn`] with its shortcut in a key cap after the label; while `off` it takes no presses
/// and fades.
pub fn btn_keys(
    label: &'static str,
    keys: &'static str,
    variant: Variant,
    off: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let primary = variant == Variant::Primary;
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .disabled(off)
        .disabled_style(|s| s.opacity(0.4))
        .cursor_pointer()
        .flex_row()
        .flex_shrink_0()
        .gap(px(8.0))
        .h(px(40.0))
        .pl(px(16.0))
        .pr(px(7.0))
        .items_center()
        .rounded(px(20.0))
        .border_1()
        .border_color(move || match variant {
            Variant::Outline => theme().input,
            _ => tok("clear"),
        })
        .bg(move || if primary { theme().primary } else { tok("clear") })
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
                .font_weight(if primary { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(move || match variant {
                    Variant::Primary => theme().primary_foreground,
                    Variant::Ghost => theme().muted_foreground,
                    _ => theme().foreground,
                }),
        )
        .child(keycap(keys, primary))
}

/// A round button with only an icon; what it does and its keys show while the pointer rests
/// on it. While `off` it takes no presses and fades.
pub fn icon_btn(
    data: &'static str,
    label: &'static str,
    keys: &'static str,
    off: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    use nsh_base::tooltip;
    view()
        .tooltip(
            tooltip().delay(300.0).child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(8.0))
                    .bg(move || theme().popover)
                    .border_1()
                    .border_color(move || theme().border)
                    .shadow_md()
                    .child(text(label).text_size(px(12.0)).text_color(move || theme().popover_foreground))
                    .child(keycap(keys, false)),
            ),
        )
        .child(
            button()
                .on_press(on_press)
                .accessibility_label(label)
                .disabled(off)
                .disabled_style(|s| s.opacity(0.35))
                .cursor_pointer()
                .w(px(36.0))
                .h(px(36.0))
                .rounded(px(18.0))
                .items_center()
                .justify_center()
                .transition_all()
                .duration(motion::FAST)
                .ease_out()
                .hover(|s| s.bg(theme().secondary))
                .active(|s| s.scale(0.92))
                .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
                .child(icon(data, 18.0, || theme().foreground)),
        )
}

/// One of [`icons`], `side` wide, stroked in `ink`.
pub fn icon(data: &'static str, side: f32, ink: impl Fn() -> AdaptiveColor + 'static) -> impl IntoElement {
    let k = side / 24.0;
    canvas(move || {
        Painter::new()
            .scale(k, k)
            .stroke_color(color(ink()))
            .line_width(1.8)
            .line_cap(nsh_core::canvas::LineCap::Round)
            .line_join(nsh_core::canvas::LineJoin::Round)
            .stroke_svg(data)
    })
    .w(px(side))
    .h(px(side))
    .accessibility_elements_hidden(true)
}

/// A choice to tick, with what it means under it.
pub fn check(
    name: &'static str,
    help: &'static str,
    on: impl Fn() -> bool + Copy + 'static,
    flip: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(flip)
        .cursor_pointer()
        .accessibility_label(name)
        .flex_row()
        .gap(px(12.0))
        .py(px(6.0))
        .rounded(px(10.0))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .mt(px(1.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .border_1()
                .border_color(move || if on() { theme().foreground } else { theme().input })
                .bg(move || if on() { theme().foreground } else { theme().card })
                .transition_colors()
                .duration(motion::FAST)
                .child(icon(icons::CHECK, 14.0, move || if on() { theme().background } else { tok("clear") })),
        )
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(text(name).text_size(px(15.0)).line_height(px(21.0)).text_color(move || theme().foreground))
                .when(!help.is_empty(), |v| v.child(note(help))),
        )
}

/// One of several named choices in a list that drops down: `(value, name)` each.
pub fn pick(
    name: &'static str,
    choices: impl Fn() -> Vec<(String, String)> + Copy + 'static,
    current: impl Fn() -> String + Copy + 'static,
    on_pick: impl Fn(&str) + 'static,
) -> impl IntoElement {
    use nsh_base::{SelectEntry, SelectItem, select};
    let shown = move || {
        let value = current();
        choices().into_iter().find(|(v, _)| *v == value).map(|(_, n)| n).unwrap_or(value)
    };
    select()
        .items(move || choices().into_iter().map(|(v, n)| SelectItem::new(v, n)).collect::<Vec<_>>())
        .value(move || Some(SharedString::from(current())))
        .on_change(move |next: &Option<SharedString>| {
            if let Some(next) = next {
                on_pick(next.as_ref())
            }
        })
        .accessibility_label(name)
        .offset(px(4.0))
        .popup_style(|s| {
            s.p(px(4.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_md()
        })
        .item_class("rounded-lg focus:bg-accent selected:font-medium")
        .render_item(|item: &SelectEntry| {
            view().px(px(12.0)).py(px(9.0)).child(
                text(item.title.clone()).text_size(px(14.0)).text_color(move || theme().popover_foreground),
            )
        })
        .trigger(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .h(px(46.0))
                .px(px(14.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().card)
                .child(
                    view().flex_1().child(
                        text(shown).text_size(px(15.0)).font_weight(FontWeight::MEDIUM).text_color(move || theme().foreground),
                    ),
                )
                .child(icon(icons::DOWN, 16.0, || theme().muted_foreground)),
        )
}

/// How much of something is done, 0 to 1, as a bar; green when `complete`. While `moving`,
/// its tip is lit and a band of light runs along what is done, again and again: a bar that
/// grows a point a minute still shows that the work goes on. On the floating widget's
/// surface (`widget`) it takes the widget's colours: the page's would not show there.
pub fn meter_bar(
    done: impl Fn() -> f32 + Copy + 'static,
    complete: impl Fn() -> bool + Copy + 'static,
    moving: impl Fn() -> bool + Copy + 'static,
    widget: bool,
) -> impl IntoElement {
    let track = move || if widget { wtok("widget-button") } else { theme().secondary };
    let fill = move || if widget { wtok("widget-fg") } else { theme().foreground };
    let ended = move || if widget { wtok("widget-glow") } else { tok("ok") };
    view().h(px(8.0)).rounded(px(4.0)).bg(track).child(
        view()
            .relative()
            .overflow_hidden()
            .h(px(8.0))
            .min_w(px(8.0))
            .rounded(px(4.0))
            .w(move || relative(done().clamp(0.0, 1.0)))
            .bg(move || if complete() { ended() } else { fill() })
            .transition_all()
            .duration(motion::BASE)
            .child(when(move || moving() && !reduce_motion(), || {
                // From before the bar's start to past the end of the widest one.
                const BAND: f32 = 72.0;
                let x = animated_value(-BAND);
                spawn(async move {
                    next_frame().await;
                    let along = Timing::new(1600.0, Easing::Linear).frame_rate(motion::AMBIENT_HZ);
                    Animation::sequence([
                        Animation::timing(&x, PAGE_W, along),
                        Animation::timing(&x, -BAND, Timing::new(1.0, Easing::Linear)),
                    ])
                    .looped(None)
                    .start();
                });
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .w(px(BAND))
                    .h(px(8.0))
                    .rounded(px(4.0))
                    .bg(move || theme().primary)
                    .opacity(0.85)
                    .bind_translate_x(&x)
            }))
            // Its tip stays lit and beats: seen however little is done and wherever the
            // band is.
            .child(when(moving, || {
                view()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .rounded(px(4.0))
                    .bg(move || theme().primary)
                    .map(|v| pulsing(v, 900.0, 0.0))
            })),
    )
}

/// The widest a column of the first run goes: its lines read badly wider, and a moving
/// band has that far to cross.
pub const PAGE_W: f32 = 820.0;

/// A ring that turns while something is waited for (still when the system asks for reduced
/// motion).
pub fn spinner(side: f32, ink: impl Fn() -> AdaptiveColor + 'static) -> impl IntoElement {
    view().child(icon(icons::RING, side, ink)).when(!reduce_motion(), |v| {
        v.animation(KeyframeAnimation::new(Keyframes::Spin).duration(900.0).easing([0.0, 0.0, 1.0, 1.0]))
    })
}

/// A shortcut as large key caps with a plus between them.
pub fn big_keys(keys: impl Fn() -> String + 'static) -> impl IntoElement {
    let keys = computed(keys);
    view().flex_row().flex_wrap().items_center().gap(px(8.0)).child(dynamic(move || {
        let caps: Vec<String> = keys.get().split('+').map(str::to_string).collect();
        let last = caps.len().saturating_sub(1);
        view().flex_row().flex_wrap().items_center().gap(px(8.0)).child(
            caps.into_iter()
                .enumerate()
                .map(|(i, k)| {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .px(px(14.0))
                                .py(px(9.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_b(px(3.0))
                                .border_color(move || theme().input)
                                .bg(move || theme().muted)
                                .child(text(k).font_family(MONO).text_size(px(15.0)).text_color(move || theme().foreground)),
                        )
                        .when(i < last, |v| v.child(text("+").font_family(MONO).text_size(px(15.0)).text_color(move || theme().muted_foreground)))
                })
                .collect::<Vec<_>>(),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::sunk;

    #[test]
    fn a_fade_sinks_and_comes_back_on_its_curve() {
        // Not begun, at its start, half way down, down, half way back, back.
        for (ms, at) in [(-5.0, 0.0), (0.0, 0.0), (500.0, 0.5), (1000.0, 1.0), (1500.0, 0.5), (2000.0, 0.0)] {
            assert!((sunk(ms, 1000.0) - at).abs() < 1e-4, "at {ms} ms");
        }
        // The curve at a quarter of the way: s = 0.2309 gives x = 0.25, and there y = 0.1353.
        assert!((sunk(250.0, 1000.0) - 0.1353).abs() < 1e-3);
    }
}
