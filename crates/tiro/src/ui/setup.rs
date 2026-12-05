//! The first run, in seven steps: what Tiro is, the microphone, the shortcut, what is done
//! to the text, the models for this computer, their download, and a first dictation. Every
//! choice is a setting, saved as it is made; the download waits for the models before the
//! last step, which tries them.

use crate::lang::{Lang, SPOKEN, tr, trf};
use crate::app::{self, App, Store};
use crate::dictation::Phase;
use crate::settings::{CAPS_LOCK, Look, Polish};
use crate::setup::{self, Step};
use crate::ui::widgets::{
    MONO, Dots, big_keys, check, dot_matrix, icon, icons, key_label, label, mark, PAGE_W, meter_bar, motion, note, pick, spinner,
    rec_dot, rise, segmented, tok, toggle,
};
use nsh_base::{button, input, theme};
use nsh_core::element::desktop::{launch_at_login, set_launch_at_login};
use nsh_core::prelude::*;
use tiro_engine::types::VoicePart;

pub fn setup(app: App) -> impl IntoElement {
    let store = app.store;
    let step = store.setup;
    app::list_devices(&app);
    app::check_models(&app);
    app::check_space(&app);
    app::ask_gpu(&app);
    let login = store.launch_at_login;
    spawn(async move { login.set(launch_at_login().await) });
    // The microphone is listened to only while its step is in sight, and again when another
    // one is chosen there.
    let device = computed(move || store.settings.with(|s| s.device.clone()));
    let m = app.clone();
    effect(move || {
        device.get();
        app::meter(&m, step.get() == Step::Microphone);
    });
    effect(move || store.trying.set(step.get() == Step::Ready));
    let gone = app.clone();
    cleanup(move || {
        app::meter(&gone, false);
        gone.store.trying.set(false);
    });
    crate::ui::in_language(store, move || pages(app.clone()))
}

/// The steps and the one in sight.
fn pages(app: App) -> impl IntoElement {
    let step = app.store.setup;
    let (a1, a2, a3, a4, a5, a6, a7) =
        (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let at = move |s: Step| move || step.get() == s;
    view()
        .flex_1()
        .flex_row()
        .bg(move || theme().background)
        .child(steps(step))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(when(at(Step::Language), move || language(a1.clone())))
                .child(when(at(Step::Welcome), move || welcome(app.clone())))
                .child(when(at(Step::Microphone), move || microphone(a2.clone())))
                .child(when(at(Step::Shortcut), move || shortcut(a3.clone())))
                .child(when(at(Step::Text), move || words(a4.clone())))
                .child(when(at(Step::Models), move || models(a5.clone())))
                .child(when(at(Step::Download), move || download(a6.clone())))
                .child(when(at(Step::Ready), move || ready(a7.clone()))),
        )
}

/// The steps down the left: the one in sight is lit, those behind it are done.
fn steps(step: Signal<Step>) -> impl IntoElement {
    view()
        .w(px(232.0))
        .pl(px(24.0))
        .pr(px(16.0))
        .pt(px(30.0))
        .pb(px(24.0))
        .gap(px(26.0))
        .border_r_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(mark(36.0))
                .child(text("tiro").text_size(px(24.0)).font_weight(FontWeight::BOLD).text_color(move || theme().foreground)),
        )
        .child(
            view().gap(px(4.0)).child(
                Step::ALL
                    .into_iter()
                    .map(|s| {
                        let on = move || step.get() == s;
                        let done = move || step.get() as usize > s as usize;
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(12.0))
                            .py(px(9.0))
                            .rounded(px(14.0))
                            .bg(move || if on() { theme().foreground } else { tok("clear") })
                            .transition_colors()
                            .duration(motion::BASE)
                            .child(view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || {
                                if on() {
                                    theme().primary
                                } else if done() {
                                    tok("ok")
                                } else {
                                    tok("dot-off")
                                }
                            }))
                            .child(
                                text(s.name())
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || if on() { theme().background } else { theme().muted_foreground }),
                            )
                    })
                    .collect::<Vec<_>>(),
            ),
        )
        .child(view().flex_1())
        .child(
            text(tr("Todo se procesa en este equipo. Ni el audio ni el texto salen de él."))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(move || theme().muted_foreground),
        )
}

/// A step: its number, its title and what it holds, which scrolls in a small window, over
/// the buttons that leave it, which stay in sight.
fn page(step: Step, title: impl IntoReactive<SharedString>, lead: &'static str, body: impl IntoElement, foot: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .child(
            scroll().flex_1().child(
                view()
                    .w_full()
                    .max_w(px(PAGE_W + 88.0))
                    .px(px(44.0))
                    .pt(px(36.0))
                    .pb(px(12.0))
                    .child(rise(0.0, label(trf("PASO {} DE {}", &[&step.number(), &Step::ALL.len()]))))
                    .child(rise(
                        40.0,
                        view().pt(px(12.0)).pb(px(10.0)).child(
                            text(title)
                                .text_size(px(32.0))
                                .line_height(px(37.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(move || theme().foreground),
                        ),
                    ))
                    .when(!lead.is_empty(), |v| {
                        v.child(rise(
                            80.0,
                            view().max_w(px(560.0)).pb(px(20.0)).child(
                                text(lead).text_size(px(15.0)).line_height(px(23.0)).text_color(move || theme().muted_foreground),
                            ),
                        ))
                    })
                    .child(rise(120.0, body)),
            ),
        )
        .child(view().flex_row().flex_wrap().items_center().gap(px(14.0)).max_w(px(PAGE_W + 88.0)).px(px(44.0)).pt(px(12.0)).pb(px(26.0)).child(foot))
}

/// A button of the steps' foot: the lit one goes on, the outlined one goes back.
pub(crate) fn go(
    name: impl IntoReactive<SharedString>,
    lit: bool,
    enabled: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    go_when(name, lit, enabled, || false, on_press)
}

/// [`go`], with a ring that turns inside it while it is `busy` with what it waits for.
fn go_when(
    name: impl IntoReactive<SharedString>,
    lit: bool,
    enabled: impl Fn() -> bool + Copy + 'static,
    busy: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .disabled(move || !enabled())
        .cursor_pointer()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(46.0))
        .px(px(24.0))
        .rounded(px(23.0))
        .border_1()
        .border_color(move || if lit { tok("clear") } else { theme().input })
        .bg(move || match (lit, enabled()) {
            (true, true) => theme().primary,
            (true, false) => theme().secondary,
            _ => tok("clear"),
        })
        .transition_all()
        .duration(motion::FAST)
        .hover(move |s| if lit { s.bg(tok("primary-hover")) } else { s.bg(tok("hover")) })
        .active(|s| s.scale(0.97))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(when(busy, || spinner(18.0, || theme().foreground)))
        .child(
            text(name)
                .text_size(px(15.0))
                .font_weight(if lit { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(move || if lit && enabled() { theme().primary_foreground } else if enabled() { theme().foreground } else { theme().muted_foreground }),
        )
        .when(lit, |b| b.child(when(enabled, || icon(icons::ARROW, 18.0, || theme().primary_foreground))))
}

/// The foot of a step in the middle: back, what the step wants said beside its button, on.
fn foot(step: Signal<Step>, aside: impl IntoElement, next: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(14.0))
        .child(go(tr("Atrás"), false, || true, move || step.update(|s| *s = s.back())))
        .child(view().flex_1().min_w(px(0.0)).items_end().child(aside))
        .child(next)
}

fn onward(step: Signal<Step>) -> impl IntoElement {
    go(tr("Continuar"), true, || true, move || step.update(|s| *s = s.next()))
}

/// A field's name over the field.
fn field(name: &'static str, control: impl IntoElement) -> impl IntoElement {
    view()
        .gap(px(8.0))
        .child(text(name).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
        .child(control)
}

/// A language of the interface, as a choice.
fn tongue(app: App, lang: Lang) -> impl IntoElement {
    let store = app.store;
    let on = move || store.settings.with(|s| s.lang) == lang;
    button()
        .on_press(move || app::change_settings(&app, |s| s.lang = lang))
        .cursor_pointer()
        .accessibility_label(lang.name())
        .flex_1()
        .min_w(px(200.0))
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .px(px(20.0))
        .py(px(20.0))
        .rounded(px(22.0))
        .border_2()
        .border_color(move || if on() { theme().foreground } else { theme().border })
        .bg(move || if on() { theme().card } else { theme().background })
        .transition_colors()
        .duration(motion::BASE)
        .hover(|s| s.border_color(theme().muted_foreground))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(10.0))
                .border_2()
                .border_color(move || if on() { theme().foreground } else { theme().input })
                .items_center()
                .justify_center()
                .child(when(on, || view().w(px(10.0)).h(px(10.0)).rounded(px(5.0)).bg(move || theme().foreground))),
        )
        .child(text(lang.name()).text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
}

/// The languages of a group of the models', under what the group is.
fn spoken(name: String, languages: &[(&str, &'static str, &'static str)]) -> impl IntoElement {
    view().gap(px(6.0)).child(label(name)).child(
        text(crate::lang::names(languages)).text_size(px(13.0)).line_height(px(21.0)).text_color(move || theme().foreground),
    )
}

fn language(app: App) -> impl IntoElement {
    let step = app.store.setup;
    let listed = signal(false);
    let (final_pass, alone) = SPOKEN.split_at(crate::lang::FINAL);
    page(
        Step::Language,
        tr("El idioma de la interfaz"),
        "",
        view()
            .max_w(px(620.0))
            .gap(px(16.0))
            .pt(px(8.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(14.0))
                    .child(tongue(app.clone(), Lang::Es))
                    .child(tongue(app.clone(), Lang::En)),
            )
            .child(
                text(trf(
                    "Solo la interfaz está en estos dos idiomas. Al dictar, Tiro reconoce {}: los que conocen sus modelos, sin elegir ninguno antes de hablar.",
                    &[&SPOKEN.len()],
                ))
                .text_size(px(15.0))
                .line_height(px(23.0))
                .text_color(move || theme().muted_foreground),
            )
            .child(view().self_start().child(go(
                move || if listed.get() { tr("Ocultar los idiomas") } else { tr("Ver los idiomas que reconoce") },
                false,
                || true,
                move || listed.update(|l| *l = !*l),
            )))
            .child(when(move || listed.get(), move || {
                view()
                    .gap(px(14.0))
                    .px(px(20.0))
                    .py(px(18.0))
                    .rounded(px(22.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().card)
                    .child(spoken(trf("PARAKEET ULTRA ESCRIBE EL TEXTO DEFINITIVO · {}", &[&final_pass.len()]), final_pass))
                    .child(spoken(trf("NEMOTRON 3.5 LOS OYE Y ESCRIBE SOLO · {}", &[&alone.len()]), alone))
                    .child(note(tr(
                        "Es lo que declaran los modelos. Tiro se midió en español e inglés; en los demás, la calidad puede variar.",
                    )))
            })),
        view().flex_1().flex_row().child(view().flex_1()).child(go(tr("Continuar"), true, || true, move || step.set(Step::Welcome))),
    )
}

fn welcome(app: App) -> impl IntoElement {
    let step = app.store.setup;
    let point = |shape: &'static str, name: String, about: &'static str| {
        view()
            .flex_1()
            .min_w(px(170.0))
            .gap(px(10.0))
            .p(px(18.0))
            .rounded(px(22.0))
            .border_1()
            .border_color(move || theme().border)
            .bg(move || theme().card)
            .child(icon(shape, 22.0, || theme().foreground))
            .child(text(name).text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
            .child(note(about))
    };
    page(
        Step::Welcome,
        tr("Escribe con la voz, en cualquier aplicación"),
        tr("Pulsas un atajo, hablas, y Tiro pega el texto donde estabas escribiendo. Vamos a dejarlo a tu gusto en unos pocos pasos."),
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(14.0))
            .child(point(
                icons::MIC,
                tr("Dicta donde escribes").to_string(),
                tr("Correo, documentos, chats o el terminal: el texto llega a la ventana que tenías delante."),
            ))
            .child(point(
                icons::GLOBE,
                trf("Español, inglés y {} más", &[&(crate::lang::SPOKEN.len() - 2)]),
                tr("Reconoce el idioma solo. No hay que elegirlo antes de hablar."),
            ))
            .child(point(
                icons::LOCK,
                tr("Nada sale de tu equipo").to_string(),
                tr("Los modelos se descargan una vez y corren aquí, sin cuenta y sin conexión."),
            )),
        view()
            .flex_1()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(14.0))
            .child(go(tr("Atrás"), false, || true, move || step.set(Step::Language)))
            .child(
                button()
                    .on_press(move || {
                        app::download_plan(&app);
                        step.set(Step::Download);
                    })
                    .cursor_pointer()
                    .py(px(12.0))
                    .rounded(px(8.0))
                    .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
                    .child(
                        text(tr("Usar los ajustes recomendados y descargar"))
                            .text_size(px(14.0))
                            .underline()
                            .text_color(move || theme().muted_foreground),
                    ),
            )
            .child(view().flex_1())
            .child(go(tr("Empezar"), true, || true, move || step.set(Step::Microphone))),
    )
}

fn microphone(app: App) -> impl IntoElement {
    let store = app.store;
    let bars = crate::ui::bars::animated(store);
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    page(
        Step::Microphone,
        tr("¿Con qué micrófono?"),
        tr("Di algo: si las barras se mueven, Tiro te oye."),
        view()
            .max_w(px(560.0))
            .gap(px(16.0))
            .child(field(
                tr("Micrófono"),
                pick(
                    tr("Micrófono"),
                    move || {
                        let mut all = vec![(String::new(), tr("Predeterminado del sistema").to_string())];
                        all.extend(store.devices.get().into_iter().map(|d| (d.clone(), d)));
                        all
                    },
                    move || store.settings.with(|s| s.device.clone().unwrap_or_default()),
                    move |name: &str| {
                        let device = (!name.is_empty()).then(|| name.to_string());
                        app::change_settings(&a, |s| s.device = device)
                    },
                ),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(18.0))
                    .px(px(22.0))
                    .py(px(18.0))
                    .rounded(px(22.0))
                    .bg(move || tok("widget"))
                    .child(dot_matrix(bars, 5, 4.0, 3.0, || Dots::Widget))
                    .child(
                        view()
                            .flex_1()
                            .gap(px(2.0))
                            .child(
                                text(move || {
                                    if store.mic_failed.get() {
                                        tr("No pude abrir ese micrófono")
                                    } else if store.heard.get() {
                                        tr("Te oigo bien")
                                    } else {
                                        tr("Di algo…")
                                    }
                                })
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || tok("widget-fg")),
                            )
                            .child(
                                text(move || {
                                    if store.mic_failed.get() {
                                        tr("Elige otro, o revisa que Windows deje a las aplicaciones usar el micrófono.")
                                    } else {
                                        tr("Así se ve el indicador flotante mientras dictas.")
                                    }
                                })
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(move || tok("widget-muted")),
                            ),
                    ),
            )
            .child(
                view()
                    .child(check(
                        tr("Silenciar los altavoces mientras dicto"),
                        "",
                        move || store.settings.with(|s| s.mute),
                        move || app::change_settings(&b, |s| s.mute = !s.mute),
                    ))
                    .child(when(|| cfg!(windows), move || {
                        let c = c.clone();
                        check(
                            tr("Un sonido corto al empezar y al terminar"),
                            "",
                            move || store.settings.with(|s| s.sounds),
                            move || app::change_settings(&c, |s| s.sounds = !s.sounds),
                        )
                    })),
            ),
        foot(store.setup, view(), onward(store.setup)),
    )
}

fn shortcut(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    page(
        Step::Shortcut,
        tr("El atajo para dictar"),
        if CAPS_LOCK {
            tr("Funciona desde cualquier ventana. Tócalo dos veces para empezar y una para terminar, o mantenlo pulsado mientras hablas. Las mayúsculas no cambian.")
        } else {
            tr("Funciona desde cualquier ventana. Púlsalo una vez para empezar y otra para terminar.")
        },
        view()
            .max_w(px(580.0))
            .gap(px(16.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.0))
                    .px(px(20.0))
                    .py(px(18.0))
                    .rounded(px(22.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().card)
                    .child(view().flex_1().min_w(px(240.0)).child(big_keys(move || store.settings.with(|s| key_label(s.dictate_keys())))))
                    .child(when(|| !CAPS_LOCK, move || {
                        let a = a.clone();
                        go(tr("Cambiar"), false, || true, move || {
                            app::change_settings(&a, |s| s.shortcut = setup::next_shortcut(&s.shortcut).to_string())
                        })
                    })),
            )
            .child(when(move || store.shortcut_ok.get() == Some(false), || {
                text(tr("Ese atajo ya lo usa otra aplicación: cámbialo.")).text_size(px(13.0)).text_color(move || tok("warn"))
            }))
            .child(when(|| !CAPS_LOCK, move || {
                let b = b.clone();
                check(
                    tr("Mantenerlo pulsado también dicta"),
                    tr("Hablas mientras lo sostienes y sueltas para terminar."),
                    move || store.settings.with(|s| s.hold),
                    move || app::change_settings(&b, |s| s.hold = !s.hold),
                )
            }))
            .child(field(
                tr("Terminar solo tras un silencio"),
                pick(
                    tr("Terminar solo tras un silencio"),
                    || {
                        let after = |n: u32| (n.to_string(), trf("Tras {} segundos sin hablar", &[&n]));
                        vec![("0".to_string(), tr("Nunca: termino yo con el atajo").to_string()), after(2), after(3), after(5)]
                    },
                    move || store.settings.with(|s| s.auto_stop_s.to_string()),
                    move |n: &str| {
                        let n = n.parse().unwrap_or(0);
                        app::change_settings(&c, |s| s.auto_stop_s = n)
                    },
                ),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        view()
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(move || theme().input)
                            .bg(move || theme().muted)
                            .child(text("Esc").font_family(MONO).text_size(px(12.0)).text_color(move || theme().foreground)),
                    )
                    .child(note(tr("termina el dictado; con el texto en revisión, lo descarta."))),
            ),
        foot(store.setup, view(), onward(store.setup)),
    )
}

/// What was said, word by word, with the words Tiro takes out struck through.
fn heard(struck: bool) -> impl IntoElement {
    let said = [
        (tr("eh bueno"), true),
        (tr("quiero que revises"), false),
        (tr("el contrato no espera"), true),
        (tr("el anexo y me digas tres cosas el plazo el precio y la fianza"), false),
    ];
    view().flex_row().flex_wrap().gap(px(6.0)).child(
        said.into_iter()
            .flat_map(|(part, out)| part.split(' ').map(move |w| (w, out && struck)))
            .map(|(word, out)| {
                text(word)
                    .font_family(MONO)
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(move || if out { theme().muted_foreground } else { theme().foreground })
                    .when(out, |t| t.line_through())
            })
            .collect::<Vec<_>>(),
    )
}

/// The name of one side of the example, on its own patch of colour.
fn tag(shape: &'static str, name: &'static str, lit: bool) -> impl IntoElement {
    view()
        .self_start()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(10.0))
        .bg(move || if lit { theme().primary } else { theme().accent })
        .child(icon(shape, 13.0, move || if lit { theme().primary_foreground } else { theme().foreground }))
        .child(
            text(name)
                .font_family(MONO)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || if lit { theme().primary_foreground } else { theme().foreground }),
        )
}

fn words(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c, d) = (app.clone(), app.clone(), app.clone(), app.clone());
    let polish = computed(move || store.settings.with(|s| s.polish));
    let mode = move |p: Polish, name: &'static str, about: &'static str| {
        let a = a.clone();
        let on = move || polish.get() == p;
        button()
            .on_press(move || app::change_settings(&a, |s| s.polish = p))
            .cursor_pointer()
            .accessibility_label(name)
            .flex_1()
            .min_w(px(150.0))
            .min_h(px(86.0))
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(14.0))
            .rounded(px(20.0))
            .border_2()
            .border_color(move || if on() { theme().foreground } else { theme().border })
            .bg(move || if on() { theme().card } else { theme().background })
            .transition_colors()
            .duration(motion::BASE)
            .hover(|s| s.border_color(theme().muted_foreground))
            .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
            .child(text(name).text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
            .child(note(about))
    };
    let written = |t: &'static str| text(t).text_size(px(15.0)).line_height(px(23.0)).text_color(move || theme().foreground);
    page(
        Step::Text,
        tr("¿Qué hace Tiro con lo que dices?"),
        "",
        view()
            .gap(px(12.0))
            .pt(px(6.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(12.0))
                    .child(mode(Polish::Off, tr("Tal cual"), tr("Lo que se oyó, con su puntuación.")))
                    .child(mode(Polish::Clean, tr("Limpio"), tr("Sin muletillas ni rectificaciones.")))
                    .child(mode(Polish::Format, tr("Con formato"), tr("Limpio, con listas y párrafos."))),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(240.0))
                            .gap(px(10.0))
                            .px(px(16.0))
                            .py(px(14.0))
                            .rounded(px(20.0))
                            .bg(move || theme().secondary)
                            .child(tag(icons::MIC, tr("TÚ DICES"), false))
                            .child(dynamic(move || heard(polish.get() != Polish::Off)))
                            .child(view().flex_1())
                            .child(
                                text(move || {
                                    if polish.get() == Polish::Off {
                                        tr("Tiro solo añade la puntuación.")
                                    } else {
                                        tr("Tachado: lo que Tiro quita.")
                                    }
                                })
                                .text_size(px(12.0))
                                .text_color(move || theme().muted_foreground),
                            ),
                    )
                    .child(view().justify_center().child(icon(icons::ARROW, 22.0, || theme().foreground)))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(240.0))
                            .gap(px(10.0))
                            .px(px(16.0))
                            .py(px(14.0))
                            .rounded(px(20.0))
                            .border_2()
                            .border_color(move || theme().foreground)
                            .bg(move || theme().card)
                            .child(tag(icons::CHECK, tr("TIRO ESCRIBE"), true))
                            .child(dynamic(move || match polish.get() {
                                Polish::Off => written(
                                    tr("Eh, bueno, quiero que revises el contrato, no, espera, el anexo, y me digas tres cosas: el plazo, el precio y la fianza."),
                                )
                                .into_element(),
                                Polish::Clean => written(
                                    tr("Quiero que revises el anexo y me digas tres cosas: el plazo, el precio y la fianza."),
                                )
                                .into_element(),
                                Polish::Format => view()
                                    .gap(px(2.0))
                                    .child(written(tr("Quiero que revises el anexo y me digas tres cosas:")))
                                    .child(written(tr("1. El plazo.")))
                                    .child(written(tr("2. El precio.")))
                                    .child(written(tr("3. La fianza.")))
                                    .into_element(),
                            })),
                    ),
            )
            .child(note(trf(
                "«Tal cual» no descarga el modelo de pulido: {} menos. Se puede cambiar después, también por aplicación.",
                &[&setup::gb(setup::size(VoicePart::Polish))],
            )))
            .child(check(
                tr("Enseñarme el texto antes de insertarlo"),
                tr("Ctrl+Enter lo inserta, Esc lo descarta. Sin esto, se pega al terminar."),
                move || store.settings.with(|s| s.confirm),
                move || app::change_settings(&b, |s| s.confirm = !s.confirm),
            ))
            .child(live_text(d))
            // Asked only of an account that can: an administrator's, not running as one.
            .when(crate::elevate::can_elevate(), |v| {
                v.child(check(
                    tr("Iniciar Tiro como administrador"),
                    tr("No hace falta. Windows no deja que un programa normal escriba en una ventana abierta como administrador: ahí Tiro deja el texto copiado y lo pegas tú. Actívalo solo si dictas a menudo en ventanas así; Windows pedirá permiso una vez. Tiro, sus modelos y tu programa propio tendrán entonces todos los permisos, y otro programa de tu cuenta podría usar a Tiro para conseguirlos."),
                    move || store.settings.with(|s| s.elevated),
                    move || app::set_elevated(&c, !c.store.settings.with_untracked(|s| s.elevated), false),
                ))
            }),
        foot(store.setup, view(), onward(store.setup)),
    )
}

/// The small name of a line of a level's card, before what it says.
fn fact(name: &'static str, about: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .gap(px(8.0))
        .child(view().w(px(52.0)).pt(px(2.0)).child(label(name)))
        .child(view().flex_1().child(text(about).text_size(px(13.0)).line_height(px(19.0)).text_color(move || theme().foreground)))
}

/// A level's card: what it is, its models, and what it weighs. Pressing it chooses it.
fn level(
    name: &'static str,
    badge: impl IntoReactive<SharedString>,
    lit: bool,
    pitch: &'static str,
    facts: [(&'static str, &'static str); 3],
    weight: String,
    parts: String,
    on: impl Fn() -> bool + Copy + 'static,
    choose: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(choose)
        .cursor_pointer()
        .accessibility_label(name)
        .flex_1()
        .min_w(px(260.0))
        .min_h(px(270.0))
        .gap(px(10.0))
        .p(px(18.0))
        .rounded(px(22.0))
        .border_2()
        .border_color(move || if on() { theme().foreground } else { theme().border })
        .bg(move || if on() { theme().card } else { theme().background })
        .transition_colors()
        .duration(motion::BASE)
        .hover(|s| s.border_color(theme().muted_foreground))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(2.0)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(view().flex_1().child(
                    text(name).text_size(px(21.0)).font_weight(FontWeight::BOLD).text_color(move || theme().foreground),
                ))
                .child(
                    view().px(px(10.0)).py(px(4.0)).rounded(px(12.0)).bg(move || if lit { theme().primary } else { theme().secondary }).child(
                        text(badge).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground),
                    ),
                ),
        )
        .child(text(pitch).text_size(px(14.0)).line_height(px(20.0)).text_color(move || theme().muted_foreground))
        .child(view().gap(px(6.0)).child(facts.map(|(n, a)| fact(n, a)).into_iter().collect::<Vec<_>>()))
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(move || theme().border)
                .child(view().flex_1().child(
                    text(weight).text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().text_color(move || theme().foreground),
                ))
                .child(text(parts).text_size(px(12.0)).whitespace_nowrap().text_color(move || theme().muted_foreground)),
        )
}

/// What the computer runs the models on, as a pill: lit when it is a GPU, or a Mac's chip,
/// that holds the quality level.
fn machine(store: Store) -> impl IntoElement {
    let lit = move || app::offers_quality(&store);
    view()
        .self_start()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(14.0))
        .py(px(7.0))
        .rounded(px(16.0))
        .bg(move || if lit() { theme().foreground } else { theme().secondary })
        .child(view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || if lit() { theme().primary } else { theme().muted_foreground }))
        .child(
            text(move || match store.gpu.get() {
                Some(gpu) => {
                    let memory = gpu.memory().map(|m| format!(" · {m}")).unwrap_or_default();
                    if gpu.shared {
                        trf("{} detectado · {} de memoria", &[&gpu.name, &gpu.memory().unwrap_or_default()])
                    } else if gpu.holds_quality() {
                        trf("GPU dedicada detectada · {}{}", &[&gpu.name, &memory])
                    } else {
                        trf("GPU dedicada con poca memoria · {}{}", &[&gpu.name, &memory])
                    }
                }
                None => trf(
                    "Sin GPU dedicada · {} núcleos",
                    &[&std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)],
                ),
            })
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || if lit() { theme().background } else { theme().foreground }),
        )
}

fn models(app: App) -> impl IntoElement {
    let store = app.store;
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    let offered = move || app::offers_quality(&store);
    let mac = move || app::on_apple_chip(&store);
    let best = move || offered() && store.settings.with(|s| s.best_quality);
    let fast = setup::size(VoicePart::Speech) + setup::size(VoicePart::Polish);
    let quality = setup::size(VoicePart::Quality);
    let need = move || app::plan(&store).iter().map(|p| setup::size(*p)).sum::<u64>();
    let missing = move || app::plan(&store).iter().filter(|p| !app::installed(&store, **p)).map(|p| setup::size(*p)).sum::<u64>();
    let room = move || store.free.get().is_none_or(|free| free >= missing());
    let fast_parts = trf("voz {} · pulido {}", &[&setup::gb(setup::size(VoicePart::Speech)), &setup::gb(setup::size(VoicePart::Polish))]);
    let step = store.setup;
    page(
        Step::Models,
        move || match (mac(), offered()) {
            (true, true) => tr("Tu Mac puede con más"),
            (true, false) => tr("Los modelos para tu Mac"),
            (false, true) => tr("Tu equipo puede con más"),
            (false, false) => tr("Los modelos para tu equipo"),
        },
        "",
        view()
            .gap(px(14.0))
            .pt(px(2.0))
            .child(machine(store))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(14.0))
                    .child(dynamic(move || {
                        let a = a.clone();
                        // A Mac's times are estimates, from the card's and what llama.cpp
                        // writes on each chip (docs/superpowers/specs, "On a Mac").
                        let mac = mac();
                        if offered() {
                            level(
                                tr("Rápido"),
                                tr("Recomendado"),
                                true,
                                if mac {
                                    tr("El de todos los equipos. Texto pulido en un momento en tu chip.")
                                } else {
                                    tr("El de todos los equipos. Texto pulido casi al instante en tu GPU.")
                                },
                                [
                                    (tr("VOZ"), tr("Parakeet Ultra: 4,6 % de palabras erradas en español, 1,4 % en inglés.")),
                                    (tr("PULIDO"), tr("Gemma 4 E4B: acierta 175 de 186 textos de prueba.")),
                                    (tr("TARDA"), if mac { tr("Unos 1,5 s en pulir un párrafo (estimado).") } else { tr("0,4 s en pulir un párrafo.") }),
                                ],
                                setup::gb(fast),
                                fast_parts.clone(),
                                move || !best(),
                                move || app::change_settings(&a, |s| s.best_quality = false),
                            )
                            .into_element()
                        } else if mac {
                            level(
                                tr("Rápido"),
                                tr("El tuyo"),
                                true,
                                tr("Hechos para tu chip: Tiro transcribe mientras hablas y, al terminar, solo falta el último tramo."),
                                [
                                    (tr("VOZ"), tr("Parakeet Ultra: 4,6 % de palabras erradas en español, 1,4 % en inglés.")),
                                    (tr("PULIDO"), tr("Gemma 4 E4B: acierta 175 de 186 textos de prueba.")),
                                    (tr("TARDA"), tr("De 1,5 a 4 s en pulir un párrafo, según el chip (estimado).")),
                                ],
                                setup::gb(fast),
                                fast_parts.clone(),
                                || true,
                                || {},
                            )
                            .into_element()
                        } else {
                            level(
                                tr("Rápido"),
                                tr("El tuyo"),
                                true,
                                tr("Hechos para el procesador: Tiro transcribe mientras hablas y, al terminar, solo falta el último tramo."),
                                [
                                    (tr("VOZ"), tr("Parakeet Ultra: texto 0,6 s después de terminar.")),
                                    (tr("PULIDO"), tr("Gemma 4 E4B: 1,7 s para un dictado de 11 s.")),
                                    (tr("DISCO"), tr("Guarda además unos 100 MB por tipo de texto para arrancar al instante.")),
                                ],
                                setup::gb(fast),
                                fast_parts.clone(),
                                || true,
                                || {},
                            )
                            .into_element()
                        }
                    }))
                    .child(dynamic(move || {
                        let b = b.clone();
                        let mac = mac();
                        if offered() {
                            level(
                                tr("Máxima calidad"),
                                if mac { tr("Usa tu chip M") } else { tr("Usa la GPU") },
                                false,
                                tr("Oye y pule mejor, sobre todo rectificaciones y textos largos."),
                                [
                                    (tr("VOZ"), tr("Cohere Transcribe: 3,6 % en español, 0,4 % en inglés.")),
                                    (tr("PULIDO"), tr("Gemma 4 12B: acierta 180 de 186.")),
                                    (tr("TARDA"), if mac { tr("Unos 4 s en pulir un párrafo (estimado).") } else { tr("1,0 s en pulir un párrafo.") }),
                                ],
                                setup::over(fast + quality),
                                trf("rápidos {} · calidad {}", &[&setup::gb(fast), &setup::gb(quality)]),
                                best,
                                move || app::change_settings(&b, |s| s.best_quality = true),
                            )
                            .into_element()
                        } else {
                            // Never offered without a dedicated GPU, or a Mac, that holds it.
                            view()
                                .flex_1()
                                .min_w(px(260.0))
                                .min_h(px(270.0))
                                .gap(px(10.0))
                                .p(px(18.0))
                                .rounded(px(22.0))
                                .border_2()
                                .border_dashed()
                                .border_color(move || theme().input)
                                .bg(move || theme().muted)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(view().flex_1().child(
                                            text(tr("Máxima calidad"))
                                                .text_size(px(21.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(move || theme().muted_foreground),
                                        ))
                                        .child(view().px(px(10.0)).py(px(4.0)).rounded(px(12.0)).bg(move || theme().accent).child(
                                            text(move || {
                                                if mac {
                                                    tr("Necesita 24 GB")
                                                } else if store.gpu.get().is_some() {
                                                    tr("Necesita 12 GB")
                                                } else {
                                                    tr("Necesita GPU")
                                                }
                                            })
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || theme().foreground),
                                        )),
                                )
                                .child(
                                    text(move || {
                                        if mac {
                                            tr("Modelos más grandes, que piden un Mac con 24 GB de memoria o más. En un Mac la memoria es una sola para el sistema, tus aplicaciones y los modelos, y en este no caben con holgura.")
                                        } else if store.gpu.get().is_some() {
                                            tr("Modelos más grandes, que piden una tarjeta gráfica con 12 GB de memoria de vídeo o más. En la de este equipo no caben.")
                                        } else {
                                            tr("Modelos más grandes, que solo van fluidos en una tarjeta gráfica dedicada. En este equipo tardarían varias veces más que los rápidos.")
                                        }
                                    })
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(move || theme().muted_foreground),
                                )
                                .child(view().flex_1())
                                .child(view().pt(px(10.0)).border_t_1().border_color(move || theme().border).child(note(if mac {
                                    tr("Si más adelante cambias de Mac, Tiro te lo ofrecerá en Modelos.")
                                } else {
                                    tr("Si más adelante cambias de tarjeta, Tiro te lo ofrecerá en Modelos.")
                                })))
                                .into_element()
                        }
                    })),
            )
            .child(
                text(move || {
                    if mac() && offered() {
                        tr("Precisión medida con 186 textos de prueba y 24 grabaciones. Tiempos estimados para un chip M Pro; en un Max, cerca de la mitad. Los rápidos se quedan de reserva: Tiro los usa si los grandes no cargan.")
                    } else if mac() {
                        tr("Precisión medida con 186 textos de prueba y 24 grabaciones. Los tiempos son estimados: dependen del chip de tu Mac.")
                    } else if offered() {
                        tr("Medido en una Radeon RX 7900 XTX con 186 textos de prueba y 24 grabaciones. Los rápidos se quedan de reserva: Tiro los usa si la GPU no está disponible.")
                    } else {
                        tr("Tiempos medidos en cuatro núcleos de portátil, sin GPU. Los de tu equipo dependen de su procesador.")
                    }
                })
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(move || theme().muted_foreground),
            ),
        foot(
            step,
            text(move || {
                let free = store.free.get().map(|f| trf(" · {} libres", &[&setup::gb(f)])).unwrap_or_default();
                if !room() {
                    trf("No hay sitio: faltan {} en el disco{}", &[&setup::gb(missing()), &free])
                } else if missing() == 0 {
                    trf("Ya descargado: {}", &[&setup::gb(need())])
                } else {
                    trf("Descarga: {}{}", &[&setup::gb(missing()), &free])
                }
            })
            .text_size(px(13.0))
            .text_color(move || if room() { theme().muted_foreground } else { tok("warn") }),
            go(move || if missing() == 0 { tr("Continuar") } else { tr("Descargar") }, true, room, move || {
                app::download_plan(&c);
                step.set(Step::Download);
            }),
        ),
    )
}

/// A part of the download: its models, how far it is, and its bar.
fn part(store: Store, part: VoicePart, name: &'static str, models: &'static str) -> impl IntoElement {
    let size = setup::size(part);
    let coming = move || setup::coming(store.download.get(), store.kept.get()).filter(|d| d.part == part);
    let done = move || app::installed(&store, part);
    view()
        .gap(px(10.0))
        .px(px(20.0))
        .py(px(16.0))
        .rounded(px(22.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(text(name).text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                .child(view().flex_1().min_w(px(120.0)).child(note(format!("· {models}"))))
                .child(when(done, || icon(icons::CHECK, 14.0, || tok("ok"))))
                .child(
                    text(move || {
                        if done() {
                            trf("En el equipo · {}", &[&setup::gb(size)])
                        } else if let Some(d) = coming() {
                            if d.total == 0 {
                                tr("Preparando…").to_string()
                            } else {
                                let stopped = if store.paused.get() { tr("En pausa · ") } else { "" };
                                trf("{}{} de {}", &[&stopped, &setup::gb(d.done).trim_end_matches(" GB"), &setup::gb(d.total)])
                            }
                        } else if store.paused.get() {
                            trf("En pausa · {}", &[&setup::gb(size)])
                        } else if store.download.get().is_some() {
                            trf("En cola · {}", &[&setup::gb(size)])
                        } else {
                            trf("Pendiente · {}", &[&setup::gb(size)])
                        }
                    })
                    .font_family(MONO)
                    .text_size(px(13.0))
                    .text_color(move || if done() { tok("ok") } else { theme().foreground }),
                ),
        )
        .child(meter_bar(
            move || {
                if done() {
                    1.0
                } else {
                    coming().filter(|d| d.total > 0).map_or(0.0, |d| d.done as f32 / d.total as f32)
                }
            },
            done,
            move || !done() && store.download.get().is_some_and(|d| d.part == part),
        ))
}

fn download(app: App) -> impl IntoElement {
    let store = app.store;
    let step = store.setup;
    let (a, b) = (app.clone(), app.clone());
    let plan = computed(move || app::plan(&store));
    let all = move || plan.with(|p| p.iter().all(|p| app::installed(&store, *p)));
    let whole = move || {
        plan.with(|p| setup::progress(p, |part| app::installed(&store, part), setup::coming(store.download.get(), store.kept.get()).map(|d| (d.part, d.done))))
    };
    let wants = move |part: VoicePart| move || plan.with(|p| p.contains(&part));
    page(
        Step::Download,
        move || if all() { tr("Modelos descargados") } else { tr("Descargando los modelos") },
        "",
        view()
            .gap(px(12.0))
            .child(
                view().max_w(px(560.0)).pb(px(8.0)).child(
                    text(move || {
                        if all() {
                            tr("Tiro ya no necesita la red. Lo que elegiste está en este equipo y comprobado.")
                        } else {
                            tr("Es la única vez que Tiro usa la red. Podrás continuar cuando termine: el último paso prueba los modelos que elegiste.")
                        }
                    })
                    .text_size(px(15.0))
                    .line_height(px(23.0))
                    .text_color(move || theme().muted_foreground),
                ),
            )
            .child(part(store, VoicePart::Speech, tr("Voz"), tr("Nemotron 3.5 y Parakeet Ultra")))
            .child(when(wants(VoicePart::Polish), move || part(store, VoicePart::Polish, tr("Pulido"), "Gemma 4 E4B")))
            .child(when(wants(VoicePart::Quality), move || {
                part(store, VoicePart::Quality, tr("Máxima calidad"), tr("Cohere Transcribe y Gemma 4 12B"))
            }))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(16.0))
                    .pt(px(2.0))
                    .child(
                        view().flex_1().min_w(px(200.0)).child(
                            text(move || match store.download_error.get() {
                                Some(error) => error,
                                None if all() => tr("Cada archivo coincide con su huella publicada.").to_string(),
                                None => tr("Si se corta, sigue donde se quedó.").to_string(),
                            })
                            .text_size(px(13.0))
                            .text_color(move || if store.download_error.get().is_some() { tok("warn") } else { theme().muted_foreground }),
                        ),
                    )
                    .child(
                        text(move || {
                            let (done, total) = whole();
                            let left = setup::left(total.saturating_sub(done), store.rate.get()).filter(|_| !all());
                            let so_far = trf("{} de {}", &[&setup::gb(done).trim_end_matches(" GB"), &setup::gb(total)]);
                            left.map_or(so_far.clone(), |left| format!("{so_far} · {left}"))
                        })
                        .font_family(MONO)
                        .text_size(px(12.0))
                        .text_color(move || theme().foreground),
                    ),
            ),
        foot(
            step,
            when(move || !all(), move || {
                let a = a.clone();
                go(
                    move || {
                        if store.download.get().is_some() {
                            tr("Pausar")
                        } else if store.download_error.get().is_some() {
                            tr("Reintentar")
                        } else {
                            tr("Reanudar")
                        }
                    },
                    false,
                    || true,
                    move || {
                        if a.store.download.get_untracked().is_some() {
                            app::pause(&a)
                        } else {
                            app::download_plan(&a)
                        }
                    },
                )
            }),
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(go_when(
                    move || if all() { tr("Continuar") } else { tr("Espera mientras se descargan los modelos") },
                    true,
                    all,
                    move || !all() && store.download.get().is_some(),
                    move || {
                        let _ = &b;
                        step.set(Step::Ready)
                    },
                )),
        ),
    )
}

fn ready(app: App) -> impl IntoElement {
    let store = app.store;
    let step = store.setup;
    let (a, b, c, d) = (app.clone(), app.clone(), app.clone(), app.clone());
    let listening = move || store.sandbox.get() && store.phase.get() == Phase::Recording;
    page(
        Step::Ready,
        tr("Pruébalo aquí"),
        "",
        view()
            .gap(px(14.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(note(tr("Pulsa")))
                    .child(big_keys(move || store.settings.with(|s| key_label(s.dictate_keys()))))
                    .child(note(if CAPS_LOCK {
                        tr("dos veces y di una frase. Tócalo una vez para terminar.")
                    } else {
                        tr("y di una frase. Vuelve a pulsarlo para terminar.")
                    })),
            )
            .child(field(
                tr("Tu primer dictado"),
                view()
                    .gap(px(8.0))
                    .child(
                        input()
                            .multiline(true)
                            .value(move || store.sandbox_text.get())
                            .on_change(move |t: &str| store.sandbox_text.set(t.to_owned()))
                            .placeholder(tr("Lo que digas aparece aquí, igual que aparecerá en cualquier otra aplicación."))
                            .h(px(120.0))
                            .px(px(18.0))
                            .py(px(16.0))
                            .text_size(px(15.0))
                            .rounded(px(22.0))
                            .bg(move || theme().card)
                            .border_1()
                            .border_color(move || if listening() { tok("rec") } else { theme().input })
                            .focus(|s| s.border_color(theme().muted_foreground))
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .min_h(px(20.0))
                            .child(when(listening, || rec_dot(false)))
                            .child(label(move || match (store.phase.get(), store.sandbox.get()) {
                                (Phase::Recording, true) => tr("ESCUCHANDO: PULSA EL ATAJO PARA TERMINAR").to_string(),
                                (Phase::Finishing, true) => tr("ESCRIBIENDO…").to_string(),
                                _ => store.notice.get().unwrap_or_default().to_uppercase(),
                            })),
                    ),
            ))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(20.0))
                    .child(view().flex_1().min_w(px(260.0)).child(check(
                        tr("Abrir Tiro al iniciar sesión"),
                        tr("Se queda en la bandeja, sin modelos cargados hasta que dictes."),
                        move || store.launch_at_login.get(),
                        move || {
                            let (on, login) = (!store.launch_at_login.get_untracked(), store.launch_at_login);
                            let _ = &a;
                            spawn(async move {
                                if let Err(e) = set_launch_at_login(on).await {
                                    eprintln!("tiro: launch at login: {e}");
                                }
                                crate::login::mark();
                                login.set(launch_at_login().await);
                            });
                        },
                    )))
                    .child(view().min_w(px(260.0)).child(field(
                        tr("Aspecto"),
                        segmented(
                            vec![(Look::System, tr("Sistema")), (Look::Light, tr("Claro")), (Look::Dark, tr("Oscuro"))],
                            move || store.settings.with(|s| s.look),
                            move |l| app::change_settings(&b, |s| s.look = l),
                        ),
                    ))),
            ),
        foot(
            step,
            note(tr("Lo demás (vocabulario, atajos, reglas por aplicación) está en la ventana de Tiro.")),
            go(tr("Terminar"), true, || true, move || {
                if c.store.phase.get_untracked() != Phase::Idle {
                    app::cancel(&c);
                }
                app::finish_setup(&d)
            }),
        ),
    )
}

/// Whether the text heard shows over the widget while dictating, with a small picture of it
/// that shows the text or not as the switch says.
fn live_text(app: App) -> impl IntoElement {
    let store = app.store;
    let on = move || store.settings.with(|s| s.live_text);
    let bar = |w: f32, ink: &'static str| view().w(px(w)).h(px(5.0)).rounded(px(2.5)).bg(move || tok(ink));
    let picture = view()
        .w(px(150.0))
        .h(px(84.0))
        .rounded(px(14.0))
        .bg(move || theme().background)
        .items_center()
        .justify_end()
        .gap(px(5.0))
        .pb(px(10.0))
        .accessibility_elements_hidden(true)
        .child(
            view()
                .w(px(128.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(8.0))
                .bg(move || tok("widget"))
                .opacity(move || if on() { 1.0_f32 } else { 0.0 })
                .translate_y(move || px(if on() { 0.0 } else { 4.0 }))
                .transition_all()
                .duration(motion::BASE)
                .ease_out()
                .child(
                    text(tr("Hola Marta, te escribo para"))
                        .text_size(px(10.0))
                        .line_height(px(13.0))
                        .text_color(move || tok("widget-fg"))
                        .child(text(tr(" confirmar que")).text_color(move || tok("widget-muted"))),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .h(px(18.0))
                .pl(px(7.0))
                .pr(px(3.0))
                .rounded(px(9.0))
                .bg(move || tok("widget"))
                .child(bar(5.0, "widget-rec"))
                .child(bar(24.0, "widget-dot-off"))
                .child(view().w(px(12.0)).h(px(12.0)).rounded(px(6.0)).bg(move || tok("widget-button"))),
        );
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(16.0))
        .p(px(14.0))
        .rounded(px(20.0))
        .bg(move || theme().secondary)
        .child(picture)
        .child(
            view()
                .flex_1()
                .min_w(px(200.0))
                .gap(px(3.0))
                .child(
                    text(tr("Ver el texto mientras hablas"))
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(note(tr(
                    "Por si prefieres leer lo que entiende Tiro en lugar de fiarte solo del widget. Se puede cambiar en Ajustes.",
                ))),
        )
        .child(toggle(on, move || app::change_settings(&app, |s| s.live_text = !s.live_text)))
}
