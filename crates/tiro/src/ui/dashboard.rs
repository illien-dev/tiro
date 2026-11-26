//! The dashboard: what is set up and with which models, a sandbox that dictates as the
//! shortcut will, the settings, and the history.

use crate::app::{self, App, Store};
use crate::dictation::Phase;
use crate::settings::{Polish, DEFAULT_SHORTCUT};
use crate::ui::widgets::{btn, card, note, row, segmented, toggle};
use nsh_base::{button, input, theme};
use nsh_core::element::desktop::{launch_at_login, set_launch_at_login};
use nsh_core::prelude::*;
use tiro_engine::types::VoicePart;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Home,
    Models,
    Settings,
    History,
}

pub fn dashboard(app: App) -> impl IntoElement {
    let section = signal(Section::Home);
    let store = app.store;
    let (a1, a2, a3, a4) = (app.clone(), app.clone(), app.clone(), app.clone());
    app::list_devices(&app);
    app::check_models(&app);
    let login = store.launch_at_login;
    spawn(async move { login.set(launch_at_login().await) });
    view()
        .flex_1()
        .flex_row()
        .bg(move || theme().background)
        .child(sidebar(section, store))
        .child(
            scroll().flex_1().child(
                view()
                    .p(px(24.0))
                    .gap(px(16.0))
                    .child(when(move || section.get() == Section::Home, move || home(a1.clone())))
                    .child(when(move || section.get() == Section::Models, move || models(a2.clone())))
                    .child(when(move || section.get() == Section::Settings, move || settings(a3.clone())))
                    .child(when(move || section.get() == Section::History, move || history(a4.clone()))),
            ),
        )
}

fn sidebar(section: Signal<Section>, store: Store) -> impl IntoElement {
    let item = move |s: Section, label: &'static str| {
        button()
            .on_press(move || section.set(s))
            .h(px(34.0))
            .px(px(12.0))
            .justify_center()
            .rounded(px(8.0))
            .bg(move || if section.get() == s { theme().accent } else { theme().muted })
            .child(text(label).text_size(px(13.5)).text_color(move || theme().foreground))
    };
    view()
        .w(px(200.0))
        .p(px(14.0))
        .gap(px(4.0))
        .bg(move || theme().muted)
        .child(
            text("Tiro")
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || theme().foreground),
        )
        .child(note("Dictado local"))
        .child(view().h(px(12.0)))
        .child(item(Section::Home, "Inicio"))
        .child(item(Section::Models, "Modelos"))
        .child(item(Section::Settings, "Ajustes"))
        .child(item(Section::History, "Historial"))
        .child(view().flex_1())
        .child(note(move || {
            let shortcut = store.settings.with(|s| s.shortcut.clone());
            format!("Atajo: {}", key_label(&shortcut))
        }))
}

/// `ctrl+alt+space` as people read it.
fn key_label(keys: &str) -> String {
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

fn home(app: App) -> impl IntoElement {
    let store = app.store;
    let first_run = move || !store.settings.with(|s| s.first_run_done);
    let (a1, a2, a3) = (app.clone(), app.clone(), app.clone());
    view()
        .gap(px(16.0))
        .child(when(first_run, move || first_run_card(a1.clone())))
        .child(card(
            "Estado",
            view()
                .gap(px(6.0))
                .child(status_line(move || store.speech_installed.get(), "Voz: Nemotron 3.5 en vivo + Parakeet TDT v3 al terminar", "Voz: falta descargar los modelos"))
                .child(status_line(move || store.polish_installed.get(), "Pulido: Gemma 4 E4B (local)", "Pulido: modelo no descargado (el texto queda tal cual)"))
                .child(status_line(
                    move || store.shortcut_ok.get() != Some(false),
                    "Atajo listo",
                    "El atajo lo usa otra aplicación: elige otro en Ajustes",
                ))
                .child(note(move || {
                    let s = store.settings.get();
                    format!(
                        "Pulsa {} para dictar en cualquier aplicación; vuelve a pulsarlo para terminar. Esc cancela.",
                        key_label(&s.shortcut)
                    )
                })),
        ))
        .child(card(
            "Probar",
            view()
                .gap(px(10.0))
                .child(note("Dicta aquí como lo hará el atajo: barras, texto en vivo, final y pulido. No se inserta en ninguna parte."))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(btn(
                            "Empezar / terminar",
                            true,
                            move || app::toggle(&a2, true),
                        ))
                        .child(btn("Cancelar", false, move || app::cancel(&a3)))
                        .child(mini_bars(store))
                        .child(note(move || match (store.phase.get(), store.sandbox.get()) {
                            (Phase::Recording, true) => "Escuchando…".to_string(),
                            (Phase::Finishing, true) => "Procesando…".to_string(),
                            _ => String::new(),
                        })),
                )
                .child(
                    view()
                        .min_h(px(60.0))
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(move || theme().muted)
                        .child(text(move || {
                            if store.sandbox.get() && store.phase.get() == Phase::Recording {
                                store.live.get()
                            } else {
                                store.sandbox_text.get()
                            }
                        })
                        .text_size(px(14.0))
                        .text_color(move || theme().foreground)),
                ),
        ))
}

fn first_run_card(app: App) -> impl IntoElement {
    let (a, b) = (app.clone(), app.clone());
    card(
        "¿Iniciar Tiro con el sistema?",
        view()
            .gap(px(10.0))
            .child(note("Recomendado: así Tiro está listo cuando pulses el atajo. Si no lo activas, tendrás que abrir Tiro cada vez que quieras dictar."))
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(btn("Sí, iniciar con el sistema", true, move || set_login(&a, true, true)))
                    .child(btn("No por ahora", false, move || set_login(&b, false, true))),
            ),
    )
}

fn set_login(app: &App, on: bool, answered: bool) {
    let login = app.store.launch_at_login;
    spawn(async move {
        if let Err(e) = set_launch_at_login(on).await {
            eprintln!("tiro: launch at login: {e}");
        }
        login.set(launch_at_login().await);
    });
    if answered {
        app::change_settings(app, |s| s.first_run_done = true);
    }
}

fn status_line(ok: impl Fn() -> bool + Copy + 'static, yes: &'static str, no: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            view()
                .w(px(8.0))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(move || if ok() { rgb(0x22c55e) } else { rgb(0xf59e0b) }),
        )
        .child(text(move || if ok() { yes } else { no }).text_size(px(13.5)).text_color(move || theme().foreground))
}

fn mini_bars(store: Store) -> impl IntoElement {
    let bars = crate::ui::bars::animated(store);
    view()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .h(px(30.0))
        .px(px(10.0))
        .rounded(px(15.0))
        .bg(rgb(0x111111))
        .child(
            (0..tiro_engine::wire::BANDS)
                .map(move |i| {
                    view().w(px(4.0)).rounded(px(2.0)).bg(rgb(0xffffff)).h(move || {
                        px(3.0 + 20.0 * bars.with(|b| b[i]))
                    })
                })
                .collect::<Vec<_>>(),
        )
}

fn models(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b) = (app.clone(), app.clone());
    let progress = move |part: VoicePart| {
        store.download.get().filter(|d| d.part == part).map(|d| {
            if d.total == 0 {
                "Preparando…".to_string()
            } else {
                format!(
                    "{:.0} % · {:.0} de {:.0} MB",
                    d.done as f64 * 100.0 / d.total as f64,
                    d.done as f64 / 1e6,
                    d.total as f64 / 1e6
                )
            }
        })
    };
    view()
        .gap(px(16.0))
        .child(card(
            "Voz (obligatorio, ~1,5 GB)",
            view()
                .gap(px(8.0))
                .child(note("Nemotron 3.5 ASR Streaming 0.6B escribe mientras hablas; Parakeet TDT 0.6B v3 corrige el texto completo al terminar. Corren en la CPU y usan la GPU dedicada si hay."))
                .child(part_line(store.speech_installed, move || progress(VoicePart::Speech), move || app::download(&a, VoicePart::Speech))),
        ))
        .child(card(
            "Pulido (opcional, ~5 GB)",
            view()
                .gap(px(8.0))
                .child(note("Gemma 4 E4B quita muletillas y repeticiones, corrige palabras mal oídas y, si lo activas, da formato de listas y párrafos."))
                .child(part_line(store.polish_installed, move || progress(VoicePart::Polish), move || app::download(&b, VoicePart::Polish))),
        ))
        .child(when(move || store.download_error.get().is_some(), move || {
            note(move || store.download_error.get().unwrap_or_default())
        }))
        .child(note(move || format!("Carpeta: {}", crate::paths::home().join("models").display())))
}

fn part_line(
    installed: Signal<bool>,
    progress: impl Fn() -> Option<String> + Copy + 'static,
    get: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(status_line(move || installed.get(), "Descargado", "No descargado"))
        .child(view().flex_1())
        .child(when(move || progress().is_some(), move || note(move || progress().unwrap_or_default())))
        .child(when(move || !installed.get() && progress().is_none(), move || btn("Descargar", true, get.clone())))
}

fn settings(app: App) -> impl IntoElement {
    let store = app.store;
    let (a1, a2, a3, a4, a5, a6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let shortcuts: Vec<(&'static str, &'static str)> = if cfg!(target_os = "macos") {
        vec![
            ("ctrl+alt+cmd+space", "⌃⌥⌘Espacio"),
            ("ctrl+alt+space", "⌃⌥Espacio"),
            ("ctrl+shift+space", "⌃⇧Espacio"),
        ]
    } else {
        // No Alt: releasing it moves the focus of the app in front to its menu bar.
        vec![
            ("ctrl+shift+space", "Ctrl+Shift+Espacio"),
            ("ctrl+shift+f12", "Ctrl+Shift+F12"),
        ]
    };
    let current_shortcut = move || {
        let s = store.settings.with(|s| s.shortcut.clone());
        shortcuts_static(&s)
    };
    view()
        .gap(px(16.0))
        .child(card(
            "Dictado",
            view()
                .gap(px(14.0))
                .child(row(
                    "Atajo",
                    "Pulsa una vez para empezar y otra para terminar.",
                    segmented(shortcuts, current_shortcut, move |k: &'static str| {
                        app::change_settings(&a1, |s| s.shortcut = k.to_string())
                    }),
                ))
                .child(when(move || store.shortcut_ok.get() == Some(false), || {
                    note("Ese atajo ya lo usa otra aplicación; elige otro.")
                }))
                .child(row(
                    "Pulido",
                    "Sin pulir: tal cual. Limpio: sin muletillas ni errores. Con formato: además listas y párrafos.",
                    segmented(
                        vec![(Polish::Off, "Sin pulir"), (Polish::Clean, "Limpio"), (Polish::Format, "Con formato")],
                        move || store.settings.with(|s| s.polish),
                        move |p| app::change_settings(&a2, |s| s.polish = p),
                    ),
                ))
                .child(row(
                    "Texto en vivo",
                    "Muestra las últimas palabras sobre las barras mientras hablas.",
                    toggle(move || store.settings.with(|s| s.live_text), move || {
                        app::change_settings(&a3, |s| s.live_text = !s.live_text)
                    }),
                )),
        ))
        .child(card(
            "Micrófono",
            view()
                .gap(px(6.0))
                .child(device_button(a4.clone(), None, "Predeterminado del sistema".to_string()))
                .child(each(
                    store.devices,
                    |d: &String| d.clone(),
                    move |d, _| {
                        let name = d.get_untracked();
                        device_button(a5.clone(), Some(name.clone()), name)
                    },
                )),
        ))
        .child(card(
            "Sistema",
            view().gap(px(14.0)).child(row(
                "Iniciar con el sistema",
                "Recomendado: Tiro queda listo en la bandeja para el atajo.",
                toggle(move || store.launch_at_login.get(), move || {
                    let on = !store.launch_at_login.get_untracked();
                    set_login(&a6, on, false)
                }),
            )),
        ))
}

/// The shortcut as one of the choices' static strings, so `segmented` can compare it.
fn shortcuts_static(s: &str) -> &'static str {
    [
        "ctrl+alt+cmd+space",
        "ctrl+alt+space",
        "ctrl+shift+space",
        "ctrl+shift+f12",
    ]
    .into_iter()
    .find(|k| *k == s)
    .unwrap_or(DEFAULT_SHORTCUT)
}

fn device_button(app: App, device: Option<String>, label: String) -> impl IntoElement {
    let store = app.store;
    let d2 = device.clone();
    button()
        .on_press(move || {
            let d = device.clone();
            app::change_settings(&app, |s| s.device = d)
        })
        .h(px(32.0))
        .px(px(12.0))
        .justify_center()
        .rounded(px(8.0))
        .bg(move || {
            if store.settings.with(|s| s.device == d2) {
                theme().accent
            } else {
                theme().background
            }
        })
        .child(text(label).text_size(px(13.0)).text_color(move || theme().foreground))
}

fn history(app: App) -> impl IntoElement {
    let store = app.store;
    let a = app.clone();
    view()
        .gap(px(12.0))
        .child(
            input()
                .value(move || store.query.get())
                .on_change(move |t: &str| {
                    store.query.set(t.to_owned());
                    app::refresh_history(&a);
                })
                .placeholder("Buscar en el historial")
                .h(px(36.0))
                .px(px(12.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(move || theme().input)
                .text_color(move || theme().foreground),
        )
        .child(note("Se guardan todos los dictados, también los cancelados o descartados."))
        .child(each(
            store.history,
            |d: &crate::history::Dictation| d.id,
            move |d, _| {
                let a = app.clone();
                let entry = d.get_untracked();
                let id = entry.id;
                let text_now = entry.text().to_string();
                let tag = if entry.inserted {
                    "Insertado"
                } else if entry.cancelled {
                    "Cancelado"
                } else if entry.used.is_some() {
                    "Copiado"
                } else {
                    "Sin usar"
                };
                view()
                    .p(px(12.0))
                    .gap(px(6.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .child(text(text_now.clone()).text_size(px(13.5)).text_color(move || theme().foreground))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(note(format!("{} · {}", when_text(entry.at), tag)))
                            .child(view().flex_1())
                            .child(btn("Copiar", false, move || {
                                crate::insert::copy(&text_now);
                            }))
                            .child(btn("Borrar", false, move || app::delete_entry(&a, id))),
                    )
            },
        ))
}

/// A Unix time in milliseconds as `día/mes hh:mm`, in UTC offset-free local-ish form.
fn when_text(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{d}/{m} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}
