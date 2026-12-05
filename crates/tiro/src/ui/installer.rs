//! The installer's and the uninstaller's window (`crate::installer`): Tiro's own, with no
//! frame of the system's. The steps go down the left as in the first run; each one is a
//! title, what it asks and the buttons that leave it.

use crate::installer::{self as setup, Choices, Progress, Step};
use crate::lang::{self, Lang, tr, trf};
use crate::ui::setup::go;
use crate::ui::widgets::{MONO, check, icon, icons, label, mark, meter_bar, motion, rise, row, tok, toggle};
use nsh_base::{button, input, theme};
use nsh_core::desktop::{WindowAttributes, WindowControl, WindowFrameStyle, WindowPosition};
use nsh_core::element::desktop::{on_app_quit, quit, window};
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// The window's size in points.
pub const WIDTH: i32 = 720;
pub const HEIGHT: i32 = 480;

const LICENSE: &str = include_str!("../../../../LICENSE");

/// How many files Inno Setup writes, as `tools/package.ps1` counted them: the bar's whole.
fn total_files() -> u32 {
    option_env!("TIRO_SETUP_FILES").and_then(|n| n.parse().ok()).filter(|n| *n > 0).unwrap_or(48)
}

/// What the window holds while it is open.
#[derive(Clone, Copy)]
struct Flow {
    step: Signal<Step>,
    lang: Signal<Lang>,
    accepted: Signal<bool>,
    path: Signal<String>,
    startup: Signal<bool>,
    desktop: Signal<bool>,
    open_after: Signal<bool>,
    files: Signal<u32>,
}

impl Flow {
    fn new(step: Step, path: String) -> Flow {
        let lang = Lang::system();
        lang::set(lang);
        Flow {
            step: signal(step),
            lang: signal(lang),
            accepted: signal(false),
            path: signal(path),
            startup: signal(true),
            desktop: signal(false),
            open_after: signal(true),
            files: signal(0),
        }
    }

    fn dir(self) -> Option<PathBuf> {
        setup::valid_dir(&self.path.get())
    }

    fn to(self, step: Step) -> impl Fn() + Copy + 'static {
        move || self.step.set(step)
    }
}

/// The installer's steps, from the language on.
pub fn install_steps() -> impl IntoElement {
    frame(Flow::new(Step::Language, setup::default_dir().display().to_string()))
}

/// The uninstaller's steps, for the folder it was started for.
pub fn uninstall_steps() -> impl IntoElement {
    frame(Flow::new(Step::Confirm, setup::uninstall_folder().display().to_string()))
}

/// The installer's window: the installer build of Tiro opens on it.
#[component]
pub fn Installer() -> impl IntoElement {
    own_window(install_steps)
}

/// The uninstaller's window: `Tiro.exe --uninstall` opens on it, from a copy of itself.
#[component]
pub fn Uninstaller() -> impl IntoElement {
    // The copy that removed Tiro goes too, however the window is closed.
    on_app_quit(|| async { setup::remove_this_copy() });
    own_window(uninstall_steps)
}

/// A window with no frame of the system's, its size fixed, holding `content`; closing it
/// ends the program.
fn own_window<E: IntoElement>(content: impl Fn() -> E + 'static) -> impl IntoElement {
    let mut attrs = WindowAttributes::default();
    attrs.frame = Some(WindowFrameStyle::None);
    attrs.transparent = Some(true);
    attrs.shadow = Some(true);
    attrs.resizable = Some(false);
    attrs.maximizable = Some(false);
    view().child(
        window()
            .id("setup")
            .title("Tiro")
            .default_size(size(px(WIDTH as f32), px(HEIGHT as f32)))
            .default_position(WindowPosition::Center)
            .attributes(attrs)
            .open(|| true)
            .on_open_change(|e| {
                if !e.open {
                    quit();
                }
            })
            .content(content),
    )
}

fn frame(f: Flow) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .rounded(px(12.0))
        .overflow_hidden()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().background)
        .child(dynamic(move || {
            // Every text is made again in the language chosen.
            lang::set(f.lang.get());
            let at = move |s: Step| move || f.step.get() == s;
            view()
                .flex_1()
                .flex_row()
                .child(side(f))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(title_bar())
                        .child(when(at(Step::Language), move || language(f)))
                        .child(when(at(Step::Welcome), move || welcome(f)))
                        .child(when(at(Step::License), move || license(f)))
                        .child(when(at(Step::Folder), move || folder(f)))
                        .child(when(at(Step::Options), move || options(f)))
                        .child(when(at(Step::Running), move || running(f)))
                        .child(when(at(Step::Installing), move || installing(f)))
                        .child(when(at(Step::Done), move || done(f)))
                        .child(when(at(Step::Failed), move || failed(f)))
                        .child(when(at(Step::Confirm), move || confirm(f)))
                        .child(when(at(Step::Removing), move || removing(f)))
                        .child(when(at(Step::Removed), move || removed(f)))
                        .child(when(at(Step::NotRemoved), move || not_removed(f))),
                )
        }))
}

/// The steps down the left, on ink; the window is dragged by it.
fn side(f: Flow) -> impl IntoElement {
    let names: Vec<&'static str> = if f.step.get_untracked().removing() {
        vec![tr("Confirmar"), tr("Quitar")]
    } else {
        vec![tr("Idioma"), tr("Bienvenida"), tr("Licencia"), tr("Carpeta"), tr("Opciones"), tr("Instalación")]
    };
    view()
        .w(px(212.0))
        .px(px(20.0))
        .pt(px(22.0))
        .pb(px(20.0))
        .gap(px(30.0))
        .bg(move || theme().foreground)
        .window_drag(true)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(mark(28.0))
                .child(text("Tiro").text_size(px(21.0)).font_weight(FontWeight::BOLD).text_color(move || theme().background)),
        )
        .child(
            view().gap(px(14.0)).child(
                names
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let done = move || f.step.get().place() > i;
                        let on = move || f.step.get().place() == i;
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                view()
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .rounded(px(10.0))
                                    .items_center()
                                    .justify_center()
                                    .border_2()
                                    .border_color(move || if on() || done() { theme().background } else { theme().muted_foreground })
                                    .bg(move || if done() { theme().background } else { tok("clear") })
                                    .transition_colors()
                                    .duration(motion::BASE)
                                    .child(icon(icons::CHECK, 13.0, move || if done() { theme().foreground } else { tok("clear") })),
                            )
                            .child(
                                text(name)
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || theme().background)
                                    .opacity(move || if on() || done() { 1.0_f32 } else { 0.62 }),
                            )
                    })
                    .collect::<Vec<_>>(),
            ),
        )
        .child(view().flex_1())
        .child(
            text(format!("v{} · AGPL-3.0", env!("CARGO_PKG_VERSION")))
                .font_family(MONO)
                .text_size(px(12.0))
                .text_color(move || theme().background)
                .opacity(0.7),
        )
}

/// The window's own bar: it drags the window, and holds its two buttons.
fn title_bar() -> impl IntoElement {
    view()
        .h(px(36.0))
        .flex_row()
        .justify_end()
        .window_drag(true)
        .child(control(WindowControl::Minimize, icons::MINUS))
        .child(control(WindowControl::Close, icons::CLOSE))
}

/// One of the window's buttons; the system carries out its press, and tells assistive
/// technologies what it is.
fn control(kind: WindowControl, data: &'static str) -> impl IntoElement {
    view()
        .window_control(kind)
        .cursor_pointer()
        .w(px(44.0))
        .h(px(36.0))
        .items_center()
        .justify_center()
        .transition_colors()
        .duration(motion::FAST)
        .hover(|s| s.bg(tok("hover")))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(theme().ring).outline_offset(px(-2.0)))
        .child(icon(data, 14.0, || theme().foreground))
}

/// A step: its title, what it asks, and under a line the buttons that leave it, with where
/// the installer is beside them.
fn page(
    f: Flow,
    title: impl IntoReactive<SharedString>,
    lead: String,
    body: impl IntoElement,
    buttons: impl IntoElement,
) -> impl IntoElement {
    let step = f.step.get_untracked();
    let whereabouts = if step.removing() {
        tr("Desinstalar").to_string()
    } else if step == Step::Done {
        String::new()
    } else {
        trf("Paso {} de {}", &[&(step.place().min(5) + 1), &6])
    };
    view()
        .flex_1()
        .child(
            scroll().flex_1().child(
                view()
                    .px(px(40.0))
                    .pt(px(4.0))
                    .pb(px(12.0))
                    .gap(px(14.0))
                    .child(rise(
                        0.0,
                        text(title).text_size(px(28.0)).line_height(px(33.0)).font_weight(FontWeight::BOLD).text_color(move || theme().foreground),
                    ))
                    .when(!lead.is_empty(), |v| {
                        v.child(rise(
                            40.0,
                            text(lead).text_size(px(14.0)).line_height(px(21.0)).text_color(move || theme().muted_foreground),
                        ))
                    })
                    .child(rise(80.0, body)),
            ),
        )
        .child(
            view()
                .h(px(72.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .pl(px(40.0))
                .pr(px(20.0))
                .border_t_1()
                .border_color(move || theme().border)
                .child(view().flex_1().child(label(whereabouts)))
                .child(buttons),
        )
}

fn buttons(back: Option<impl IntoElement>, next: impl IntoElement) -> impl IntoElement {
    view().flex_row().gap(px(10.0)).when_some(back, |v, b| v.child(b)).child(next)
}

fn none() -> Option<View> {
    None
}

/// A language of the installer, as a choice.
fn tongue(f: Flow, lang: Lang, help: &'static str) -> impl IntoElement {
    let on = move || f.lang.get() == lang;
    button()
        .on_press(move || f.lang.set(lang))
        .cursor_pointer()
        .accessibility_label(lang.name())
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .h(px(64.0))
        .px(px(18.0))
        .rounded(px(18.0))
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
        .child(
            view()
                .gap(px(2.0))
                .child(text(lang.name()).text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                .when(!help.is_empty(), |v| {
                    v.child(text(help).text_size(px(13.0)).text_color(move || theme().muted_foreground))
                }),
        )
}

fn language(f: Flow) -> impl IntoElement {
    let detected = |lang: Lang| if Lang::system() == lang { tr("Detectado en este equipo") } else { "" };
    page(
        f,
        tr("Elige el idioma"),
        tr("Es el idioma del instalador. Tiro te deja elegir el suyo al abrirlo por primera vez.").into(),
        view().gap(px(10.0)).child(tongue(f, Lang::Es, detected(Lang::Es))).child(tongue(f, Lang::En, detected(Lang::En))),
        buttons(none(), go(tr("Siguiente"), true, || true, f.to(Step::Welcome))),
    )
}

/// One of the things Tiro is, with a dot before it.
fn point(title: &'static str, help: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .gap(px(12.0))
        .child(view().w(px(8.0)).h(px(8.0)).mt(px(6.0)).rounded(px(4.0)).bg(move || theme().primary))
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(text(title).text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
                .child(text(help).text_size(px(13.0)).line_height(px(19.0)).text_color(move || theme().muted_foreground)),
        )
}

fn welcome(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("Escribe con la voz, en cualquier aplicación"),
        trf("Vamos a instalar Tiro {} en tu cuenta. No hacen falta permisos de administrador.", &[&env!("CARGO_PKG_VERSION")]),
        view()
            .gap(px(14.0))
            .child(point(
                tr("Dicta donde escribes"),
                tr("Correo, documentos, chats o el terminal: el texto llega a la ventana que tenías delante."),
            ))
            .child(point(
                tr("Nada sale de tu equipo"),
                tr("Los modelos se descargan una vez y corren aquí, sin cuenta y sin conexión."),
            )),
        buttons(Some(go(tr("Atrás"), false, || true, f.to(Step::Language))), go(tr("Siguiente"), true, || true, f.to(Step::License))),
    )
}

fn license(f: Flow) -> impl IntoElement {
    let accepted = f.accepted;
    page(
        f,
        tr("Licencia"),
        tr("Tiro es software libre bajo la GNU AGPL v3: puedes usarlo, estudiarlo y compartirlo.").into(),
        view()
            .gap(px(8.0))
            .child(
                scroll()
                    .h(px(132.0))
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(move || theme().border)
                    .bg(move || theme().card)
                    .child(
                        text(LICENSE)
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .line_height(px(18.0))
                            .text_color(move || theme().card_foreground)
                            .p(px(14.0)),
                    ),
            )
            .child(check(tr("He leído y acepto la licencia"), "", move || accepted.get(), move || accepted.update(|a| *a = !*a))),
        buttons(
            Some(go(tr("Atrás"), false, || true, f.to(Step::Welcome))),
            go(tr("Siguiente"), true, move || accepted.get(), f.to(Step::Folder)),
        ),
    )
}

/// A size as people read it: size_text, or gigabytes with one decimal from one on.
fn size_text(bytes: u64) -> String {
    if bytes < 1 << 30 {
        format!("{} MB", bytes.div_ceil(1 << 20))
    } else {
        lang::number(format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64).replace('.', ","))
    }
}

/// A number of the folder's step: what it is over its value.
fn stat(name: &'static str, value: impl IntoReactive<SharedString>) -> impl IntoElement {
    view()
        .flex_1()
        .gap(px(4.0))
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(14.0))
        .bg(move || theme().secondary)
        .child(label(name))
        .child(text(value).font_family(MONO).text_size(px(14.0)).text_color(move || theme().secondary_foreground))
}

fn folder(f: Flow) -> impl IntoElement {
    let path = f.path;
    let free = move || f.dir().and_then(|d| setup::free_bytes(&d));
    let room = move || match (free(), setup::needed_bytes()) {
        (Some(free), Some(needed)) => free >= needed,
        _ => true,
    };
    let fine = move || f.dir().is_some() && room();
    page(
        f,
        tr("¿Dónde lo instalo?"),
        tr("Se instala solo para tu cuenta. Escribe otra ruta si la prefieres.").into(),
        view()
            .gap(px(12.0))
            .child(text(tr("Carpeta")).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(move || theme().foreground))
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        input()
                            .value(move || path.get())
                            .on_change(move |t: &str| path.set(t.to_owned()))
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(44.0))
                            .px(px(14.0))
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(move || if f.dir().is_some() { theme().input } else { theme().destructive })
                            .focus(|s| s.border_color(theme().muted_foreground))
                            .bg(move || theme().card)
                            .font_family(MONO)
                            .text_size(px(13.0))
                            .text_color(move || theme().foreground),
                    )
                    .child(go(tr("Restablecer"), false, || true, move || path.set(setup::default_dir().display().to_string()))),
            )
            .child(when(move || f.dir().is_none(), || {
                text(tr("Escribe una ruta completa, como C:\\Tiro.")).text_size(px(13.0)).text_color(move || theme().destructive)
            }))
            .child(when(move || !room(), || {
                text(tr("No hay espacio suficiente en ese disco.")).text_size(px(13.0)).text_color(move || theme().destructive)
            }))
            .child(
                view()
                    .flex_row()
                    .gap(px(10.0))
                    .child(stat(tr("ESPACIO NECESARIO"), setup::needed_bytes().map(size_text).unwrap_or_else(|| "—".into())))
                    .child(stat(tr("LIBRE EN ESE DISCO"), move || free().map(size_text).unwrap_or_else(|| "—".into()))),
            ),
        buttons(Some(go(tr("Atrás"), false, || true, f.to(Step::License))), go(tr("Siguiente"), true, fine, f.to(Step::Options))),
    )
}

fn options(f: Flow) -> impl IntoElement {
    let (startup, desktop) = (f.startup, f.desktop);
    page(
        f,
        tr("Opciones"),
        String::new(),
        view()
            .gap(px(10.0))
            .child(row(
                tr("Iniciar Tiro con el sistema"),
                tr("Recomendado: si no lo activas, tendrás que abrir Tiro cada vez que quieras dictar."),
                toggle(move || startup.get(), move || startup.update(|s| *s = !*s)),
            ))
            .child(row(
                tr("Acceso directo en el escritorio"),
                tr("Tiro ya queda en el menú Inicio."),
                toggle(move || desktop.get(), move || desktop.update(|d| *d = !*d)),
            )),
        buttons(
            Some(go(tr("Atrás"), false, || true, f.to(Step::Folder))),
            go(tr("Instalar"), true, || true, move || f.step.set(Step::Options.next(f.dir().is_some_and(|d| setup::tiro_open(&d))))),
        ),
    )
}

fn running(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("Tiro está abierto"),
        tr("Para instalar esta versión hay que cerrarlo un momento. Si estás dictando, termina antes de seguir.").into(),
        view(),
        buttons(Some(go(tr("Cancelar"), false, || true, f.to(Step::Options))), go(tr("Cerrar Tiro y seguir"), true, || true, f.to(Step::Installing))),
    )
}

/// Watches work going on out of sight until it ends, then goes to `ok` or `failed`.
fn follow(f: Flow, progress: Arc<Progress>, at: Step, ok: Step, failed: Step) {
    set_interval(Duration::from_millis(200), move || {
        if f.step.get_untracked() != at {
            return;
        }
        f.files.set(progress.files.load(Ordering::Relaxed));
        match progress.end.load(Ordering::Relaxed) {
            Progress::DONE => f.step.set(ok),
            Progress::FAILED => f.step.set(failed),
            _ => {}
        }
    });
}

fn installing(f: Flow) -> impl IntoElement {
    let progress = Arc::new(Progress::default());
    if let Some(dir) = f.dir() {
        f.files.set(0);
        let choices = Choices { lang: f.lang.get_untracked(), dir, startup: f.startup.get_untracked(), desktop: f.desktop.get_untracked() };
        setup::install(choices, progress.clone());
        follow(f, progress, Step::Installing, Step::Done, Step::Failed);
    }
    let files = f.files;
    let share = move || files.get() as f32 / total_files() as f32;
    page(
        f,
        tr("Instalando Tiro"),
        String::new(),
        view()
            .gap(px(10.0))
            .pt(px(18.0))
            .child(
                view()
                    .flex_row()
                    .justify_between()
                    .child(text(tr("Copiando archivos")).text_size(px(13.0)).text_color(move || theme().muted_foreground))
                    .child(
                        text(move || format!("{} %", (share() * 100.0).min(99.0) as u32))
                            .font_family(MONO)
                            .text_size(px(13.0))
                            .text_color(move || theme().foreground),
                    ),
            )
            .child(meter_bar(share, || false, || true, false)),
        view(),
    )
}

fn done(f: Flow) -> impl IntoElement {
    let open_after = f.open_after;
    page(
        f,
        tr("Tiro está instalado"),
        tr("Al abrirlo te guía en unos pasos: micrófono, atajo y modelos.").into(),
        check(tr("Abrir Tiro ahora"), "", move || open_after.get(), move || open_after.update(|o| *o = !*o)),
        buttons(
            none(),
            go(tr("Terminar"), true, || true, move || {
                if let (true, Some(dir)) = (open_after.get_untracked(), f.dir()) {
                    setup::open_tiro(&dir);
                }
                quit();
            }),
        ),
    )
}

fn failed(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("No se pudo instalar Tiro"),
        tr("Vuelve a intentarlo. Si sigue sin funcionar, descarga el instalador de nuevo.").into(),
        view(),
        buttons(Some(go(tr("Cerrar"), false, || true, quit)), go(tr("Reintentar"), true, || true, f.to(Step::Installing))),
    )
}

fn confirm(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("¿Quitar Tiro de este equipo?"),
        tr("Cerramos Tiro y su motor, y borramos su carpeta y sus accesos directos.").into(),
        view().px(px(14.0)).py(px(12.0)).rounded(px(14.0)).bg(move || theme().secondary).child(
            text(f.path.get_untracked()).font_family(MONO).text_size(px(12.5)).text_color(move || theme().secondary_foreground),
        ),
        buttons(Some(go(tr("Cancelar"), false, || true, quit)), go(tr("Desinstalar"), true, || true, f.to(Step::Removing))),
    )
}

fn removing(f: Flow) -> impl IntoElement {
    let progress = Arc::new(Progress::default());
    setup::uninstall(PathBuf::from(f.path.get_untracked()), progress.clone());
    follow(f, progress, Step::Removing, Step::Removed, Step::NotRemoved);
    page(f, tr("Quitando Tiro"), String::new(), view().pt(px(18.0)).child(meter_bar(|| 1.0, || false, || true, false)), view())
}

fn removed(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("Tiro ya no está en este equipo"),
        trf("Tus ajustes, dictados y modelos siguen en {}.", &[&crate::paths::home().display()]),
        view(),
        buttons(none(), go(tr("Cerrar"), true, || true, quit)),
    )
}

fn not_removed(f: Flow) -> impl IntoElement {
    page(
        f,
        tr("No se pudo quitar Tiro"),
        tr("Cierra Tiro si sigue abierto y vuelve a intentarlo.").into(),
        view(),
        buttons(Some(go(tr("Cerrar"), false, || true, quit)), go(tr("Reintentar"), true, || true, f.to(Step::Removing))),
    )
}

/// Ends the update's window. NSH's `quit` leaves its overlay window up and the process
/// running (seen on Windows: hours on "Opening Tiro"), and there is nothing to save.
fn leave() {
    std::process::exit(0);
}

/// Where an update stands, in the window that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The Tiro that asked for it is closing.
    Closing,
    Installing,
    /// The new Tiro is starting.
    Opening,
    Failed,
}

/// The window an update shows while it replaces Tiro: in the corner where the notice was,
/// in the floating widget's colours, never taking the focus. It closes once the new Tiro runs.
#[component]
pub fn Updater() -> impl IntoElement {
    use crate::ui::notice;
    use crate::ui::widgets::widget_mark;
    use nsh_core::desktop::{WindowKind, WindowPointerEvents};
    // The texts in the owner's language, as Tiro has it.
    let lang = crate::settings::Settings::load(&crate::paths::home().join("settings.json")).lang;
    lang::set(lang);
    let stage = signal(Stage::Closing);
    let files = signal(0u32);
    let progress = Arc::new(Progress::default());
    setup::update(setup::update_args(), progress.clone());
    let since = std::time::Instant::now();
    set_interval(Duration::from_millis(200), move || {
        let written = progress.files.load(Ordering::Relaxed);
        files.set(written);
        match (stage.get_untracked(), progress.end.load(Ordering::Relaxed)) {
            (Stage::Closing, Progress::GOING) if written > 0 => stage.set(Stage::Installing),
            (Stage::Closing | Stage::Installing, Progress::DONE) => stage.set(Stage::Opening),
            (Stage::Closing | Stage::Installing, Progress::FAILED) => stage.set(Stage::Failed),
            // The new Tiro runs, and the window was read: it goes.
            (Stage::Opening, _) => {
                let open = setup::previous_dir().is_some_and(|dir| setup::tiro_open(&dir));
                if (open && since.elapsed() > Duration::from_millis(1500)) || since.elapsed() > Duration::from_secs(60) {
                    leave();
                }
            }
            _ => {}
        }
    });
    let share = move || match stage.get() {
        Stage::Closing => 0.05,
        Stage::Installing => 0.1 + 0.8 * (files.get() as f32 / total_files() as f32).min(1.0),
        _ => 1.0,
    };
    let step = move |name: &'static str, at: Stage| {
        let rank = |s: Stage| match s {
            Stage::Closing => 0,
            Stage::Installing => 1,
            Stage::Opening => 2,
            Stage::Failed => 3,
        };
        let done = move || rank(stage.get()) > rank(at);
        let now = move || stage.get() == at;
        view()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(
                view()
                    .w(px(10.0))
                    .h(px(10.0))
                    .rounded(px(5.0))
                    .border_2()
                    .border_color(move || if done() { tok("widget-fg") } else if now() { theme().primary } else { tok("widget-border") })
                    .bg(move || if done() { tok("widget-fg") } else if now() { theme().primary } else { tok("clear") }),
            )
            .child(
                text(tr(name))
                    .flex_1()
                    .text_size(px(13.0))
                    .font_weight(if at == Stage::Installing { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .text_color(move || if done() || now() { tok("widget-fg") } else { tok("widget-muted") }),
            )
            .child(
                text(move || if done() { tr("hecho") } else if now() { "…" } else { "" })
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(move || tok("widget-muted")),
            )
    };
    let failed = move || stage.get() == Stage::Failed;
    let opening = move || stage.get() == Stage::Opening;
    let content = move || {
        view().flex_1().child(
            view()
                .flex_1()
                .p(px(20.0))
                .gap(px(16.0))
                .rounded(px(22.0))
                .border_1()
                .border_color(move || tok("widget-border"))
                .bg(move || tok("widget"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(widget_mark(36.0))
                        .child(
                            text(move || match stage.get() {
                                Stage::Failed => tr("La actualización no terminó"),
                                Stage::Opening => tr("Abriendo Tiro"),
                                _ => tr("Actualizando Tiro"),
                            })
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || tok("widget-fg")),
                        ),
                )
                .child(when(move || !failed(), move || {
                    view()
                        .gap(px(14.0))
                        .child(meter_bar(share, opening, move || !opening(), true))
                        .child(
                            view()
                                .gap(px(8.0))
                                .child(step("Cerrando Tiro", Stage::Closing))
                                .child(step("Instalando la versión nueva", Stage::Installing))
                                .child(step("Abriendo Tiro", Stage::Opening)),
                        )
                        .child(
                            text(tr("No hace falta hacer nada. Tus ajustes, tu vocabulario y tus modelos se quedan."))
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(move || tok("widget-muted")),
                        )
                }))
                .child(when(failed, move || {
                    view()
                        .gap(px(14.0))
                        .child(
                            text(tr("No se pudo instalar la versión nueva. La que tenías sigue aquí."))
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(move || tok("widget-fg")),
                        )
                        .child(buttons(
                            Some(go(tr("Cerrar"), false, || true, leave)),
                            go(tr("Abrir Tiro"), true, || true, || {
                                if let Some(dir) = setup::previous_dir() {
                                    setup::open_tiro(&dir);
                                }
                                leave();
                            }),
                        ))
                }))
        )
    };
    const HEIGHT: f32 = 250.0;
    let mut attrs = WindowAttributes::default();
    attrs.frame = Some(WindowFrameStyle::None);
    attrs.transparent = Some(true);
    attrs.resizable = Some(false);
    attrs.focusable = Some(false);
    attrs.activate = Some(false);
    attrs.pointer_events = Some(WindowPointerEvents::Auto);
    let at = match notice::frame(HEIGHT) {
        Some(f) => WindowPosition::At(nsh_core::prelude::point(f.x.unwrap_or_default(), f.y.unwrap_or_default())),
        None => WindowPosition::Center,
    };
    view().child(
        window()
            .id("update")
            .kind(WindowKind::Overlay)
            .title("Tiro")
            .default_size(size(px(notice::WIDTH), px(HEIGHT)))
            .default_position(at)
            .attributes(attrs)
            .open(|| true)
            .content(content),
    )
}
