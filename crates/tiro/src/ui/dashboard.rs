//! The dashboard: what is set up and with which models, a sandbox that dictates as the
//! shortcut will, what the voice can do with an example of each, the settings, and the
//! history. Sections are a menu down the left; the content sits in a column of bounded width.

use crate::app::{self, App, Store};
use crate::dictation::Phase;
use crate::history::Dictation;
use crate::settings::{DEFAULT_SHORTCUT, EDIT_KEYS, Look, PASTE_LAST_KEYS, PasteKeys, Polish};
use crate::ui::widgets::{
    MONO, Variant, btn, card, dot_matrix, key_label, label, mark, motion, note, pulse, rec_dot, rise, row,
    segmented, status_dot, toggle, tok,
};
use nsh_base::{button, input, theme};
use nsh_core::element::desktop::{launch_at_login, set_launch_at_login};
use nsh_core::prelude::*;
use tiro_engine::types::VoicePart;

/// The content column's widest: lines of settings and history read badly wider.
const CONTENT_W: f32 = 920.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Home,
    History,
    Words,
    Models,
    Settings,
}

pub fn dashboard(app: App) -> impl IntoElement {
    let section = signal(Section::Home);
    let store = app.store;
    let (a1, a2, a3, a4, a5) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    app::list_devices(&app);
    app::check_models(&app);
    app::ask_gpu(&app);
    let login = store.launch_at_login;
    spawn(async move { login.set(launch_at_login().await) });
    view().flex_1().flex_row().bg(move || theme().background).child(sidebar(section, store)).child(
        scroll().flex_1().child(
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
                .child(when(move || section.get() == Section::Settings, move || settings(a3.clone()))),
        ),
    )
}

/// The app's mark, the sections with what each
/// one holds, and whether Tiro is ready.
fn sidebar(section: Signal<Section>, store: Store) -> impl IntoElement {
    let item = move |s: Section, name: &'static str, about: &'static str| {
        let on = move || section.get() == s;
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
        .child(item(Section::Home, "Dictar", "Habla y prueba cada función"))
        .child(item(Section::History, "Historial", "Lo que ya dictaste"))
        .child(item(Section::Words, "Vocabulario", "Nombres, siglas y textos guardados"))
        .child(item(Section::Models, "Modelos", "Quién escucha y quién pule"))
        .child(item(Section::Settings, "Ajustes", "Atajos, tema y por aplicación"))
        .child(view().flex_1())
        .child(
            view()
                .gap(px(7.0))
                .p(px(12.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(move || theme().border)
                .child(label("ESTADO"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(status_dot(ready, 0.0))
                        .child(
                            text(move || {
                                if !store.speech_installed.get() {
                                    "Falta descargar la voz"
                                } else if store.shortcut_ok.get() == Some(false) {
                                    "Otra aplicación usa el atajo"
                                } else {
                                    "Listo, todo local"
                                }
                            })
                            .text_size(px(13.0))
                            .text_color(move || theme().foreground),
                        ),
                )
                .child(note(move || {
                    if !store.polish_installed.get() {
                        "Pulido: sin descargar"
                    } else if store.gpu.get().is_some()
                        && store.quality_installed.get()
                        && store.settings.with(|s| s.best_quality)
                    {
                        "Pule: Gemma 4 12B, en la GPU"
                    } else {
                        "Pule: Gemma 4 E4B"
                    }
                })),
        )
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

fn home(app: App, section: Signal<Section>) -> impl IntoElement {
    let store = app.store;
    let first_run = move || !store.settings.with(|s| s.first_run_done);
    let a1 = app.clone();
    view()
        .gap(px(18.0))
        .child(when(first_run, move || rise(0.0, first_run_card(a1.clone()))))
        .child(rise(60.0, stage(app.clone())))
        .child(rise(
            120.0,
            text("Lo que puedes hacer con la voz")
                .text_size(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        ))
        .child(rise(160.0, skills(store, section)))
        .child(rise(220.0, shortcuts(store)))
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

/// What to do first, and the sandbox: it dictates as the shortcut will (bars, final pass,
/// polish) and shows the text here instead of inserting it.
fn stage(app: App) -> impl IntoElement {
    let store = app.store;
    let bars = crate::ui::bars::animated(store);
    let (a, b) = (app.clone(), app.clone());
    let busy = move || store.sandbox.get() && store.phase.get() != Phase::Idle;
    let listening = move || store.sandbox.get() && store.phase.get() == Phase::Recording;
    let (keys, hold) = store.settings.with_untracked(|s| (key_label(&s.shortcut), s.hold));
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(18.0))
        .p(px(22.0))
        .rounded(px(22.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            view()
                .flex_1()
                .min_w(px(280.0))
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(when(listening, || rec_dot(false)))
                        .child(label(move || match (store.phase.get(), store.sandbox.get()) {
                            (Phase::Recording, true) => "ESCUCHANDO",
                            (Phase::Finishing, true) => "PROCESANDO",
                            _ => "MICRÓFONO LISTO",
                        })),
                )
                .child(
                    text("Pulsa el atajo y habla. Tiro escribe donde esté el cursor.")
                        .text_size(px(23.0))
                        .line_height(px(28.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(keycaps(&keys))
                        .child(note(if hold {
                            "una vez para empezar y otra para terminar, o mantenlo pulsado"
                        } else {
                            "una vez para empezar y otra para terminar"
                        })),
                )
                .child(when(
                    move || !store.sandbox_text.with(|t| t.is_empty()),
                    move || {
                        rise(
                            0.0,
                            view().p(px(12.0)).rounded(px(14.0)).bg(move || theme().muted).child(
                                text(move || store.sandbox_text.get())
                                    .text_size(px(14.0))
                                    .line_height(px(21.0))
                                    .text_color(move || theme().foreground),
                            ),
                        )
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(btn(
                            move || if listening() { "Terminar" } else { "Probar aquí" },
                            Variant::Primary,
                            false,
                            move || app::toggle(&a, true),
                        ))
                        .child(when(busy, move || {
                            let b = b.clone();
                            btn("Cancelar", Variant::Ghost, false, move || app::cancel(&b))
                        })),
                )
                .child(note("Probar aquí no inserta en ninguna parte: una tecla dicha aparece entre corchetes.")),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(220.0))
                .min_h(px(120.0))
                .rounded(px(16.0))
                .items_center()
                .justify_center()
                .bg(move || theme().background)
                .child(dot_matrix(bars, 7, 5.0, 5.0, false)),
        )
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
    (if on { "ACTIVA" } else { "APAGADA" }.to_string(), on)
}

/// One thing the voice does: what is said, what gets written, how to do it and whether it
/// is on. Pressing it opens the section that sets it up.
fn skill(
    name: &'static str,
    said: &'static str,
    wrote: &'static str,
    how: impl IntoElement,
    state: impl Fn() -> (String, bool) + Copy + 'static,
    open: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(open)
        .cursor_pointer()
        .flex_1()
        .min_w(px(180.0))
        .rounded(px(18.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .transition_colors()
        .duration(motion::BASE)
        .hover(|s| s.border_color(theme().muted_foreground))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .w_full()
                .p(px(16.0))
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(name)
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(view().flex_1())
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .pl(px(7.0))
                                .pr(px(9.0))
                                .py(px(3.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(move || if state().1 { theme().primary } else { theme().input })
                                .bg(move || if state().1 { theme().primary } else { tok("clear") })
                                .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(move || {
                                    if state().1 { theme().primary_foreground } else { theme().input }
                                }))
                                .child(
                                    text(move || state().0)
                                        .font_family(MONO)
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(move || {
                                            if state().1 { theme().primary_foreground } else { theme().muted_foreground }
                                        }),
                                ),
                        ),
                )
                .child(
                    text(said)
                        .font_family(MONO)
                        .text_size(px(11.5))
                        .line_height(px(17.0))
                        .text_color(move || theme().muted_foreground),
                )
                .child(text(wrote).text_size(px(13.0)).line_height(px(19.0)).text_color(move || theme().foreground))
                .child(how),
        )
}

/// What Tiro does with the voice, each with an example and the way to its settings.
fn skills(store: Store, section: Signal<Section>) -> impl IntoElement {
    let go = move |s: Section| move || section.set(s);
    let line = || view().flex_row().flex_wrap().gap(px(12.0));
    let keys = store.settings.with_untracked(|s| key_label(&s.shortcut));
    view()
        .gap(px(12.0))
        .child(
            line()
                .child(skill(
                    "Pulido",
                    "Dices: «eh entonces nos vemos el el martes a las diez»",
                    "Escribe: Entonces nos vemos el martes a las 10.",
                    keycaps(&keys),
                    move || match (store.settings.with(|s| s.polish != Polish::Off), store.polish_installed.get()) {
                        (false, _) => on_off(false),
                        (true, true) => on_off(true),
                        (true, false) => ("FALTA EL MODELO".to_string(), false),
                    },
                    go(Section::Settings),
                ))
                .child(skill(
                    "Cambiar por voz",
                    "Dices: «cambia martes por jueves y hazlo más formal»",
                    "Escribe: Nos reuniremos el jueves a las 10.",
                    keycaps(&key_label(EDIT_KEYS)),
                    move || on_off(store.settings.with(|s| s.edit_shortcut)),
                    go(Section::Settings),
                ))
                .child(skill(
                    "Teclas dichas",
                    "Dices: «ya subí los cambios, pulsa enter»",
                    "Escribe: Ya subí los cambios. Y lo envía.",
                    note("«pulsa enter», «nuevo párrafo», «fin del dictado»"),
                    move || on_off(store.settings.with(|s| s.voice_keys)),
                    go(Section::Words),
                )),
        )
        .child(
            line()
                .child(skill(
                    "Diccionario",
                    "Oye: «el repo de enes hache»",
                    "Escribe: El repo de NSH.",
                    note("Tus nombres y siglas"),
                    move || store.settings.with(|s| count(&s.dictionary, "PALABRA", "PALABRAS", "VACÍO")),
                    go(Section::Words),
                ))
                .child(skill(
                    "Textos guardados",
                    "Dices: «mi firma»",
                    "Escribe: el texto completo que guardaste con ese nombre.",
                    note("Una frase escribe un bloque"),
                    move || store.settings.with(|s| count(&s.snippets, "TEXTO", "TEXTOS", "NINGUNO")),
                    go(Section::Words),
                ))
                .child(skill(
                    "Por aplicación",
                    "Regla: «Code: sin pulir, enter»",
                    "En Code dicta tal cual y envía; en el resto, pule.",
                    note("Cada programa, a su modo"),
                    move || store.settings.with(|s| count(&s.apps, "REGLA", "REGLAS", "SIN REGLAS")),
                    go(Section::Settings),
                )),
        )
}

/// The shortcuts that are on, always in sight: the bar's name in its own block, then a cell
/// for each one, its name over its keys.
fn shortcuts(store: Store) -> impl IntoElement {
    let cell = |keys: &str, what: &'static str| {
        view()
            .flex_1()
            .min_w(px(150.0))
            .gap(px(7.0))
            .px(px(18.0))
            .py(px(12.0))
            .border_l_1()
            .border_color(move || theme().border)
            .child(
                text(what)
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
            )
            .child(keycaps(keys))
    };
    let (keys, paste, edit) = store.settings.with_untracked(|s| (key_label(&s.shortcut), s.paste_last, s.edit_shortcut));
    view()
        .flex_row()
        .flex_wrap()
        .rounded(px(16.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .overflow_hidden()
        .child(
            view().justify_center().px(px(18.0)).py(px(14.0)).bg(move || theme().secondary).child(
                text("ATAJOS")
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || theme().muted_foreground),
            ),
        )
        .child(cell(&keys, "Dictar"))
        .child(cell("Esc", "Cancelar"))
        .when(paste, |v| v.child(cell(&key_label(PASTE_LAST_KEYS), "Pegar el último")))
        .when(edit, |v| v.child(cell(&key_label(EDIT_KEYS), "Cambiar la selección")))
}

fn outcome(d: &Dictation) -> &'static str {
    if d.audio {
        "AUDIO GUARDADO"
    } else if d.inserted {
        "INSERTADO"
    } else if d.cancelled {
        "DESCARTADO"
    } else if d.used.is_some() {
        "COPIADO"
    } else {
        "SIN USAR"
    }
}

fn first_run_card(app: App) -> impl IntoElement {
    let (a, b) = (app.clone(), app.clone());
    card(
        "¿Iniciar Tiro con el sistema?",
        view()
            .gap(px(14.0))
            .child(note("Recomendado: así Tiro está listo cuando pulses el atajo. Si no lo activas, tendrás que abrir Tiro cada vez que quieras dictar."))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(btn("Sí, iniciar con el sistema", Variant::Primary, false, move || set_login(&a, true, true)))
                    .child(btn("No por ahora", Variant::Ghost, false, move || set_login(&b, false, true))),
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

fn models(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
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
        .child(title("LOCALES, EN TU EQUIPO", "Modelos"))
        .child(rise(
            100.0,
            card(
                "Voz (obligatorio, ~1,3 GB)",
                view()
                    .gap(px(12.0))
                    .child(note("Nemotron 3.5 ASR Streaming 0.6B escucha mientras hablas; Parakeet Ultra escribe el texto definitivo, por tramos, sin esperar a que termines. Corren en la CPU y usan la GPU dedicada si hay."))
                    .child(part_line(store.speech_installed, move || progress(VoicePart::Speech), move || app::download(&a, VoicePart::Speech))),
            ),
        ))
        .child(rise(
            160.0,
            card(
                "Pulido (opcional, ~5 GB)",
                view()
                    .gap(px(12.0))
                    .child(note("Gemma 4 E4B quita muletillas y repeticiones, corrige palabras mal oídas y, si lo activas, da formato de listas y párrafos."))
                    .child(part_line(store.polish_installed, move || progress(VoicePart::Polish), move || app::download(&b, VoicePart::Polish))),
            ),
        ))
        // Offered only with a dedicated GPU: without one these models are several times
        // slower than the fast ones.
        .child(when(move || store.gpu.get().is_some(), move || rise(220.0, quality(c.clone(), progress))))
        .child(when(move || store.download_error.get().is_some(), move || {
            note(move || store.download_error.get().unwrap_or_default())
        }))
        .child(label(format!("CARPETA: {}", crate::paths::home().join("models").display())))
}

/// The quality level: its download, after the fast models it falls back to, and the choice
/// between the two levels once it is on disk.
fn quality(app: App, progress: impl Fn(VoicePart) -> Option<String> + Copy + 'static) -> impl IntoElement {
    let store = app.store;
    let (a, b) = (app.clone(), app.clone());
    let fast = move || store.speech_installed.get() && store.polish_installed.get();
    card(
        "Máxima calidad (opcional, para tu GPU, ~8,5 GB)",
        view()
            .gap(px(12.0))
            .child(note(move || {
                format!(
                    "Cohere Transcribe y Gemma 4 12B oyen y pulen mejor: 180 de 186 textos de prueba frente a 175, y en español 3,6 % de palabras erradas frente a 4,6 %. Corren en {}; si no está disponible, Tiro usa los modelos rápidos.",
                    store.gpu.get().unwrap_or_default()
                )
            }))
            .child(when(move || !fast(), || note("Descarga antes la voz y el pulido: son los que Tiro usa cuando la GPU no está disponible.")))
            .child(when(fast, move || {
                let a = a.clone();
                part_line(store.quality_installed, move || progress(VoicePart::Quality), move || app::download(&a, VoicePart::Quality))
            }))
            .child(when(move || fast() && store.quality_installed.get(), move || {
                let b = b.clone();
                row(
                    "Nivel de calidad",
                    "Máxima calidad pule un párrafo en 1,0 s; el rápido, en 0,4 s.",
                    segmented(
                        vec![(false, "Rápido"), (true, "Máxima calidad")],
                        move || store.settings.with(|s| s.best_quality),
                        move |best| app::change_settings(&b, |s| s.best_quality = best),
                    ),
                )
            })),
    )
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
        .child(status_dot(move || installed.get(), 0.0))
        .child(
            text(move || if installed.get() { "Descargado" } else { "No descargado" })
                .text_size(px(13.0))
                .text_color(move || theme().foreground),
        )
        .child(view().flex_1())
        .child(when(move || progress().is_some(), move || {
            view()
                .when(!reduce_motion(), |v| v.animation(pulse(1600.0, 0.0)))
                .child(label(move || progress().unwrap_or_default()))
        }))
        .child(when(move || !installed.get() && progress().is_none(), move || {
            btn("Descargar", Variant::Primary, false, get.clone())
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
    let store = app.store;
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    view()
        .gap(px(16.0))
        .child(title("TUS PALABRAS", "Vocabulario"))
        .child(when(move || store.settings.with(|s| !s.suggestions.is_empty()), move || {
            let c = c.clone();
            card(
                "Sugerencias",
                view()
                    .gap(px(6.0))
                    .child(note("Palabras que corregiste al revisar un dictado. Añádelas y Tiro las escribirá bien la próxima vez."))
                    .child(each(
                        move || store.settings.with(|s| s.suggestions.clone()),
                        |p: &(String, String)| p.clone(),
                        move |p, _| {
                            let pair = p.get_untracked();
                            let (yes, no) = (c.clone(), c.clone());
                            let (p1, p2) = (pair.clone(), pair.clone());
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .py(px(4.0))
                                .child(
                                    view().flex_1().child(
                                        text(format!("«{}» → {}", pair.0, pair.1))
                                            .text_size(px(14.0))
                                            .text_color(move || theme().foreground),
                                    ),
                                )
                                .child(btn("Añadir", Variant::Outline, false, move || app::settle_suggestion(&yes, &p1, true)))
                                .child(btn("Descartar", Variant::Ghost, false, move || app::settle_suggestion(&no, &p2, false)))
                        },
                    )),
            )
        }))
        .child(rise(
            100.0,
            card(
                "Diccionario",
                view()
                    .gap(px(12.0))
                    .child(note("Una palabra o nombre por línea. Si Tiro la oye de otra forma, escríbela después de «=» y se corregirá siempre, con o sin pulido: Claude=clawed|cloud. Las demás se le dan al pulido como pistas cuando suenan parecido a lo dicho."))
                    .child(area(
                        move || store.settings.with(|s| s.dictionary.clone()),
                        move |t: &str| app::change_settings(&a, |s| s.dictionary = t.to_owned()),
                        "Claude=clawed|cloud\nWispr Flow=whisper flow\nTiro",
                    )),
            ),
        ))
        .child(rise(
            160.0,
            card(
                "Textos guardados",
                view()
                    .gap(px(12.0))
                    .child(note("Di solo el disparador y Tiro escribe el texto: «disparador => texto», uno por línea. Usa \\n para un salto de línea."))
                    .child(area(
                        move || store.settings.with(|s| s.snippets.clone()),
                        move |t: &str| app::change_settings(&b, |s| s.snippets = t.to_owned()),
                        "mi correo => ana@ejemplo.com\nfirma => Un saludo,\\nAna",
                    )),
            ),
        ))
        .child(rise(
            220.0,
            card(
                "Teclas dichas",
                view()
                    .gap(px(8.0))
                    .child(note("Al final de un dictado: «pulsa enter» lo envía y «fin del dictado» lo termina. En medio: «punto y aparte» o «nuevo párrafo» abre un párrafo y «salto de línea» una línea."))
                    .child(note("Como dictado entero: «pulsa enter», «pulsa tab», «pulsa escape», «pulsa borrar», «deshaz eso», «rehaz eso», «selecciona todo». Se apagan en Ajustes."))
                    .child(note("Con el texto en revisión, el atajo dicta un cambio: «cambia martes por jueves», «en mayúsculas», o lo que quieras («hazlo más corto») si tienes el modelo de pulido.")),
            ),
        ))
}

fn settings(app: App) -> impl IntoElement {
    let store = app.store;
    let (a1, a2, a4, a5, a6, a7) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (b1, b2, b3, b4, b5, b6, b7) =
        (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (c1, c2, c3, c4, c5, c6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let c7 = app.clone();
    let shortcuts: Vec<(&'static str, &'static str)> = if cfg!(target_os = "macos") {
        vec![
            ("ctrl+alt+cmd+space", "⌃⌥⌘Espacio"),
            ("ctrl+alt+space", "⌃⌥Espacio"),
            ("ctrl+shift+space", "⌃⇧Espacio"),
        ]
    } else {
        vec![
            ("ctrl+alt+space", "Ctrl+Alt+Espacio"),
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
        .child(title("PREFERENCIAS", "Ajustes"))
        .child(rise(
            100.0,
            card(
                "Dictado",
                view()
                    .gap(px(14.0))
                    .child(row(
                        "Atajo",
                        "Pulsa una vez para empezar y otra para terminar, o mantenlo pulsado mientras hablas.",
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
                        "Confirmar antes de insertar",
                        "Muestra el texto para revisarlo antes de insertarlo. Desactivado: se inserta al terminar.",
                        toggle(move || store.settings.with(|s| s.confirm), move || {
                            app::change_settings(&a7, |s| s.confirm = !s.confirm)
                        }),
                    ))
                    .child(row(
                        "Mantener para hablar",
                        "Mantén el atajo pulsado y suéltalo al terminar. Un toque corto sigue empezando y terminando.",
                        toggle(move || store.settings.with(|s| s.hold), move || {
                            app::change_settings(&b1, |s| s.hold = !s.hold)
                        }),
                    ))
                    .child(row(
                        "Terminar al callar",
                        "El dictado termina solo tras ese silencio, sin pulsar nada.",
                        segmented(
                            vec![(0, "No"), (2, "2 s"), (3, "3 s"), (5, "5 s")],
                            move || store.settings.with(|s| s.auto_stop_s),
                            move |n| app::change_settings(&b2, |s| s.auto_stop_s = n),
                        ),
                    ))
                    .child(row(
                        "Atajo sin pulido",
                        "El mismo atajo con Shift dicta tal cual, para un nombre, una ruta o un comando.",
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(label(move || store.settings.with(|s| key_label(&s.raw_keys()))))
                            .child(toggle(move || store.settings.with(|s| s.raw_shortcut), move || {
                                app::change_settings(&b3, |s| s.raw_shortcut = !s.raw_shortcut)
                            })),
                    ))
                    .child(row(
                        "Pegar el último dictado",
                        "Lo pega otra vez donde estés: por si fue a otro sitio o a ninguno.",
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
                        "Cambiar la selección por voz",
                        "Selecciona texto en cualquier aplicación, pulsa el atajo y di el cambio.",
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(label(key_label(EDIT_KEYS)))
                            .child(toggle(move || store.settings.with(|s| s.edit_shortcut), move || {
                                app::change_settings(&c1, |s| s.edit_shortcut = !s.edit_shortcut)
                            })),
                    ))
                    .child(row(
                        "Silenciar los altavoces al dictar",
                        "Lo que suena no llega al micrófono; vuelven al terminar.",
                        toggle(move || store.settings.with(|s| s.mute), move || {
                            app::change_settings(&c2, |s| s.mute = !s.mute)
                        }),
                    ))
                    .child(when(|| cfg!(windows), move || {
                        let c3 = c3.clone();
                        row(
                            "Sonidos",
                            "Un tono corto al empezar y al terminar.",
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
                "Inserción",
                view()
                    .gap(px(14.0))
                    .child(row(
                        "Teclas dichas",
                        "«Pulsa enter», «punto y aparte», «deshaz eso»: la lista está en Vocabulario.",
                        toggle(move || store.settings.with(|s| s.voice_keys), move || {
                            app::change_settings(&b5, |s| s.voice_keys = !s.voice_keys)
                        }),
                    ))
                    .child(row(
                        "Enviar al insertar",
                        "Pulsa Enter después de cada inserción: para chats y asistentes.",
                        toggle(move || store.settings.with(|s| s.auto_submit), move || {
                            app::change_settings(&b6, |s| s.auto_submit = !s.auto_submit)
                        }),
                    ))
                    .child(when(|| cfg!(windows), move || {
                        let b7 = b7.clone();
                        row(
                            "Teclas para pegar",
                            "Ctrl+V sirve en casi todo; algunas terminales piden otra.",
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
                    })),
            ),
        ))
        .child(rise(
            145.0,
            card(
                "Por aplicación",
                view()
                    .gap(px(12.0))
                    .child(note("Una línea por programa, con lo que cambia en él: «Code: sin pulir, enter». Vale: sin pulir, limpio, con formato, enter, sin enter, revisar, sin revisar, ctrl+v, ctrl+shift+v, shift+insert. El nombre es el del programa (Code, chrome, WindowsTerminal)."))
                    .child(area(
                        move || store.settings.with(|s| s.apps.clone()),
                        move |t: &str| app::change_settings(&c4, |s| s.apps = t.to_owned()),
                        "Code: sin pulir, enter\nWindowsTerminal: ctrl+shift+v\nslack: limpio, enter",
                    ))
                    .child(row(
                        "Programa propio",
                        "La ruta de un programa tuyo: recibe cada texto por su entrada y Tiro usa lo que escriba en su salida.",
                        input()
                            .value(move || store.settings.with(|s| s.hook.clone()))
                            .on_change(move |t: &str| app::change_settings(&c5, |s| s.hook = t.to_owned()))
                            .placeholder("C:\\ruta\\programa.exe")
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
                "Micrófono",
                view()
                    .gap(px(2.0))
                    .child(device_button(a4.clone(), None, "Predeterminado del sistema".to_string()))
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
                "Sistema",
                view()
                    .gap(px(14.0))
                    .child(row(
                        "Iniciar con el sistema",
                        "Recomendado: Tiro queda listo en la bandeja para el atajo.",
                        toggle(move || store.launch_at_login.get(), move || {
                            let on = !store.launch_at_login.get_untracked();
                            set_login(&a6, on, false)
                        }),
                    ))
                    .child(row(
                        "Tema",
                        "Claro u oscuro. El indicador flotante lleva el contrario, para verse sobre cualquier fondo.",
                        segmented(
                            vec![(Look::System, "Sistema"), (Look::Light, "Claro"), (Look::Dark, "Oscuro")],
                            move || store.settings.with(|s| s.look),
                            move |l| app::change_settings(&c7, |s| s.look = l),
                        ),
                    ))
                    .child(row(
                        "Conservar el historial",
                        "Los dictados más antiguos se borran solos.",
                        segmented(
                            vec![(0, "Siempre"), (30, "30 días"), (7, "7 días")],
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
        .child(title("TODOS TUS DICTADOS", "Historial"))
        .child(rise(
            100.0,
            input()
                .value(move || store.query.get())
                .on_change(move |t: &str| {
                    store.query.set(t.to_owned());
                    app::refresh_history(&a);
                })
                .placeholder("Buscar en el historial")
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
        .child(note("Se guardan todos los dictados, también los cancelados o descartados."))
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
                                    move || if store.retrying.get() == Some(id) { "Transcribiendo…" } else { "Reintentar" },
                                    Variant::Primary,
                                    false,
                                    move || app::retry(&again, id),
                                )
                            }))
                            .child(when(move || polished, move || {
                                let heard = heard.clone();
                                btn("Copiar sin pulir", Variant::Ghost, false, move || {
                                    crate::insert::copy(&heard);
                                })
                            }))
                            .child(btn("Copiar", Variant::Outline, false, move || {
                                crate::insert::copy(&text_now);
                            }))
                            .child(btn("Borrar", Variant::Ghost, false, move || app::delete_entry(&a, id))),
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
