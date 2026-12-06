//! The dashboard: what is set up and with which models, a sandbox that dictates as the
//! shortcut will, what the voice can do with an example of each, the settings, and the
//! history. Sections are a menu down the left; the content sits in a column of bounded width.

use crate::lang::{Lang, tr, trf};
use crate::app::{self, App, Store};
use crate::dictation::Phase;
use crate::history::Dictation;
use crate::setup;
use crate::update;
use crate::settings::{CAPS_LOCK, DEFAULT_SHORTCUT, Look, PASTE_LAST_KEYS, PasteKeys, Polish};
use crate::ui::widgets::{
    MONO, Dots, Variant, bezier, btn, card, dot_matrix, icon, icons, key_label, label, mark, motion, note, pulsing, rec_dot, rise, row,
    segmented, status_dot, toggle, tok,
};
use nsh_base::{button, input, theme};
use nsh_core::element::desktop::{launch_at_login, set_launch_at_login};
use nsh_core::prelude::*;
use tiro_engine::notes::{Change, Kind, Release};
use tiro_engine::types::VoicePart;

/// The content column's widest: lines of settings and history read badly wider.
const CONTENT_W: f32 = 920.0;
/// How far one line of a mouse wheel scrolls the sections, in points. The system's own is
/// 16, which at its three lines a notch moves 48 points: half of what a browser moves, slow
/// over the long lists of the history and the settings. 33.4 moves a notch about 100.
const WHEEL_LINE: f32 = 33.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Home,
    History,
    Words,
    Models,
    Settings,
    /// What changed in each version: a page of the settings.
    Versions,
}

pub fn dashboard(app: App) -> impl IntoElement {
    let section = signal(Section::Home);
    let store = app.store;
    app::list_devices(&app);
    app::check_models(&app);
    app::ask_gpu(&app);
    // The day may have turned since the last dictation: the home opens on today.
    app::refresh_history(&app);
    let login = store.launch_at_login;
    spawn(async move { login.set(launch_at_login().await) });
    // Without the voice models nothing dictates: the window asks for them before anything
    // else, unless the owner went to choose which ones.
    let choosing = signal(false);
    let gated = move || !store.speech_installed.get() && !choosing.get();
    // Tiro was just updated: it opens on the versions it moved between, over the section.
    crate::ui::in_language(store, move || {
        let (a, b, c) = (app.clone(), app.clone(), app.clone());
        view()
            .flex_1()
            .child(when(move || !gated(), move || sections(b.clone(), section)))
            .child(when(gated, move || gate(c.clone(), section, choosing)))
            .child(when(move || store.updated.with(Option::is_some), move || updated(a.clone(), section)))
    })
}

/// The voice models are not on disk: what happened, the parts the owner's choices need and
/// how far each has come, and the button that brings them down. Once the voice is there the
/// dashboard takes its place; the rest goes on coming down.
fn gate(app: App, section: Signal<Section>, choosing: Signal<bool>) -> impl IntoElement {
    let store = app.store;
    let (a, b) = (app.clone(), app);
    let plan = computed(move || app::plan(&store));
    let wants = move |part: VoicePart| move || plan.with(|p| p.contains(&part));
    let started = move || store.download.with(Option::is_some) || store.paused.get() || store.download_error.get().is_some();
    let whole = move || {
        plan.with(|p| setup::progress(p, |part| app::installed(&store, part), setup::coming(store.download.get(), store.kept.get()).map(|d| (d.part, d.done))))
    };
    let keys = store.settings.with_untracked(|s| key_label(s.dictate_keys()));
    let back = trf("Puedes cerrar esta ventana y seguir trabajando: la descarga continúa. En cuanto llegue la voz, {} vuelve a dictar.", &[&keys]);
    let from = trf("· PEDIDA DESDE {}", &[&keys.to_uppercase()]);
    let to_get = move || {
        let (done, total) = whole();
        SharedString::from(trf("Descargar · {}", &[&setup::gb(total.saturating_sub(done))]))
    };
    view().flex_1().bg(move || theme().background).child(
        scroll().flex_1().child(
            view()
                .w_full()
                .max_w(px(640.0))
                .self_center()
                .px(px(24.0))
                .py(px(36.0))
                .gap(px(16.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .pb(px(12.0))
                        .child(mark(32.0))
                        .child(text("Tiro").text_size(px(19.0)).font_weight(FontWeight::BOLD).text_color(move || theme().foreground)),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(status_dot(started, 0.0))
                        .child(label(move || if started() { tr("DESCARGANDO LOS MODELOS") } else { tr("MODELOS DE VOZ · NO ENCONTRADOS") }))
                        .child(when(move || store.asked.get(), move || label(from.clone()))),
                )
                .child(
                    text(move || if started() { tr("Recuperando la voz de Tiro") } else { tr("Tiro ya no encuentra su voz en este equipo") })
                        .text_size(px(30.0))
                        .line_height(px(36.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        if started() {
                            SharedString::from(back.clone())
                        } else {
                            tr("Los modelos que escuchan y escriben no están en la carpeta de Tiro: puede que se borraran al limpiar el disco o que se movieran. Sin ellos no se puede dictar, así que hay que descargarlos de nuevo.").into()
                        }
                    })
                    .text_size(px(15.0))
                    .line_height(px(23.0))
                    .text_color(move || theme().muted_foreground),
                )
                .child(crate::ui::setup::part(store, VoicePart::Speech, tr("Voz"), tr("Nemotron 3.5 y Parakeet Ultra")))
                .child(when(wants(VoicePart::Polish), move || {
                    crate::ui::setup::part(store, VoicePart::Polish, tr("Pulido"), "Gemma 4 E4B")
                }))
                .child(when(wants(VoicePart::Quality), move || {
                    crate::ui::setup::part(store, VoicePart::Quality, tr("Máxima calidad"), tr("Cohere Transcribe y Gemma 4 12B"))
                }))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(16.0))
                        .child(
                            view().flex_1().min_w(px(200.0)).child(
                                text(move || match store.download_error.get() {
                                    Some(error) => error,
                                    None => tr("La voz llega primero: en cuanto esté, ya puedes dictar.").to_string(),
                                })
                                .text_size(px(13.0))
                                .text_color(move || if store.download_error.get().is_some() { tok("warn") } else { theme().muted_foreground }),
                            ),
                        )
                        .child(
                            text(move || {
                                let (done, total) = whole();
                                let left = setup::left(total.saturating_sub(done), store.rate.get());
                                let so_far = trf("{} de {}", &[&setup::gb(done).trim_end_matches(" GB"), &setup::gb(total)]);
                                left.map_or(so_far.clone(), |left| format!("{so_far} · {left}"))
                            })
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.0))
                        .child(when(move || !started(), move || {
                            let a = a.clone();
                            btn(to_get, Variant::Primary, false, move || {
                                a.store.asked.set(false);
                                app::download_plan(&a)
                            })
                        }))
                        .child(when(started, move || {
                            let b = b.clone();
                            btn(
                                move || {
                                    SharedString::from(if store.download.get().is_some() {
                                        tr("Pausar")
                                    } else if store.download_error.get().is_some() {
                                        tr("Reintentar")
                                    } else {
                                        tr("Reanudar")
                                    })
                                },
                                Variant::Outline,
                                false,
                                move || {
                                    if b.store.download.get_untracked().is_some() {
                                        app::pause(&b)
                                    } else {
                                        app::download_plan(&b)
                                    }
                                },
                            )
                        }))
                        .child(btn(tr("Elegir qué modelos descargar"), Variant::Ghost, false, move || {
                            section.set(Section::Models);
                            choosing.set(true);
                        })),
                )
                .child(label(trf("CARPETA: {}", &[&crate::paths::home().join("models").display()]))),
        ),
    )
}

/// The menu and the section in sight.
fn sections(app: App, section: Signal<Section>) -> impl IntoElement {
    let (a1, a2, a3, a4, a5) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let store = app.store;
    view().flex_1().flex_row().bg(move || theme().background).child(sidebar(section, app.clone())).child(
        scroll().flex_1().wheel_line_height(px(WHEEL_LINE)).child(
            view()
                .w_full()
                .max_w(px(CONTENT_W))
                .self_center()
                .px(px(24.0))
                .pt(px(22.0))
                .pb(px(28.0))
                .gap(px(22.0))
                .child(when(move || section.get() == Section::Home, move || home(a1.clone(), section)))
                .child(when(move || section.get() == Section::History, move || history(a4.clone())))
                .child(when(move || section.get() == Section::Words, move || words(a5.clone())))
                .child(when(move || section.get() == Section::Models, move || models(a2.clone())))
                .child(when(move || section.get() == Section::Settings, move || settings(a3.clone(), section)))
                .child(when(move || section.get() == Section::Versions, move || versions(store, section))),
        ),
    )
}

/// The app's mark, the sections with what each
/// one holds, and whether Tiro is ready.
fn sidebar(section: Signal<Section>, app: App) -> impl IntoElement {
    let store = app.store;
    let item = move |s: Section, name: &'static str, about: &'static str| {
        // The versions are a page of the settings.
        let on = move || section.get() == s || (s == Section::Settings && section.get() == Section::Versions);
        button()
            .on_press(move || section.set(s))
            .cursor_pointer()
            .rounded(px(14.0))
            .border_1()
            .border_color(move || if on() { theme().border } else { tok("clear") })
            .bg(move || if on() { theme().secondary } else { tok("clear") })
            .transition_colors()
            .duration(motion::FAST)
            .hover(|st| st.bg(tok("hover")))
            .focus_visible(|st| st.outline(px(2.0)).outline_color(theme().ring))
            .child(
                view()
                    .w_full()
                    .flex_row()
                    .px(px(12.0))
                    .py(px(9.0))
                    .gap(px(9.0))
                    .child(
                        view()
                            .w(px(8.0))
                            .h(px(8.0))
                            .mt(px(6.0))
                            .rounded(px(4.0))
                            .bg(move || if on() { theme().primary } else { tok("clear") }),
                    )
                    .child(
                        view()
                            .flex_1()
                            .gap(px(2.0))
                            .child(
                                text(name)
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || if on() { theme().foreground } else { theme().muted_foreground }),
                            )
                            .child(
                                text(about)
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(move || theme().muted_foreground),
                            ),
                    ),
            )
    };
    let mark = mark(32.0);
    let ready = move || store.speech_installed.get() && store.shortcut_ok.get() != Some(false);
    view()
        .w(px(232.0))
        .px(px(14.0))
        .py(px(20.0))
        .gap(px(4.0))
        .border_r_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .px(px(8.0))
                .pb(px(16.0))
                .child(mark)
                .child(text("Tiro").text_size(px(19.0)).font_weight(FontWeight::BOLD).text_color(move || theme().foreground)),
        )
        .child(item(Section::Home, tr("Dictar"), tr("Habla y prueba cada función")))
        .child(item(Section::History, tr("Historial"), tr("Lo que ya dictaste")))
        .child(item(Section::Words, tr("Vocabulario"), tr("Nombres, siglas y textos guardados")))
        .child(item(Section::Models, tr("Modelos"), tr("Quién escucha y quién pule")))
        .child(item(Section::Settings, tr("Ajustes"), tr("Atajos, tema y versiones")))
        .child(view().flex_1())
        .child(when(move || update::news(&store).is_some(), move || update_card(app.clone())))
        .child(
            view()
                .gap(px(7.0))
                .p(px(12.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(move || theme().border)
                .child(label(tr("ESTADO")))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(status_dot(ready, 0.0))
                        .child(
                            text(move || {
                                if !store.speech_installed.get() {
                                    tr("Falta descargar la voz")
                                } else if store.shortcut_ok.get() == Some(false) {
                                    tr("Otra aplicación usa el atajo")
                                } else {
                                    tr("Listo, todo local")
                                }
                            })
                            // The card is as wide as the sidebar: a long state wraps inside it.
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(13.0))
                            .text_color(move || theme().foreground),
                        ),
                )
                .child(note(move || {
                    if !store.polish_installed.get() {
                        tr("Pulido: sin descargar")
                    } else if store.gpu.with(|g| g.as_ref().is_some_and(|g| g.holds_quality()))
                        && store.quality_installed.get()
                        && store.settings.with(|s| s.best_quality)
                    {
                        if app::on_apple_chip(&store) { tr("Pule: Gemma 4 12B, en tu chip") } else { tr("Pule: Gemma 4 12B, en la GPU") }
                    } else {
                        tr("Pule: Gemma 4 E4B")
                    }
                }))
                // A model missing: the way to the section that brings it down and shows how far.
                .child(when(
                    move || {
                        !(store.speech_installed.get() && store.polish_installed.get()) && section.get() != Section::Models
                    },
                    move || {
                        btn(
                            move || {
                                SharedString::from(if store.download.with(Option::is_some) {
                                    tr("Ver la descarga")
                                } else {
                                    tr("Descargar modelos")
                                })
                            },
                            Variant::Primary,
                            true,
                            move || section.set(Section::Models),
                        )
                    },
                )),
        )
        // The version in sight: the owner knows which one runs.
        .child(
            text(concat!("Tiro v", env!("CARGO_PKG_VERSION")))
                .font_family(MONO)
                .text_size(px(11.0))
                .px(px(12.0))
                .pt(px(4.0))
                .text_color(move || theme().muted_foreground),
        )
}

/// A newer Tiro is on offer: which, and the button to restart into it (or to see its page).
/// In sight from every section.
fn update_card(app: App) -> impl IntoElement {
    let store = app.store;
    view()
        .gap(px(9.0))
        .p(px(12.0))
        .rounded(px(14.0))
        .bg(move || tok("widget"))
        .border_1()
        .border_color(move || tok("widget-border"))
        .child(text(tr("NUEVA VERSIÓN")).font_family(MONO).text_size(px(11.0)).text_color(move || tok("widget-muted")))
        .child(
            text(move || update::news(&store).unwrap_or_default())
                .text_size(px(13.0))
                .line_height(px(18.0))
                .text_color(move || tok("widget-fg")),
        )
        .child(btn(move || update::button(&store), Variant::Primary, false, move || update::act(&app)))
}

fn title(kicker: &'static str, name: &'static str) -> impl IntoElement {
    rise(
        60.0,
        view()
            .gap(px(6.0))
            .child(label(kicker))
            .child(
                text(name)
                    .text_size(px(30.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
            ),
    )
}

/// The home: the shortcut to press, the sandbox, today's dictations and, beside them, what
/// today adds up to, what the voice does and the shortcuts. Opens on the owner's day.
fn home(app: App, section: Signal<Section>) -> impl IntoElement {
    let store = app.store;
    let keys = store.settings.with_untracked(|s| key_label(s.dictate_keys()));
    view()
        .gap(px(22.0))
        .child(rise(
            40.0,
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(
                    text(tr("Sigue dictando con"))
                        .text_size(px(28.0))
                        .font_weight(FontWeight::BOLD)
                        .letter_spacing(px(-0.6))
                        .text_color(move || theme().foreground),
                )
                .child(tapping(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .child(keys.split('+').map(|k| big_cap(k.to_string())).collect::<Vec<_>>()),
                )),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap(px(18.0))
                .child(
                    view()
                        .flex_grow(1.0)
                        .basis(px(400.0))
                        .min_w(px(0.0))
                        .gap(px(22.0))
                        .child(rise(80.0, stage(app.clone())))
                        .child(rise(140.0, today_list(store, section))),
                )
                .child(
                    view()
                        .flex_grow(1.0)
                        .basis(px(240.0))
                        .max_w(px(300.0))
                        .gap(px(14.0))
                        .child(rise(110.0, numbers(store)))
                        .child(rise(170.0, skills(store, section)))
                        .child(rise(230.0, shortcuts(store))),
                ),
        )
}

/// How many times the heading's keys are pressed as the home appears.
const TAPS: u32 = 3;

/// A key of the shortcut, large, on the brand's light: the heading's call to press it.
fn big_cap(k: String) -> impl IntoElement {
    view()
        .px(px(12.0))
        .py(px(4.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(move || theme().primary_foreground)
        .bg(move || theme().primary)
        .child(text(k).font_family(MONO).text_size(px(20.0)).font_weight(FontWeight::BOLD).text_color(move || theme().primary_foreground))
}

/// `child`, pressed twice as the shortcut is, three times as the home appears and then still:
/// a loop forever would keep the window drawing (still too when the system asks for reduced
/// motion).
fn tapping(child: impl IntoElement) -> View {
    let y = animated_value(0.0);
    if !reduce_motion() {
        spawn(async move {
            next_frame().await;
            let down = Timing::new(90.0, Easing::EaseIn).frame_rate(motion::AMBIENT_HZ);
            let up = Timing::new(140.0, bezier()).frame_rate(motion::AMBIENT_HZ);
            Animation::sequence([
                Animation::delay(900.0),
                Animation::timing(&y, 3.0, down),
                Animation::timing(&y, 0.0, up),
                Animation::timing(&y, 3.0, down),
                Animation::timing(&y, 0.0, up),
            ])
            .looped(Some(TAPS))
            .start();
        });
    }
    view().bind_translate_y(&y).child(child)
}

/// A shortcut as keys to press, one cap each.
fn keycaps(keys: &str) -> View {
    view().flex_row().flex_wrap().gap(px(4.0)).child(
        keys.split('+')
            .map(|k| {
                view()
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(move || theme().input)
                    .bg(move || theme().secondary)
                    .child(text(k.to_string()).font_family(MONO).text_size(px(11.0)).text_color(move || theme().foreground))
            })
            .collect::<Vec<_>>(),
    )
}

/// The sandbox, in the widget's look: it dictates as the shortcut will (bars, final pass,
/// polish) and shows the text here instead of inserting it.
fn stage(app: App) -> impl IntoElement {
    let store = app.store;
    let bars = crate::ui::bars::animated(store);
    let (a, b) = (app.clone(), app.clone());
    let busy = move || store.sandbox.get() && store.phase.get() != Phase::Idle;
    let listening = move || store.sandbox.get() && store.phase.get() == Phase::Recording;
    let hold = store.settings.with_untracked(|s| s.hold);
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(22.0))
        .p(px(24.0))
        .rounded(px(22.0))
        .bg(move || tok("widget"))
        .border_1()
        .border_color(move || tok("widget-border"))
        .child(
            view()
                .flex_grow(1.0)
                .basis(px(260.0))
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(when(listening, || rec_dot(true)))
                        .child(
                            text(move || match (store.phase.get(), store.sandbox.get()) {
                                (Phase::Recording, true) => tr("ESCUCHANDO"),
                                (Phase::Finishing, true) => tr("PROCESANDO"),
                                _ => tr("MICRÓFONO LISTO"),
                            })
                            .font_family(MONO)
                            .text_size(px(11.0))
                            .text_color(move || tok("widget-muted")),
                        ),
                )
                .child(
                    text(tr("Pulsa el atajo y habla. Tiro escribe donde esté el cursor."))
                        .text_size(px(22.0))
                        .line_height(px(27.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || tok("widget-fg")),
                )
                .child(
                    text(if CAPS_LOCK {
                        tr("dos veces para empezar y una para terminar, o mantenlo pulsado")
                    } else if hold {
                        tr("una vez para empezar y otra para terminar, o mantenlo pulsado")
                    } else {
                        tr("una vez para empezar y otra para terminar")
                    })
                    .text_size(px(13.0))
                    .line_height(px(19.0))
                    .text_color(move || tok("widget-muted")),
                )
                .child(when(
                    move || !store.sandbox_text.with(|t| t.is_empty()),
                    move || {
                        rise(
                            0.0,
                            view().p(px(12.0)).rounded(px(14.0)).bg(move || tok("widget-button")).child(
                                text(move || store.sandbox_text.get())
                                    .text_size(px(14.0))
                                    .line_height(px(21.0))
                                    .text_color(move || tok("widget-fg")),
                            ),
                        )
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(btn(
                            move || if listening() { tr("Terminar") } else { tr("Probar aquí") },
                            Variant::Primary,
                            false,
                            move || app::toggle(&a, true),
                        ))
                        .child(when(busy, move || {
                            let b = b.clone();
                            widget_btn(tr("Cancelar"), move || app::cancel(&b))
                        }))
                        .child(
                            text(tr("Probar aquí no inserta en ninguna parte: una tecla dicha aparece entre corchetes."))
                                .flex_1()
                                .min_w(px(160.0))
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(move || tok("widget-muted")),
                        ),
                ),
        )
        .child(
            view()
                .flex_grow(1.0)
                .basis(px(200.0))
                .min_h(px(110.0))
                .items_center()
                .justify_center()
                .child(dot_matrix(bars, 7, 5.0, 5.0, || Dots::Widget)),
        )
}

/// A quiet button on the widget's dark (or light) ground.
fn widget_btn(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .cursor_pointer()
        .h(px(40.0))
        .px(px(16.0))
        .items_center()
        .justify_center()
        .rounded(px(20.0))
        .bg(move || tok("widget-button"))
        .transition_all()
        .duration(motion::FAST)
        .hover(|s| s.bg(tok("widget-button-hover")))
        .active(|s| s.scale(0.96))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(tok("widget-fg")).outline_offset(px(2.0)))
        .child(text(label).text_size(px(13.5)).font_weight(FontWeight::MEDIUM).text_color(move || tok("widget-fg")))
}

/// Today's dictations, the newest first, each with its time, where it went and a copy.
fn today_list(store: Store, section: Signal<Section>) -> impl IntoElement {
    let empty = move || store.today.with(|d| d.list.is_empty());
    view()
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    text(tr("DICTADOS DE HOY"))
                        .font_family(MONO)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(move || theme().foreground),
                )
                .child(view().flex_1())
                .child(btn(tr("Ver todo el historial"), Variant::Ghost, false, move || section.set(Section::History))),
        )
        .child(when(empty, move || {
            view()
                .p(px(18.0))
                .rounded(px(18.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .child(note(tr("Aún no has dictado hoy. Pulsa el atajo en cualquier aplicación y aparecerá aquí.")))
        }))
        .child(when(
            move || !empty(),
            move || {
                view()
                    .rounded(px(18.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().card)
                    .overflow_hidden()
                    .child(each(
                        move || store.today.with(|d| d.list.iter().take(TODAY_ROWS).cloned().collect::<Vec<_>>()),
                        |d: &Dictation| d.id,
                        |d, i| today_row(d.get_untracked(), i),
                    ))
            },
        ))
}

/// The most of today's dictations the home lists; the history has the rest.
const TODAY_ROWS: usize = 30;

fn today_row(d: Dictation, i: ReadSignal<usize>) -> impl IntoElement {
    let text_now = d.text().to_string();
    let dropped = d.cancelled;
    let at = crate::history::clock(d.at, crate::history::utc_offset_ms());
    view()
        .flex_row()
        .items_start()
        .gap(px(16.0))
        .px(px(18.0))
        .py(px(13.0))
        .border_t_1()
        .border_color(move || if i.get() == 0 { tok("clear") } else { theme().border })
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.bg(theme().muted))
        .child(
            view()
                .w(px(84.0))
                .pt(px(2.0))
                .gap(px(4.0))
                .child(text(at).font_family(MONO).text_size(px(12.0)).text_color(move || theme().foreground))
                .child(label(outcome(&d))),
        )
        .child(
            text(text_now.clone())
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(14.0))
                .line_height(px(21.0))
                .text_color(move || if dropped { theme().muted_foreground } else { theme().foreground }),
        )
        .child(btn(tr("Copiar"), Variant::Ghost, false, move || {
            crate::insert::copy(&text_now);
        }))
}

/// What today adds up to: words, their pace and the days in a row, with this week's days.
fn numbers(store: Store) -> impl IntoElement {
    let big = |n: Box<dyn Fn() -> String>, what: Box<dyn Fn() -> &'static str>| {
        view()
            .flex_row()
            .items_end()
            .gap(px(8.0))
            .child(
                text(move || n())
                    .text_size(px(28.0))
                    .line_height(px(30.0))
                    .font_weight(FontWeight::BOLD)
                    .letter_spacing(px(-0.8))
                    .text_color(move || theme().foreground),
            )
            .child(text(move || what()).text_size(px(13.0)).pb(px(3.0)).text_color(move || theme().muted_foreground))
    };
    let letters: Vec<char> = tr("LMXJVSD").chars().collect();
    let week = (0..7usize)
        .map(|i| {
            let letters = letters.clone();
            let lit = move || store.today.with(|d| d.week[i]);
            let day = move || {
                let w = store.today.with(|d| d.weekday) as usize;
                letters.get((w + 1 + i) % 7).copied().unwrap_or(' ').to_string()
            };
            view()
                .flex_1()
                .items_center()
                .gap(px(5.0))
                .child(
                    view()
                        .w_full()
                        .h(px(20.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(move || if lit() { theme().primary } else { theme().input })
                        .bg(move || if lit() { theme().primary } else { tok("clear") })
                        .transition_colors()
                        .duration(motion::BASE),
                )
                .child(text(day).font_family(MONO).text_size(px(10.0)).text_color(move || theme().muted_foreground))
        })
        .collect::<Vec<_>>();
    view()
        .gap(px(12.0))
        .p(px(20.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(big(
            Box::new(move || store.today.with(|d| grouped(d.words))),
            Box::new(|| tr("palabras hoy")),
        ))
        .child(big(
            Box::new(move || store.today.with(|d| if d.wpm == 0 { "—".to_string() } else { d.wpm.to_string() })),
            Box::new(|| tr("palabras por minuto")),
        ))
        .child(big(
            Box::new(move || store.today.with(|d| d.streak.to_string())),
            Box::new(move || if store.today.with(|d| d.streak) == 1 { tr("día seguido") } else { tr("días seguidos") }),
        ))
        .child(view().flex_row().gap(px(6.0)).pt(px(4.0)).child(week))
}

/// `1284` as `1 284`, the thousands apart.
fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// How many lines of a list the owner wrote, as a state: `3 TEXTOS`, or `none`.
fn count(list: &str, one: &str, many: &str, none: &str) -> (String, bool) {
    match list.lines().filter(|l| !l.trim().is_empty()).count() {
        0 => (none.to_string(), false),
        1 => (format!("1 {one}"), true),
        n => (format!("{n} {many}"), true),
    }
}

fn on_off(on: bool) -> (String, bool) {
    (if on { tr("ACTIVA") } else { tr("APAGADA") }.to_string(), on)
}

/// One thing the voice does: its name, whether it is on, and an example of what is said.
/// Pressing it opens the section that sets it up.
fn skill(
    name: &'static str,
    said: &'static str,
    state: impl Fn() -> (String, bool) + Copy + 'static,
    open: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(open)
        .cursor_pointer()
        .rounded(px(12.0))
        .transition_all()
        .duration(motion::FAST)
        .hover(|s| s.bg(theme().muted).translate_x(px(2.0)))
        .active(|s| s.scale(0.98))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
        .child(
            view()
                .w_full()
                .px(px(12.0))
                .py(px(9.0))
                .gap(px(3.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(text(name).flex_1().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                        .child(
                            view()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(7.0))
                                .border_1()
                                .border_color(move || if state().1 { theme().primary } else { theme().input })
                                .bg(move || if state().1 { theme().primary } else { tok("clear") })
                                .child(
                                    text(move || state().0)
                                        .font_family(MONO)
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(move || if state().1 { theme().primary_foreground } else { theme().muted_foreground }),
                                ),
                        ),
                )
                .child(text(said).text_size(px(12.0)).line_height(px(17.0)).text_color(move || theme().muted_foreground)),
        )
}

/// What Tiro does with the voice, each with an example and the way to its settings.
fn skills(store: Store, section: Signal<Section>) -> impl IntoElement {
    let go = move |s: Section| move || section.set(s);
    view()
        .p(px(8.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(view().px(px(12.0)).pt(px(10.0)).pb(px(4.0)).child(label(tr("LO QUE HACE TU VOZ"))))
        .child(skill(
            tr("Pulido"),
            tr("Dices: «eh entonces nos vemos el el martes a las diez»"),
            move || match (store.settings.with(|s| s.polish != Polish::Off), store.polish_installed.get()) {
                (false, _) => on_off(false),
                (true, true) => on_off(true),
                (true, false) => (tr("FALTA EL MODELO").to_string(), false),
            },
            go(Section::Settings),
        ))
        .child(skill(
            tr("Teclas dichas"),
            tr("Dices: «ya subí los cambios, pulsa enter»"),
            move || on_off(store.settings.with(|s| s.voice_keys)),
            go(Section::Words),
        ))
        .child(skill(
            tr("Diccionario"),
            tr("Oye: «el repo de enes hache»"),
            move || store.settings.with(|s| count(&s.dictionary, tr("PALABRA"), tr("PALABRAS"), tr("VACÍO"))),
            go(Section::Words),
        ))
        .child(skill(
            tr("Textos guardados"),
            tr("Dices: «mi firma»"),
            move || store.settings.with(|s| count(&s.snippets, tr("TEXTO"), tr("TEXTOS"), tr("NINGUNO"))),
            go(Section::Words),
        ))
        .child(skill(
            tr("Por aplicación"),
            tr("Regla: «Code: sin pulir, enter»"),
            move || store.settings.with(|s| count(&s.apps, tr("REGLA"), tr("REGLAS"), tr("SIN REGLAS"))),
            go(Section::Settings),
        ))
}

/// The shortcuts that are on, always in sight: each one's name beside its keys.
fn shortcuts(store: Store) -> impl IntoElement {
    let line = |what: &'static str, keys: &str| {
        view()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(text(what).flex_1().text_size(px(13.0)).text_color(move || theme().foreground))
            .child(keycaps(keys))
    };
    let (keys, paste) = store.settings.with_untracked(|s| (key_label(s.dictate_keys()), s.paste_last));
    view()
        .gap(px(10.0))
        .p(px(18.0))
        .rounded(px(20.0))
        .bg(move || theme().secondary)
        .child(label(tr("ATAJOS")))
        .child(line(tr("Dictar"), &keys))
        .child(line(tr("Terminar"), "Esc"))
        .when(paste, |v| v.child(line(tr("Pegar el último"), &key_label(PASTE_LAST_KEYS))))
}

fn outcome(d: &Dictation) -> &'static str {
    if d.audio {
        tr("AUDIO GUARDADO")
    } else if d.inserted {
        tr("INSERTADO")
    } else if d.cancelled {
        tr("DESCARTADO")
    } else if d.used.is_some() {
        tr("COPIADO")
    } else {
        tr("SIN USAR")
    }
}

fn set_login(app: &App, on: bool) {
    let login = app.store.launch_at_login;
    spawn(async move {
        if let Err(e) = set_launch_at_login(on).await {
            eprintln!("tiro: launch at login: {e}");
        }
        crate::login::mark();
        login.set(launch_at_login().await);
    });
}

fn models(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c, d) = (app.clone(), app.clone(), app.clone(), app.clone());
    // Offered only with a dedicated GPU that holds it, or on a Mac with memory enough:
    // without one the quality models are several times slower than the fast ones.
    let offered = move || app::offers_quality(&store);
    let mac = move || app::on_apple_chip(&store);
    // What the quality level brings down first: the fast parts not on disk, kept as a reserve.
    let first = move || {
        [VoicePart::Speech, VoicePart::Polish].into_iter().filter(|p| !app::installed(&store, *p)).map(setup::size).sum()
    };
    view()
        .gap(px(16.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_end()
                .gap(px(12.0))
                .child(view().flex_1().child(title(tr("LOCALES, EN TU EQUIPO"), tr("Modelos"))))
                .child(when(move || store.gpu.with(|g| g.is_some()), move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(14.0))
                        .py(px(7.0))
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().secondary)
                        .child(view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || tok("ok")))
                        .child(
                            text(move || match store.gpu.get() {
                                Some(gpu) if gpu.shared => trf("{} · {} de memoria", &[&gpu.name, &gpu.memory().unwrap_or_default()]),
                                gpu => trf("GPU dedicada · {}", &[&gpu.map(|g| g.name).unwrap_or_default()]),
                            })
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || theme().foreground),
                        )
                })),
        )
        .child(when(offered, move || {
            let (a, b) = (a.clone(), b.clone());
            let there = move || store.quality_installed.get();
            // Chosen before it is on disk: choosing it brings it down, and the fast level
            // serves until it is there.
            let best = move || store.settings.with(|s| s.best_quality);
            rise(
                100.0,
                card(
                    tr("Nivel de calidad"),
                    view()
                        .gap(px(12.0))
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(12.0))
                                .child(level(
                                    tr("Rápido"),
                                    || tr("Parakeet Ultra y Gemma 4 E4B. En cualquier equipo."),
                                    move || !best(),
                                    move || app::change_settings(&a, |s| s.best_quality = false),
                                ))
                                .child(level(
                                    tr("Máxima calidad"),
                                    move || match (mac(), there()) {
                                        (true, true) => tr("Cohere Transcribe y Gemma 4 12B, en tu chip."),
                                        (true, false) => tr("Cohere Transcribe y Gemma 4 12B, en tu chip. Al elegirlo se descarga; hasta entonces, Tiro usa el rápido."),
                                        (false, true) => tr("Cohere Transcribe y Gemma 4 12B, en la GPU."),
                                        (false, false) => tr("Cohere Transcribe y Gemma 4 12B, en la GPU. Al elegirlo se descarga; hasta entonces, Tiro usa el rápido."),
                                    },
                                    best,
                                    move || {
                                        app::change_settings(&b, |s| s.best_quality = true);
                                        if !there() {
                                            app::download_plan(&b);
                                        }
                                    },
                                )),
                        )
                        .child(note(if mac() {
                            tr("Si los modelos grandes no cargan, Tiro usa el nivel rápido sin preguntar.")
                        } else {
                            tr("Si la GPU no está disponible, Tiro usa el nivel rápido sin preguntar.")
                        })),
                ),
            )
        }))
        .child(rise(
            160.0,
            card(
                tr("En este equipo"),
                view()
                    .child(part_line(
                        store,
                        VoicePart::Speech,
                        tr("Voz"),
                        tr("Nemotron 3.5 escucha mientras hablas; Parakeet Ultra escribe el texto definitivo."),
                        || 0,
                        move || app::download(&c, VoicePart::Speech),
                    ))
                    .child(part_line(
                        store,
                        VoicePart::Polish,
                        tr("Pulido"),
                        tr("Gemma 4 E4B quita muletillas y rectificaciones. Opcional."),
                        || 0,
                        move || app::download(&d, VoicePart::Polish),
                    ))
                    .child(when(offered, move || {
                        let app = app.clone();
                        part_line(
                            store,
                            VoicePart::Quality,
                            if mac() { tr("Máxima calidad, para un Mac con 24 GB") } else { tr("Máxima calidad, para GPU") },
                            tr("Oye y pule mejor: 180 de 186 textos de prueba frente a 175; en español, 3,6 % de palabras erradas frente a 4,6 %. Trae también la voz y el pulido, que quedan de reserva."),
                            first,
                            move || {
                                // Chosen as it is asked for: the plan brings the fast parts first.
                                app::change_settings(&app, |s| s.best_quality = true);
                                app::download_plan(&app);
                            },
                        )
                    })),
            ),
        ))
        .child(when(move || store.download_error.get().is_some(), move || {
            text(move || store.download_error.get().unwrap_or_default()).text_size(px(13.0)).text_color(move || tok("warn"))
        }))
        .child(label(trf("CARPETA: {}", &[&crate::paths::home().join("models").display()])))
}

/// One of the two levels, as a choice: lit when it is the one chosen.
fn level(
    name: &'static str,
    about: impl Fn() -> &'static str + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(choose)
        .cursor_pointer()
        .accessibility_label(name)
        .flex_1()
        .min_w(px(240.0))
        .flex_row()
        .items_start()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(18.0))
        .border_2()
        .border_color(move || if on() { theme().foreground } else { theme().border })
        .bg(move || theme().background)
        .transition_colors()
        .duration(motion::BASE)
        .hover(|s| s.border_color(theme().muted_foreground))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .mt(px(2.0))
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(9.0))
                .border_2()
                .border_color(move || if on() { theme().foreground } else { theme().input })
                .items_center()
                .justify_center()
                .child(when(on, || view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || theme().foreground))),
        )
        .child(
            view()
                .flex_1()
                .gap(px(4.0))
                .child(
                    text(name)
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(note(about)),
        )
}

/// A part of the models: what it is, and whether it is on disk, coming down, or to download;
/// `first` is the bytes of the parts it brings down before itself.
fn part_line(
    store: Store,
    part: VoicePart,
    name: &'static str,
    about: &'static str,
    first: impl Fn() -> u64 + Copy + 'static,
    get: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    let bytes = setup::size(part);
    let there = move || app::installed(&store, part);
    let coming = move || store.download.get().filter(|d| d.part == part);
    let on_disk = trf("En el equipo · {}", &[&setup::gb(bytes)]);
    let to_get = move || SharedString::from(trf("Descargar · {}", &[&setup::gb(bytes + first())]));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(16.0))
        .py(px(14.0))
        .border_b(px(1.0))
        .border_color(move || theme().border)
        .child(
            view()
                .flex_1()
                .min_w(px(260.0))
                .gap(px(3.0))
                .child(text(name).text_size(px(15.0)).font_weight(FontWeight::MEDIUM).text_color(move || theme().foreground))
                .child(note(about)),
        )
        .child(when(there, move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(status_dot(|| true, 0.0))
                .child(text(on_disk.clone()).font_family(MONO).text_size(px(13.0)).text_color(move || tok("ok")))
        }))
        .child(when(move || !there() && coming().is_some(), move || {
            pulsing(view(), 1600.0, 0.0).child(label(move || {
                coming().map_or(String::new(), |d| {
                    if d.total == 0 {
                        tr("PREPARANDO…").to_string()
                    } else {
                        trf("{} DE {}", &[&setup::gb(d.done).trim_end_matches(" GB"), &setup::gb(d.total)])
                    }
                })
            }))
        }))
        .child(when(move || !there() && coming().is_none(), move || {
            btn(to_get, Variant::Primary, false, get.clone())
        }))
}

/// A field of several lines kept in the settings as it is typed.
fn area(
    value: impl Fn() -> String + 'static,
    on_change: impl Fn(&str) + 'static,
    placeholder: &'static str,
) -> impl IntoElement {
    input()
        .multiline(true)
        .value(value)
        .on_change(on_change)
        .placeholder(placeholder)
        .h(px(170.0))
        .p(px(12.0))
        .font_family(MONO)
        .text_size(px(13.0))
        .rounded(px(14.0))
        .bg(move || theme().muted)
        .border_1()
        .border_color(move || theme().border)
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.border_color(theme().input))
        .focus(|s| s.border_color(theme().muted_foreground))
        .text_color(move || theme().foreground)
}

/// The owner's words and saved texts.
fn words(app: App) -> impl IntoElement {
    let (a, b) = (app.clone(), app.clone());
    view()
        .gap(px(16.0))
        .child(title(tr("TUS PALABRAS"), tr("Vocabulario")))
        .child(rise(100.0, card(tr("Diccionario"), dictionary(a))))
        .child(rise(160.0, card(tr("Textos guardados"), saved_texts(b))))
        .child(rise(
            220.0,
            card(
                tr("Teclas dichas"),
                view()
                    .gap(px(8.0))
                    .child(note(tr("Al final de un dictado: «pulsa enter» lo envía y «fin del dictado» lo termina. En medio: «punto y aparte» o «nuevo párrafo» abre un párrafo y «salto de línea» una línea.")))
                    .child(note(tr("Como dictado entero: «pulsa enter», «pulsa tab», «pulsa escape», «pulsa borrar», «deshaz eso», «rehaz eso», «selecciona todo». Se apagan en Ajustes."))),
            ),
        ))
}

/// A one-line field of the vocabulary.
fn field(
    value: impl Fn() -> String + 'static,
    on_change: impl Fn(&str) + 'static,
    placeholder: &'static str,
) -> nsh_base::Input {
    input()
        .value(value)
        .on_change(on_change)
        .placeholder(placeholder)
        .h(px(40.0))
        .px(px(14.0))
        .text_size(px(14.0))
        .rounded(px(20.0))
        .bg(move || theme().muted)
        .border_1()
        .border_color(move || theme().border)
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.border_color(theme().input))
        .focus(|s| s.border_color(theme().muted_foreground))
        .text_color(move || theme().foreground)
}

/// A way a word is heard, as a tag.
fn chip(t: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .h(px(26.0))
        .px(px(10.0))
        .justify_center()
        .rounded(px(13.0))
        .bg(move || theme().secondary)
        .child(text(move || format!("«{}»", t())).text_size(px(12.5)).text_color(move || theme().secondary_foreground))
}

/// Text that is stripped of what would break the dictionary's lines.
fn clean(s: &str) -> String {
    s.replace(['=', '|', '\n'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The dictionary as a table: each word, the ways Tiro may hear it and what it does; a
/// form to add or change one, and a line to try them on.
fn dictionary(app: App) -> impl IntoElement {
    let store = app.store;
    let (query, open, editing) = (signal(String::new()), signal(false), signal(None::<usize>));
    let (word, heard, trial) = (signal(String::new()), signal(String::new()), signal(String::new()));
    let list = move || store.settings.with(|s| crate::voice::dictionary_list(&s.dictionary));
    let start = move |at: Option<usize>| {
        let (w, h) = at.and_then(|i| list().into_iter().nth(i)).map(|(w, h)| (w, h.join(", "))).unwrap_or_default();
        word.set(w);
        heard.set(h);
        editing.set(at);
        open.set(true);
    };
    let a = app.clone();
    let save = move || {
        let w = clean(&word.get_untracked());
        if w.is_empty() {
            return;
        }
        let mut h: Vec<String> = heard.get_untracked().split(',').map(clean).filter(|x| !x.is_empty()).collect();
        h.dedup();
        let at = editing.get_untracked();
        app::change_settings(&a, |s| {
            let mut l = crate::voice::dictionary_list(&s.dictionary);
            let same = l.iter().position(|(t, _)| t.eq_ignore_ascii_case(&w));
            match at.or(same) {
                Some(i) if i < l.len() => l[i] = (w, h),
                _ => l.push((w, h)),
            }
            s.dictionary = crate::voice::dictionary_text(&l);
        });
        open.set(false);
    };
    let rows = move || {
        let q = query.get().to_lowercase();
        list()
            .into_iter()
            .enumerate()
            .filter(|(_, (w, h))| q.is_empty() || w.to_lowercase().contains(&q) || h.iter().any(|x| x.to_lowercase().contains(&q)))
            .map(|(i, (w, h))| (i, w, h))
            .collect::<Vec<_>>()
    };
    let head = move |t: &'static str, w: Option<f32>| {
        let l = view().child(label(t));
        match w {
            Some(w) => l.w(px(w)),
            None => l.flex_1(),
        }
    };
    view()
        .gap(px(14.0))
        .child(note(tr("Nombres y palabras que Tiro debe escribir a tu manera. Dile cómo podría oírlas y las corregirá siempre, con o sin pulido; sin eso, son pistas para el pulido.")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(field(move || query.get(), move |t: &str| query.set(t.to_owned()), tr("Buscar palabras")).flex_1().min_w(px(200.0)))
                .child(btn(tr("Añadir palabra"), Variant::Primary, false, move || start(None))),
        )
        .child(when(move || open.get(), move || {
            let save = save.clone();
            view()
                .gap(px(10.0))
                .p(px(14.0))
                .rounded(px(16.0))
                .bg(move || theme().muted)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(view().gap(px(6.0)).w(px(220.0)).child(label(tr("SE ESCRIBE"))).child(field(
                            move || word.get(),
                            move |t: &str| word.set(t.to_owned()),
                            tr("Kubernetes"),
                        )))
                        .child(view().gap(px(6.0)).flex_1().min_w(px(240.0)).child(label(tr("TIRO PODRÍA OÍR · SEPARA CON COMAS"))).child(field(
                            move || heard.get(),
                            move |t: &str| heard.set(t.to_owned()),
                            tr("cuber netis, cube netes"),
                        ))),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(btn(tr("Cancelar"), Variant::Ghost, false, move || open.set(false)))
                        .child(btn(tr("Guardar"), Variant::Primary, false, save)),
                )
        }))
        .child(
            view()
                .child(
                    view()
                        .flex_row()
                        .gap(px(12.0))
                        .pb(px(8.0))
                        .child(head(tr("SE ESCRIBE"), Some(170.0)))
                        .child(head(tr("TIRO PODRÍA OÍR"), None))
                        .child(head(tr("QUÉ HACE"), Some(150.0)))
                        .child(view().w(px(170.0))),
                )
                .child(each(rows, |r: &(usize, String, Vec<String>)| r.0, move |r, _| {
                    let a = app.clone();
                    let fixes = move || r.with(|x| !x.2.is_empty());
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .py(px(8.0))
                        .border_t_1()
                        .border_t_color(move || theme().border)
                        .child(
                            text(move || r.with(|x| x.1.clone()))
                                .w(px(170.0))
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .child(each(move || r.with(|x| x.2.clone()), |h: &String| h.clone(), |h, _| chip(move || h.get())))
                                .child(when(move || !fixes(), || note(tr("Nada aún")))),
                        )
                        .child(
                            text(move || if fixes() { tr("Se corrige siempre") } else { tr("Pista de ortografía") })
                                .w(px(150.0))
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || if fixes() { tok("ok") } else { theme().muted_foreground }),
                        )
                        .child(
                            view()
                                .w(px(170.0))
                                .flex_row()
                                .justify_end()
                                .gap(px(2.0))
                                .child(btn(tr("Editar"), Variant::Ghost, false, move || start(Some(r.get_untracked().0))))
                                .child(btn(tr("Borrar"), Variant::Ghost, false, move || {
                                    let i = r.get_untracked().0;
                                    app::change_settings(&a, |s| {
                                        let mut l = crate::voice::dictionary_list(&s.dictionary);
                                        if i < l.len() {
                                            l.remove(i);
                                        }
                                        s.dictionary = crate::voice::dictionary_text(&l);
                                    });
                                })),
                        )
                }))
                .child(when(move || rows().is_empty(), move || {
                    view().py(px(12.0)).border_t_1().border_t_color(move || theme().border).child(note(move || {
                        if query.get().is_empty() { tr("Aún no hay palabras. Añade la primera.") } else { tr("Ninguna palabra coincide.") }
                    }))
                })),
        )
        .child(
            view()
                .gap(px(8.0))
                .p(px(14.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(move || theme().border)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(icons::MIC, 16.0, || theme().muted_foreground))
                        .child(label(tr("PRUÉBALO · ESCRIBE LO QUE TIRO OIRÍA"))),
                )
                .child(field(move || trial.get(), move |t: &str| trial.set(t.to_owned()), tr("le pedí a clawed que lo revise")))
                .child(when(move || !trial.get().trim().is_empty(), move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(4.0))
                        .child(icon(icons::ARROW, 16.0, || theme().muted_foreground))
                        .child(
                            text(move || store.settings.with(|s| crate::voice::replace(&trial.get(), &s.dictionary)))
                                .flex_1()
                                .text_size(px(15.0))
                                .text_color(move || theme().foreground),
                        )
                })),
        )
}

/// Changes the saved texts as a list.
fn edit_snippets(app: &App, f: impl FnOnce(&mut Vec<(String, String)>)) {
    app::change_settings(app, |s| {
        let mut l = crate::voice::snippet_list(&s.snippets);
        f(&mut l);
        s.snippets = crate::voice::snippet_text(&l);
    })
}

/// The saved texts: a list to find one in, and beside it the one chosen, with what saying
/// its phrase writes.
fn saved_texts(app: App) -> impl IntoElement {
    let store = app.store;
    let (query, sel) = (signal(String::new()), signal(0_usize));
    let list = move || store.settings.with(|s| crate::voice::snippet_list(&s.snippets));
    let cur = move || list().into_iter().nth(sel.get());
    let rows = move || {
        let q = query.get().to_lowercase();
        list()
            .into_iter()
            .enumerate()
            .filter(|(_, (t, x))| q.is_empty() || t.to_lowercase().contains(&q) || x.to_lowercase().contains(&q))
            .map(|(i, (t, x))| (i, t, x))
            .collect::<Vec<_>>()
    };
    let (a, b, c, d) = (app.clone(), app.clone(), app.clone(), app);
    view()
        .gap(px(14.0))
        .child(note(tr("Di solo su frase y Tiro escribe el texto entero donde está el cursor.")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(18.0))
                .child(
                    view()
                        .w(px(250.0))
                        .flex_grow(1.0)
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(field(move || query.get(), move |t: &str| query.set(t.to_owned()), tr("Buscar")).flex_1())
                                .child(btn(tr("Nuevo"), Variant::Outline, false, move || {
                                    let n = list().len();
                                    edit_snippets(&a, |l| l.push((String::new(), String::new())));
                                    query.set(String::new());
                                    sel.set(n);
                                })),
                        )
                        .child(each(rows, |r: &(usize, String, String)| r.0, move |r, _| {
                            let on = move || sel.get() == r.with(|x| x.0);
                            button()
                                .on_press(move || sel.set(r.get_untracked().0))
                                .cursor_pointer()
                                .px(px(12.0))
                                .py(px(9.0))
                                .gap(px(2.0))
                                .rounded(px(14.0))
                                .bg(move || if on() { theme().secondary } else { tok("clear") })
                                .transition_colors()
                                .duration(motion::FAST)
                                .hover(move |s| if on() { s } else { s.bg(tok("hover")) })
                                .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
                                .child(
                                    text(move || r.with(|x| if x.1.trim().is_empty() { tr("Sin frase").to_string() } else { format!("«{}»", x.1) }))
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || theme().foreground),
                                )
                                .child(
                                    text(move || r.with(|x| x.2.lines().next().unwrap_or_default().to_string()))
                                        .number_of_lines(1)
                                        .text_size(px(12.5))
                                        .text_color(move || theme().muted_foreground),
                                )
                        }))
                        .child(when(move || rows().is_empty(), move || {
                            view().px(px(12.0)).py(px(8.0)).child(note(move || {
                                if query.get().is_empty() { tr("Aún no hay textos guardados.") } else { tr("Ninguno coincide.") }
                            }))
                        })),
                )
                .child(
                    view()
                        .flex_grow(999.0)
                        .basis(px(380.0))
                        .min_w(px(0.0))
                        .child(when(move || cur().is_some(), move || {
                            let (b, c, d) = (b.clone(), c.clone(), d.clone());
                            view()
                                .gap(px(14.0))
                                .p(px(16.0))
                                .rounded(px(16.0))
                                .bg(move || theme().muted)
                                .child(view().gap(px(6.0)).child(label(tr("CUANDO DICES SOLO"))).child(field(
                                    move || cur().map(|c| c.0).unwrap_or_default(),
                                    move |t: &str| {
                                        let i = sel.get_untracked();
                                        edit_snippets(&b, |l| if let Some(x) = l.get_mut(i) { x.0 = t.to_owned() });
                                    },
                                    tr("mi correo"),
                                )))
                                .child(
                                    view()
                                        .gap(px(6.0))
                                        .child(label(tr("TIRO ESCRIBE")))
                                        .child(
                                            input()
                                                .multiline(true)
                                                .value(move || cur().map(|c| c.1).unwrap_or_default())
                                                .on_change(move |t: &str| {
                                                    let i = sel.get_untracked();
                                                    edit_snippets(&c, |l| if let Some(x) = l.get_mut(i) { x.1 = t.to_owned() });
                                                })
                                                .placeholder(tr("ana@ejemplo.com"))
                                                .h(px(110.0))
                                                .p(px(12.0))
                                                .text_size(px(14.0))
                                                .rounded(px(14.0))
                                                .bg(move || theme().card)
                                                .border_1()
                                                .border_color(move || theme().border)
                                                .transition_colors()
                                                .duration(motion::FAST)
                                                .hover(|s| s.border_color(theme().input))
                                                .focus(|s| s.border_color(theme().muted_foreground))
                                                .text_color(move || theme().foreground),
                                        )
                                        .child(note(tr("Se escribe tal cual: con sus saltos de línea, símbolos y enlaces."))),
                                )
                                .child(
                                    view()
                                        .gap(px(8.0))
                                        .child(label(tr("ASÍ QUEDA")))
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .h(px(30.0))
                                                        .px(px(12.0))
                                                        .rounded(px(15.0))
                                                        .bg(tok("widget"))
                                                        .child(icon(icons::MIC, 14.0, || tok("widget-fg")))
                                                        .child(
                                                            text(move || format!("«{}»", cur().map(|c| c.0).unwrap_or_default().trim()))
                                                                .text_size(px(13.5))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(tok("widget-fg")),
                                                        ),
                                                )
                                                .child(icon(icons::ARROW, 16.0, || theme().muted_foreground)),
                                        )
                                        .child(
                                            view().p(px(12.0)).rounded(px(14.0)).bg(move || theme().card).border_1().border_color(move || theme().border).child(
                                                text(move || cur().map(|c| c.1).unwrap_or_default())
                                                    .text_size(px(14.5))
                                                    .line_height(px(21.0))
                                                    .text_color(move || theme().foreground),
                                            ),
                                        ),
                                )
                                .child(view().flex_row().justify_end().child(btn(tr("Borrar"), Variant::Ghost, false, move || {
                                    let i = sel.get_untracked();
                                    edit_snippets(&d, |l| if i < l.len() { l.remove(i); });
                                    sel.set(0);
                                })))
                        }))
                        .child(when(move || cur().is_none(), || {
                            view().p(px(16.0)).child(note(tr("Pulsa Nuevo para guardar un texto y dictarlo con una frase.")))
                        })),
                ),
        )
}

fn settings(app: App, section: Signal<Section>) -> impl IntoElement {
    let store = app.store;
    let (a1, a2, a4, a5, a6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (b1, b2, b3, b4, b5, b6, b7, b8) =
        (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (c2, c3, c4, c5, c6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (c7, c7b, c8, c9, c10) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (u1, u2) = (app.clone(), app.clone());
    let shortcuts: Vec<(&'static str, &'static str)> = if cfg!(target_os = "macos") {
        vec![
            ("ctrl+alt+cmd+space", "⌃⌥⌘Espacio"),
            ("ctrl+alt+space", "⌃⌥Espacio"),
            ("ctrl+shift+space", "⌃⇧Espacio"),
        ]
    } else {
        vec![
            ("ctrl+alt+space", tr("Ctrl+Alt+Espacio")),
            ("ctrl+shift+space", tr("Ctrl+Shift+Espacio")),
            ("ctrl+shift+f12", "Ctrl+Shift+F12"),
        ]
    };
    let current_shortcut = move || {
        let s = store.settings.with(|s| s.shortcut.clone());
        shortcuts_static(&s)
    };
    view()
        .gap(px(16.0))
        .child(title(tr("PREFERENCIAS"), tr("Ajustes")))
        .child(rise(
            100.0,
            card(
                tr("Dictado"),
                view()
                    .gap(px(14.0))
                    .child(when(|| CAPS_LOCK, move || {
                        row(
                            tr("Atajo"),
                            tr("Toca dos veces para empezar y una para terminar, o mantenlo pulsado mientras hablas. Las mayúsculas no cambian."),
                            label(move || store.settings.with(|s| key_label(s.dictate_keys()))),
                        )
                    }))
                    .child(when(|| !CAPS_LOCK, move || {
                        let (a1, shortcuts) = (a1.clone(), shortcuts.clone());
                        row(
                            tr("Atajo"),
                            tr("Pulsa una vez para empezar y otra para terminar, o mantenlo pulsado mientras hablas."),
                            segmented(shortcuts, current_shortcut, move |k: &'static str| {
                                app::change_settings(&a1, |s| s.shortcut = k.to_string())
                            }),
                        )
                    }))
                    .child(when(move || store.shortcut_ok.get() == Some(false), || {
                        note(tr("Ese atajo ya lo usa otra aplicación; elige otro."))
                    }))
                    .child(row(
                        tr("Pulido"),
                        tr("Sin pulir: tal cual. Limpio: sin muletillas ni errores. Con formato: además listas y párrafos."),
                        segmented(
                            vec![(Polish::Off, tr("Sin pulir")), (Polish::Clean, tr("Limpio")), (Polish::Format, tr("Con formato"))],
                            move || store.settings.with(|s| s.polish),
                            move |p| app::change_settings(&a2, |s| s.polish = p),
                        ),
                    ))
                    .child(when(|| !CAPS_LOCK, move || {
                        let b1 = b1.clone();
                        row(
                            tr("Mantener para hablar"),
                            tr("Mantén el atajo pulsado y suéltalo al terminar. Un toque corto sigue empezando y terminando."),
                            toggle(move || store.settings.with(|s| s.hold), move || {
                                app::change_settings(&b1, |s| s.hold = !s.hold)
                            }),
                        )
                    }))
                    .child(row(
                        tr("Terminar al callar"),
                        tr("El dictado termina solo tras ese silencio, sin pulsar nada."),
                        segmented(
                            vec![(0, "No"), (2, "2 s"), (3, "3 s"), (5, "5 s")],
                            move || store.settings.with(|s| s.auto_stop_s),
                            move |n| app::change_settings(&b2, |s| s.auto_stop_s = n),
                        ),
                    ))
                    .child(row(
                        tr("Atajo sin pulido"),
                        tr("El mismo atajo con Shift dicta tal cual, para un nombre, una ruta o un comando."),
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(label(move || store.settings.with(|s| key_label(&s.raw_dictate_keys()))))
                            .child(toggle(move || store.settings.with(|s| s.raw_shortcut), move || {
                                app::change_settings(&b3, |s| s.raw_shortcut = !s.raw_shortcut)
                            })),
                    ))
                    .child(row(
                        tr("Pegar el último dictado"),
                        tr("Lo pega otra vez donde estés: por si fue a otro sitio o a ninguno."),
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(label(key_label(PASTE_LAST_KEYS)))
                            .child(toggle(move || store.settings.with(|s| s.paste_last), move || {
                                app::change_settings(&b4, |s| s.paste_last = !s.paste_last)
                            })),
                    ))
                    .child(row(
                        tr("Silenciar los altavoces al dictar"),
                        tr("Lo que suena no llega al micrófono; vuelven al terminar."),
                        toggle(move || store.settings.with(|s| s.mute), move || {
                            app::change_settings(&c2, |s| s.mute = !s.mute)
                        }),
                    ))
                    .child(row(
                        tr("Texto en vivo"),
                        tr("Lo que se va oyendo, hasta tres líneas sobre el widget mientras dictas. No se escribe nada hasta que terminas."),
                        toggle(move || store.settings.with(|s| s.live_text), move || {
                            app::change_settings(&c10, |s| s.live_text = !s.live_text)
                        }),
                    ))
                    .child(when(|| cfg!(windows), move || {
                        let c3 = c3.clone();
                        row(
                            tr("Sonidos"),
                            tr("Un tono corto al empezar y al terminar."),
                            toggle(move || store.settings.with(|s| s.sounds), move || {
                                app::change_settings(&c3, |s| s.sounds = !s.sounds)
                            }),
                        )
                    })),
            ),
        ))
        .child(rise(
            130.0,
            card(
                tr("Inserción"),
                view()
                    .gap(px(14.0))
                    .child(row(
                        tr("Teclas dichas"),
                        tr("«Pulsa enter», «punto y aparte», «deshaz eso»: la lista está en Vocabulario."),
                        toggle(move || store.settings.with(|s| s.voice_keys), move || {
                            app::change_settings(&b5, |s| s.voice_keys = !s.voice_keys)
                        }),
                    ))
                    .child(row(
                        tr("Enviar al insertar"),
                        tr("Pulsa Enter después de cada inserción: para chats y asistentes."),
                        toggle(move || store.settings.with(|s| s.auto_submit), move || {
                            app::change_settings(&b6, |s| s.auto_submit = !s.auto_submit)
                        }),
                    ))
                    .child(when(|| cfg!(windows), move || {
                        let b7 = b7.clone();
                        row(
                            tr("Teclas para pegar"),
                            tr("Ctrl+V sirve en casi todo. En las terminales que Tiro conoce elige él las teclas."),
                            segmented(
                                vec![
                                    (PasteKeys::CtrlV, "Ctrl+V"),
                                    (PasteKeys::CtrlShiftV, "Ctrl+Shift+V"),
                                    (PasteKeys::ShiftInsert, "Shift+Insert"),
                                ],
                                move || store.settings.with(|s| s.paste_keys),
                                move |k| app::change_settings(&b7, |s| s.paste_keys = k),
                            ),
                        )
                    }))
                    .child(when(|| crate::elevate::can_elevate() || crate::elevate::elevated(None) == Some(true), move || {
                        let b8 = b8.clone();
                        row(
                            tr("Iniciar Tiro como administrador"),
                            tr("No hace falta. Windows no deja que un programa normal escriba en una ventana abierta como administrador: ahí Tiro deja el texto copiado y lo pegas tú. Actívalo solo si dictas a menudo en ventanas así; Windows pedirá permiso una vez. Tiro, sus modelos y tu programa propio tendrán entonces todos los permisos, y otro programa de tu cuenta podría usar a Tiro para conseguirlos."),
                            toggle(move || store.settings.with(|s| s.elevated), move || {
                                app::set_elevated(&b8, !b8.store.settings.with_untracked(|s| s.elevated), true)
                            }),
                        )
                    })),
            ),
        ))
        .child(rise(
            145.0,
            card(
                tr("Por aplicación"),
                view()
                    .gap(px(12.0))
                    .child(note(tr("Una línea por programa, con lo que cambia en él: «Code: sin pulir, enter». Vale: sin pulir, limpio, con formato, enter, sin enter, terminal, sin terminal, ctrl+v, ctrl+shift+v, shift+insert. El nombre es el del programa (Code, chrome, WindowsTerminal). «terminal» es para un programa con una terminal dentro: el texto largo entra en trozos, para que Claude Code o Codex lo muestren entero.")))
                    .child(area(
                        move || store.settings.with(|s| s.apps.clone()),
                        move |t: &str| app::change_settings(&c4, |s| s.apps = t.to_owned()),
                        tr("Code: sin pulir, enter\nCursor: terminal\nslack: limpio, enter"),
                    ))
                    .child(row(
                        tr("Programa propio"),
                        tr("La ruta de un programa tuyo: recibe cada texto por su entrada y Tiro usa lo que escriba en su salida."),
                        input()
                            .value(move || store.settings.with(|s| s.hook.clone()))
                            .on_change(move |t: &str| app::change_settings(&c5, |s| s.hook = t.to_owned()))
                            .placeholder(tr("C:\\ruta\\programa.exe"))
                            .w(px(280.0))
                            .h(px(36.0))
                            .px(px(12.0))
                            .font_family(MONO)
                            .text_size(px(12.5))
                            .rounded(px(12.0))
                            .bg(move || theme().muted)
                            .border_1()
                            .border_color(move || theme().border)
                            .focus(|s| s.border_color(theme().muted_foreground))
                            .text_color(move || theme().foreground),
                    )),
            ),
        ))
        .child(rise(
            160.0,
            card(
                tr("Micrófono"),
                view()
                    .gap(px(2.0))
                    .child(device_button(a4.clone(), None, tr("Predeterminado del sistema").to_string()))
                    .child(each(
                        store.devices,
                        |d: &String| d.clone(),
                        move |d, _| {
                            let name = d.get_untracked();
                            device_button(a5.clone(), Some(name.clone()), name)
                        },
                    )),
            ),
        ))
        .child(rise(
            220.0,
            card(
                tr("Sistema"),
                view()
                    .gap(px(14.0))
                    .child(row(
                        tr("Iniciar con el sistema"),
                        tr("Recomendado: Tiro queda listo en la bandeja para el atajo."),
                        toggle(move || store.launch_at_login.get(), move || {
                            let on = !store.launch_at_login.get_untracked();
                            set_login(&a6, on)
                        }),
                    ))
                    .child(row(
                        tr("Actualizaciones"),
                        move || update::status(&store),
                        btn(move || update::button(&store), Variant::Outline, false, move || update::act(&u1)),
                    ))
                    .child(row(
                        tr("Versiones"),
                        trf("Tienes Tiro {}. Qué cambió en cada versión.", &[&env!("CARGO_PKG_VERSION")]),
                        btn(tr("Ver versiones"), Variant::Outline, false, move || section.set(Section::Versions)),
                    ))
                    .child(row(
                        tr("Buscar actualizaciones"),
                        tr("Tiro pregunta a GitHub cada hora si hay una versión nueva y la descarga. Nunca se reinicia solo."),
                        toggle(move || store.settings.with(|s| s.auto_update), move || {
                            app::change_settings(&u2, |s| s.auto_update = !s.auto_update)
                        }),
                    ))
                    .child(row(
                        tr("Configuración inicial"),
                        tr("Los pasos del primer día: idioma, micrófono, atajo, texto y modelos."),
                        btn(tr("Repetir"), Variant::Outline, false, move || app::repeat_setup(&c8)),
                    ))
                    .child(row(
                        tr("Idioma de la interfaz"),
                        tr("Solo cambia la interfaz: al dictar, Tiro reconoce los idiomas de sus modelos."),
                        segmented(
                            vec![(Lang::Es, Lang::Es.name()), (Lang::En, Lang::En.name())],
                            move || store.settings.with(|s| s.lang),
                            move |lang| app::change_settings(&c9, |s| s.lang = lang),
                        ),
                    ))
                    .child(row(
                        tr("Tema"),
                        tr("Claro u oscuro, como el sistema o a tu elección."),
                        segmented(
                            vec![(Look::System, tr("Sistema")), (Look::Light, tr("Claro")), (Look::Dark, tr("Oscuro"))],
                            move || store.settings.with(|s| s.look),
                            move |l| app::change_settings(&c7, |s| s.look = l),
                        ),
                    ))
                    .child(row(
                        tr("Indicador en el tema contrario"),
                        tr("Recomendado: el indicador flotante lleva el tema contrario al de Tiro para destacar sobre tus apps, claras u oscuras, y no perderlo de vista. Apagado, sigue el tema de Tiro."),
                        toggle(move || store.settings.with(|s| s.widget_contrast), move || {
                            app::change_settings(&c7b, |s| s.widget_contrast = !s.widget_contrast)
                        }),
                    ))
                    .child(row(
                        tr("Conservar el historial"),
                        tr("Los dictados más antiguos se borran solos."),
                        segmented(
                            vec![(0, tr("Siempre")), (30, tr("30 días")), (7, tr("7 días"))],
                            move || store.settings.with(|s| s.keep_days),
                            move |n| app::change_settings(&c6, |s| s.keep_days = n),
                        ),
                    )),
            ),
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

/// A microphone to choose: the chosen one is lit and carries a dot.
fn device_button(app: App, device: Option<String>, name: String) -> impl IntoElement {
    let store = app.store;
    let chosen = stored(device.clone());
    let on = move || chosen.with(|d| store.settings.with(|s| s.device == *d));
    button()
        .on_press(move || {
            let d = device.clone();
            app::change_settings(&app, |s| s.device = d)
        })
        .cursor_pointer()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .h(px(40.0))
        .px(px(14.0))
        .rounded(px(12.0))
        .bg(move || if on() { theme().accent } else { tok("clear") })
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.bg(theme().secondary))
        .active(|s| s.scale(0.99))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring))
        .child(
            view()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(move || if on() { theme().foreground } else { tok("clear") }),
        )
        .child(text(name).text_size(px(13.5)).text_color(move || theme().foreground))
}

fn history(app: App) -> impl IntoElement {
    let store = app.store;
    let a = app.clone();
    view()
        .gap(px(16.0))
        .child(title(tr("TODOS TUS DICTADOS"), tr("Historial")))
        // The search stays at the top while the list scrolls under it: whoever went far down
        // can still search without scrolling back. It sticks within this column, over the
        // cards (a later sibling paints over an earlier one), on the page's own colour.
        .child(
            view()
                .sticky()
                .top(px(0.0))
                .z_index(1)
                .py(px(8.0))
                .my(px(-8.0))
                .bg(move || theme().background)
                .child(rise(
                    100.0,
                    input()
                        .value(move || store.query.get())
                        .on_change(move |t: &str| {
                            store.query.set(t.to_owned());
                            app::refresh_history(&a);
                        })
                        .placeholder(tr("Buscar en el historial"))
                        .h(px(44.0))
                        .px(px(16.0))
                        .rounded(px(22.0))
                        .bg(move || theme().muted)
                        .border_1()
                        .border_color(move || theme().border)
                        .transition_colors()
                        .duration(motion::FAST)
                        .hover(|s| s.border_color(theme().input))
                        .focus(|s| s.border_color(theme().muted_foreground))
                        .text_color(move || theme().foreground),
                ))
        )
        .child(note(tr("Se guardan todos los dictados, también los cancelados o descartados.")))
        .child(each(
            store.history,
            |d: &Dictation| d.id,
            move |d, _| {
                let a = app.clone();
                let entry = d.get_untracked();
                let id = entry.id;
                let text_now = entry.text().to_string();
                let heard = entry.heard.clone();
                let polished = entry.polished.is_some();
                let kept = entry.audio;
                let again = app.clone();
                view()
                    .p(px(16.0))
                    .gap(px(10.0))
                    .rounded(px(18.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().card)
                    .transition_colors()
                    .duration(motion::FAST)
                    .hover(|s| s.border_color(theme().input))
                    .child(
                        text(text_now.clone())
                            .text_size(px(14.0))
                            .line_height(px(21.0))
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(12.0))
                            .child(label(when_text(entry.at)))
                            .child(label(duration_text(entry.duration_ms)))
                            .child(label(outcome(&entry)))
                            .child(view().flex_1())
                            .child(when(move || kept, move || {
                                let again = again.clone();
                                btn(
                                    move || if store.retrying.get() == Some(id) { tr("Transcribiendo…") } else { tr("Reintentar") },
                                    Variant::Primary,
                                    false,
                                    move || app::retry(&again, id),
                                )
                            }))
                            .child(when(move || polished, move || {
                                let heard = heard.clone();
                                btn(tr("Copiar sin pulir"), Variant::Ghost, false, move || {
                                    crate::insert::copy(&heard);
                                })
                            }))
                            .child(btn(tr("Copiar"), Variant::Outline, false, move || {
                                crate::insert::copy(&text_now);
                            }))
                            .child(btn(tr("Borrar"), Variant::Ghost, false, move || app::delete_entry(&a, id))),
                    )
            },
        ))
}

fn duration_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `hh:mm` of a Unix time in milliseconds (UTC, as [`when_text`]).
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

/// The changes of `r` in the interface's language: in Spanish when the interface is and the
/// release's notes have them, in English otherwise.
fn changes_of(r: &Release) -> &[Change] {
    if crate::lang::current() == Lang::Es && !r.es.is_empty() { &r.es } else { &r.en }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Feature => tr("FUNCIÓN"),
        Kind::Performance => tr("RENDIMIENTO"),
        Kind::Fix => tr("CORRECCIÓN"),
    }
}

/// `YYYY-MM-DD` as the interface's language writes a date: `4 dic 2026`, `Dec 4, 2026`.
fn date_text(date: &str) -> String {
    const ES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = date.split('-').map(|p| p.parse::<usize>().ok());
    let (Some(Some(y)), Some(Some(m @ 1..=12)), Some(Some(d))) = (parts.next(), parts.next(), parts.next()) else {
        return date.to_string();
    };
    if crate::lang::current() == Lang::En { format!("{} {d}, {y}", EN[m - 1]) } else { format!("{d} {} {y}", ES[m - 1]) }
}

/// One version: its number and date, and each change with its kind.
fn release_block(r: &Release) -> impl IntoElement + use<> {
    let head = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(text(r.version.clone()).font_family(MONO).text_size(px(14.0)).text_color(move || theme().foreground))
        .child(view().flex_1())
        .child(text(date_text(&r.date)).text_size(px(12.0)).text_color(move || theme().muted_foreground));
    let changes = changes_of(r).to_vec();
    let empty = changes.is_empty();
    view()
        .gap(px(6.0))
        .child(head)
        .children(changes.into_iter().map(|c| {
            view()
                .flex_row()
                .gap(px(10.0))
                .child(text(kind_name(c.kind)).w(px(96.0)).pt(px(3.0)).font_family(MONO).text_size(px(10.0)).text_color(move || theme().muted_foreground))
                .child(text(c.text).flex_1().text_size(px(14.0)).line_height(px(20.0)).text_color(move || theme().foreground))
        }))
        .child(when(move || empty, || note(tr("Sin cambios que contar en esta versión."))))
}

/// Said once after an update, over the dashboard: from which version to which, and what
/// changed between them. Closed, it does not come back.
fn updated(app: App, section: Signal<Section>) -> impl IntoElement {
    let store = app.store;
    let close = move || store.updated.set(None);
    let from = move || store.updated.with(|u| u.clone().unwrap_or_default());
    let changes = move || {
        let (from, to) = (from(), env!("CARGO_PKG_VERSION"));
        store.releases.with(|all| {
            tiro_engine::notes::between(all, &from, to).into_iter().cloned().collect::<Vec<_>>()
        })
    };
    let chip = |t: String, lit: bool| {
        text(t)
            .font_family(MONO)
            .text_size(px(15.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(move || if lit { tok("clear") } else { theme().border })
            .bg(move || if lit { theme().primary } else { tok("clear") })
            .text_color(move || if lit { theme().primary_foreground } else { theme().muted_foreground })
    };
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .items_center()
        .justify_center()
        .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(move || theme().foreground).opacity(0.3))
        .child(rise(
            0.0,
            view()
                .w(px(520.0))
                .p(px(28.0))
                .gap(px(18.0))
                .items_center()
                .rounded(px(22.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .child(mark(48.0))
                .child(
                    view()
                        .gap(px(6.0))
                        .items_center()
                        .child(text(tr("Tiro se actualizó")).text_size(px(22.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                        .child(note(tr("Ya tienes la versión nueva. Todo sigue como lo dejaste."))),
                )
                .child(dynamic(move || {
                    let from = from();
                    let known = !from.is_empty();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(when(move || known, {
                            let from = from.clone();
                            move || view().flex_row().items_center().gap(px(12.0)).child(chip(from.clone(), false)).child(icon(icons::ARROW, 18.0, move || theme().muted_foreground))
                        }))
                        .child(chip(env!("CARGO_PKG_VERSION").to_string(), true))
                }))
                .child(dynamic(move || {
                    let list = changes();
                    let shown = !list.is_empty();
                    view().w_full().child(when(move || shown, move || {
                        scroll()
                            .w_full()
                            .max_h(px(300.0))
                            .rounded(px(16.0))
                            .border_1()
                            .border_color(move || theme().border)
                            .child(view().p(px(16.0)).gap(px(16.0)).children(list.iter().map(release_block)))
                    }))
                }))
                .child(
                    view()
                        .w_full()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(btn(tr("Todas las versiones"), Variant::Ghost, false, move || {
                            section.set(Section::Versions);
                            close()
                        }))
                        .child(btn(tr("Entendido"), Variant::Primary, false, close)),
                ),
        ))
}

/// Every version Tiro knows of, newest first.
fn versions(store: Store, section: Signal<Section>) -> impl IntoElement {
    view()
        .gap(px(16.0))
        .child(btn(tr("← Ajustes"), Variant::Ghost, false, move || section.set(Section::Settings)))
        .child(title(tr("AJUSTES · VERSIONES"), tr("Qué cambió")))
        .child(note(trf("Tienes Tiro {}.", &[&env!("CARGO_PKG_VERSION")])))
        .child(dynamic(move || {
            let list = store.releases.get();
            let empty = list.is_empty();
            view()
                .gap(px(12.0))
                .child(when(move || empty, || note(tr("Aún no hay notas: Tiro las trae cuando busca una versión nueva."))))
                .children(list.into_iter().map(|r| {
                    card_plain(release_block(&r))
                }))
        }))
}

/// A bordered block of the content column.
fn card_plain(body: impl IntoElement) -> impl IntoElement {
    view()
        .p(px(18.0))
        .rounded(px(16.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(body)
}
