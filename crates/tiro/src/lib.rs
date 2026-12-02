//! Tiro: local dictation. The root declares the app's windows (the dashboard, the floating
//! bars, the review), the tray and the shortcut; `app` holds what they share.

pub mod app;
pub mod dictation;
pub mod engine;
pub mod history;
pub mod insert;
pub mod paths;
pub mod settings;
pub mod sound;
pub mod voice;
mod ui;

use crate::dictation::Phase;
use nsh_core::desktop::{QuitMode, WindowAttributes, WindowKind, WindowPosition};
use nsh_core::element::desktop::{
    displays, on_app_quit, on_reopen, quit, set_quit_mode, set_tray, tray,
    window, MenuItem,
};
use nsh_core::prelude::*;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("tiro/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The tray's icon: a template the system draws in the taskbar's or menu bar's colour.
const TRAY_ICON: &str = concat!(
    "data:image/svg+xml;utf8,",
    include_str!("../assets/tray.svg")
);

/// Where the bars float: centred near the bottom of the primary display.
fn overlay_position() -> WindowPosition {
    let screen = displays().into_iter().find(|d| d.primary);
    match screen {
        Some(d) => {
            let b = d.visible_bounds;
            WindowPosition::At(point(
                b.origin.x + (b.size.width - px(ui::overlay::WIDTH)) / 2.0,
                b.origin.y + b.size.height - px(ui::overlay::HEIGHT) - px(8.0),
            ))
        }
        None => WindowPosition::Center,
    }
}

#[component]
pub fn App() -> impl IntoElement {
    set_quit_mode(QuitMode::Explicit);
    let app = app::start();
    let store = app.store;
    app::register_shortcut(&app);

    // The dashboard opens at the first run, while the voice models are missing, and when the
    // owner opens Tiro again (a second launch, the Dock); a start at login stays in the tray.
    let first = !store.settings.with_untracked(|s| s.first_run_done)
        || !store.speech_installed.get_untracked();
    store.dashboard.set(first);
    on_reopen(move || store.dashboard.set(true));
    // The installer may have answered the start-at-login question already.
    let a = app.clone();
    spawn(async move {
        let on = nsh_core::element::desktop::launch_at_login().await;
        a.store.launch_at_login.set(on);
        if on {
            app::change_settings(&a, |s| s.first_run_done = true);
        }
    });
    // A second launch opens the dashboard, or with an argument drives this one: a pedal, a
    // mouse button or a script can dictate without the keyboard.
    let cli = app.clone();
    spawn(async move {
        loop {
            let launch = next_second_instance().await;
            match launch.args.first().map(String::as_str) {
                Some("--toggle") => app::toggle(&cli, false),
                Some("--cancel") => app::cancel(&cli),
                Some("--paste-last") => app::paste_last(&cli),
                Some("--edit") => app::edit_selection(&cli),
                _ => store.dashboard.set(true),
            }
        }
    });

    let (t1, t2, t3) = (app.clone(), app.clone(), app.clone());
    set_tray(
        tray()
            .icon(TRAY_ICON)
            .tooltip("Tiro: dictado local")
            .on_click(move |_| store.dashboard.set(true))
            .menu([
                MenuItem::new("Abrir Tiro").on_select(move || store.dashboard.set(true)),
                MenuItem::new("Dictar / terminar").on_select(move || app::toggle(&t1, false)),
                MenuItem::new("Pegar el último dictado").on_select(move || app::paste_last(&t3)),
                MenuItem::separator(),
                MenuItem::new("Salir").on_select(quit),
            ]),
    );
    on_app_quit(move || {
        let a = t2.clone();
        async move { app::shutdown(&a) }
    });

    let mut review_attrs = WindowAttributes::default();
    review_attrs.close_on_blur = Some(false);
    review_attrs.activate = Some(true);
    let (d, r1, r2, o) = (app.clone(), app.clone(), app.clone(), app.clone());
    // The overlay takes clicks (its stop button) but never the focus, so the app the text
    // goes to keeps it.
    let mut overlay_attrs = WindowAttributes::default();
    overlay_attrs.pointer_events = Some(nsh_core::desktop::WindowPointerEvents::Auto);
    overlay_attrs.focusable = Some(false);
    overlay_attrs.activate = Some(false);

    view()
        .child(
            window()
                .id("dashboard")
                .title("Tiro")
                .default_size(size(px(880.0), px(620.0)))
                .restore_bounds(true)
                .open(move || store.dashboard.get())
                .on_open_change(move |e| store.dashboard.set(e.open))
                .content(move || ui::dashboard::dashboard(d.clone())),
        )
        .child(
            window()
                .id("overlay")
                .kind(WindowKind::Overlay)
                .default_size(size(px(ui::overlay::WIDTH), px(ui::overlay::HEIGHT)))
                .default_position(overlay_position())
                .open(move || {
                    let phase = store.phase.get();
                    let sandbox = store.sandbox.get();
                    (matches!(phase, Phase::Recording | Phase::Finishing) && !sandbox)
                        || (store.notice.with(|n| n.is_some()) && !store.dashboard.get())
                })
                .attributes(overlay_attrs)
                .content(move || ui::overlay::overlay(o.clone())),
        )
        .child(
            window()
                .id("review")
                .kind(WindowKind::Popup)
                .title("Tiro")
                .default_size(size(px(ui::review::WIDTH), px(ui::review::HEIGHT)))
                .default_position(WindowPosition::Center)
                .attributes(review_attrs)
                .open(move || store.phase.get() == Phase::Review || store.editing.get())
                .on_open_change(move |e| {
                    let reviewing = r1.store.phase.get_untracked() == Phase::Review || r1.store.editing.get_untracked();
                    if !e.open && reviewing {
                        app::review(&r1, app::Review::Discard);
                    }
                })
                .content(move || ui::review::review(r2.clone())),
        )
}
