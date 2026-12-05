//! Tiro: local dictation. The root declares the app's windows (the dashboard, which is the
//! first run until that is finished, the floating bars, the review), the tray and the
//! shortcut; `app` holds what they share.

pub mod app;
pub mod caps;
pub mod dictation;
pub mod elevate;
pub mod engine;
pub mod history;
#[cfg(windows)]
pub mod installer;
pub mod insert;
pub mod lang;
pub mod login;
pub mod paths;
pub mod settings;
pub mod setup;
pub mod sound;
pub mod ui;
pub mod update;
pub mod voice;

use crate::lang::{tr, trf};
use crate::dictation::Phase;
use nsh_core::desktop::{QuitMode, WindowAttributes, WindowKind, WindowPosition};
use nsh_core::element::desktop::{
    on_app_quit, on_reopen, quit, set_quit_mode, set_tray, tray,
    window, MenuItem,
};
use nsh_core::prelude::*;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("tiro/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
    #[cfg(windows)]
    {
        registry.register::<ui::installer::Installer>();
        registry.register::<ui::installer::Uninstaller>();
        registry.register::<ui::installer::Updater>();
    }
}

/// The tray's icon: a template the system draws in the taskbar's or menu bar's colour.
const TRAY_ICON: &str = concat!(
    "data:image/svg+xml;utf8,",
    include_str!("../assets/tray.svg")
);

/// Where the widget floats: centred near the bottom of the primary display, at rest.
fn overlay_position() -> WindowPosition {
    match ui::overlay::frame(ui::overlay::REST_W, ui::overlay::REST_H, false) {
        Some(f) => WindowPosition::At(point(f.x.unwrap_or_default(), f.y.unwrap_or_default())),
        None => WindowPosition::Center,
    }
}

#[component]
pub fn App() -> impl IntoElement {
    set_quit_mode(QuitMode::Explicit);
    let app = app::start();
    let store = app.store;
    app::register_shortcut(&app);
    update::start(&app);
    // Opening Tiro looks for a newer version, unless a look was made a moment ago.
    let opened = app.clone();
    effect(move || {
        if store.dashboard.get() {
            update::on_open(&opened);
        }
    });

    // The dashboard opens at every start but the one at login, which stays in the tray unless
    // the first run is not done or the voice models are missing.
    login::mark();
    let first = !login::started_at_login()
        || !store.settings.with_untracked(|s| s.first_run_done)
        || !store.speech_installed.get_untracked()
        // The owner turned the start as administrator on in the settings: back to them.
        || elevate::restarted()
        // Tiro was just updated: it says from which version to which, and what changed.
        || update::just_updated(&store);
    store.dashboard.set(first);
    on_reopen(move || store.dashboard.set(true));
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
                Some(login::ARG) => {}
                _ => store.dashboard.set(true),
            }
        }
    });

    let (t1, t2, t3, t4) = (app.clone(), app.clone(), app.clone(), app.clone());
    // Set again when the interface's language changes: its texts are made in it.
    let lang = computed(move || store.settings.with(|s| s.lang));
    // The version that waits for a restart: the menu's first entry.
    let waiting = computed(move || {
        store.update.with(|u| match u {
            update::Update::Ready { version, .. } => Some(version.clone()),
            _ => None,
        })
    });
    effect(move || {
        lang.get();
        let (t1, t3, t4) = (t1.clone(), t3.clone(), t4.clone());
        let restart = waiting.get().map(|version| {
            MenuItem::new(trf("Reiniciar para actualizar a {}", &[&version])).on_select(move || update::restart(&t4))
        });
        set_tray(
            tray()
                .icon(TRAY_ICON)
                .tooltip(tr("Tiro: dictado local"))
                .on_click(move |_| store.dashboard.set(true))
                .menu(restart.into_iter().chain([
                    MenuItem::new(tr("Abrir Tiro")).on_select(move || store.dashboard.set(true)),
                    MenuItem::new(tr("Dictar / terminar")).on_select(move || app::toggle(&t1, false)),
                    MenuItem::new(tr("Pegar el último dictado")).on_select(move || app::paste_last(&t3)),
                    MenuItem::separator(),
                    MenuItem::new(tr("Salir")).on_select(quit),
                ])),
        );
    });
    on_app_quit(move || {
        let a = t2.clone();
        async move { app::shutdown(&a) }
    });

    // The notice of a newer version, like the overlay, takes clicks but never the focus.
    let mut notice_attrs = WindowAttributes::default();
    notice_attrs.pointer_events = Some(nsh_core::desktop::WindowPointerEvents::Auto);
    notice_attrs.focusable = Some(false);
    notice_attrs.activate = Some(false);
    let n = app.clone();

    let mut review_attrs = WindowAttributes::default();
    review_attrs.close_on_blur = Some(false);
    review_attrs.activate = Some(true);
    let (d, r1, r2, o) = (app.clone(), app.clone(), app.clone(), app.clone());
    // The overlay takes clicks (its buttons) but never the focus, so the app the text goes to
    // keeps it.
    let mut overlay_attrs = WindowAttributes::default();
    overlay_attrs.pointer_events = Some(nsh_core::desktop::WindowPointerEvents::Auto);
    overlay_attrs.focusable = Some(false);
    overlay_attrs.activate = Some(false);

    view()
        .child(
            window()
                .id("dashboard")
                .title("Tiro")
                .default_size(size(px(960.0), px(640.0)))
                .restore_bounds(true)
                .open(move || store.dashboard.get())
                .on_open_change(move |e| store.dashboard.set(e.open))
                .content(move || {
                    let (first, d) = (d.clone(), d.clone());
                    let first_run = move || !store.settings.with(|s| s.first_run_done);
                    view()
                        .flex_1()
                        .child(when(first_run, move || ui::setup::setup(first.clone())))
                        .child(when(move || !first_run(), move || ui::dashboard::dashboard(d.clone())))
                }),
        )
        .child(
            window()
                .id("overlay")
                .kind(WindowKind::Overlay)
                .default_size(size(px(ui::overlay::REST_W), px(ui::overlay::REST_H)))
                .default_position(overlay_position())
                .open(move || {
                    let phase = store.phase.get();
                    let sandbox = store.sandbox.get();
                    let dictating = matches!(phase, Phase::Recording | Phase::Finishing);
                    // At rest, always there once Tiro can dictate: it says Tiro is ready.
                    let ready = store.speech_installed.get()
                        && store.settings.with(|s| s.first_run_done)
                        && store.shortcut_ok.get() != Some(false);
                    (ready && !(dictating && sandbox))
                        || (dictating && !sandbox)
                        // The change heard over a review, while it is made.
                        || store.editing.get()
                        || ((store.notice.with(|n| n.is_some()) || store.done.get().is_some())
                            && !store.dashboard.get())
                })
                .attributes(overlay_attrs)
                .content(move || {
                    let o = o.clone();
                    ui::in_language(store, move || ui::overlay::overlay(o.clone()))
                }),
        )
        .child(
            window()
                .id("notice")
                .kind(WindowKind::Overlay)
                .default_size(size(px(ui::notice::WIDTH), px(214.0)))
                .default_position(match ui::notice::frame(214.0) {
                    Some(f) => WindowPosition::At(point(f.x.unwrap_or_default(), f.y.unwrap_or_default())),
                    None => WindowPosition::Center,
                })
                .attributes(notice_attrs)
                .open(move || store.prompt.get())
                .content(move || {
                    let n = n.clone();
                    ui::in_language(store, move || ui::notice::notice(n.clone()))
                }),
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
                .content(move || {
                    let r2 = r2.clone();
                    ui::in_language(store, move || ui::review::review(r2.clone()))
                }),
        )
}
