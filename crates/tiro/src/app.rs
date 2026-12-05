//! The app's state and what the shortcut, the engine and the buttons do to it. Everything
//! here runs on NSH's engine thread; blocking work goes to `blocking`.

use crate::lang::{tr, trf};
use crate::dictation::{Changes, Outcome, Phase, Session};
use crate::elevate;
use crate::engine::{Engine, Launch, Msg};
use crate::history::{Dictation, History};
use crate::insert::{self, Inserted, Key, Target};
use crate::paths;
use crate::caps::{self, Caps};
use crate::settings::{Look, Polish, Settings, CAPS_LOCK, EDIT_KEYS, PASTE_LAST_KEYS};
use crate::setup::{self, Step};
use crate::sound::{self, Cue};
use crate::voice::{self, Said};
use nsh_core::element::desktop::{register_global_shortcut, unregister_global_shortcut};
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use tiro_engine::manifest;
use tiro_engine::types::{VoiceInstallState, VoicePart, VoicePhase, VoiceState};
use tiro_engine::wire::{Event, BANDS};

/// Levels under this stay at rest (room noise).
const GATE: f32 = 0.18;
/// How much of each new 20 ms reading goes into a bar's target, rising and falling: a
/// low-pass that takes out the microphone's flicker before the bars' spring animates it.
const RISE: f32 = 0.35;
const FALL: f32 = 0.18;
/// How much each bar takes of the voice's overall level, the rest from its own band: little,
/// so neighbours differ instead of drawing one oval.
const SHARED: f32 = 0.2;
/// Widens the differences between bands (a band at half the loudest shows at about a third).
const CONTRAST: f32 = 1.6;
/// Height of each bar from the centre outward: the middle leads, the sides follow.
const SHAPE: [f32; 4] = [1.0, 0.86, 0.7, 0.55];
/// Which band each bar shows, left to right. The bands a voice fills most (287-486 Hz, then
/// 169-287 and 486-823 Hz) sit in the middle and the weaker ones outward, alternating sides,
/// so the bars grow from the centre without mirroring into an oval.
const LAYOUT: [usize; BANDS] = [5, 0, 1, 2, 3, 4, 6];

/// A shortcut held at least this long dictates while it is held; released sooner, it toggles.
const HOLD_MS: u64 = 400;
/// A band at or over this is a voice (about -40 dBFS in the band), for the stop by silence.
const VOICE: f32 = 0.4;

/// A part being downloaded: bytes done of the total.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Download {
    pub part: VoicePart,
    pub done: u64,
    pub total: u64,
}

/// The signals the windows read. `Copy`: every closure takes its own.
#[derive(Clone, Copy)]
pub struct Store {
    pub settings: Signal<Settings>,
    pub phase: Signal<Phase>,
    pub engine_state: Signal<Option<VoiceState>>,
    pub sandbox: Signal<bool>,
    pub bands: Signal<[f32; BANDS]>,
    /// What the widget shows of the text heard, settled and still changing: empty unless a
    /// dictation runs and the settings want it shown.
    pub live: Signal<(String, String)>,
    /// The text in the review window, editable.
    pub review: Signal<String>,
    /// The review's other text: the one without the polish, or the polished one while the
    /// first is shown. `None` when the polish changed nothing, and after a dictated change.
    pub review_other: Signal<Option<String>>,
    /// What the review's button to the other text says: "Sin pulir", "Pulido".
    pub review_swap: Signal<&'static str>,
    /// A change to the text under review is being dictated or made.
    pub editing: Signal<bool>,
    /// A change dictated over the text under review, before and after, while the review shows
    /// where it fell; `None` once shown.
    pub change: Signal<Option<(String, String)>>,
    /// Whether a dictated change can be undone, or one undone made again.
    pub can_undo: Signal<bool>,
    pub can_redo: Signal<bool>,
    /// The history entry whose kept audio is being transcribed again.
    pub retrying: Signal<Option<u64>>,
    /// The key pressed after inserting the text under review.
    pub review_then: Signal<Option<Key>>,
    /// A short message under the bars (a failure), cleared after a while.
    pub notice: Signal<Option<String>>,
    /// Where the last text went, said in the pill with a check for a moment after it.
    pub done: Signal<Option<&'static str>>,
    /// The sandbox's last result.
    pub sandbox_text: Signal<String>,
    pub dashboard: Signal<bool>,
    pub history: Signal<Vec<Dictation>>,
    pub query: Signal<String>,
    pub speech_installed: Signal<bool>,
    pub polish_installed: Signal<bool>,
    pub quality_installed: Signal<bool>,
    /// The dedicated GPU's name; without one the quality level is never offered.
    pub gpu: Signal<Option<crate::engine::Gpu>>,
    pub download: Signal<Option<Download>>,
    pub download_error: Signal<Option<String>>,
    /// Whether the system took the shortcut: `None` until it answers.
    pub shortcut_ok: Signal<Option<bool>>,
    pub launch_at_login: Signal<bool>,
    pub devices: Signal<Vec<String>>,
    /// Where the text will go: the target window's title, for the review to show.
    pub target_name: Signal<Option<String>>,
    /// The first run's step; the first run shows until the settings say it was finished.
    pub setup: Signal<Step>,
    /// The first run's downloads were paused by the owner.
    pub paused: Signal<bool>,
    /// How far a download that was stopped had got, shown until it moves again.
    pub kept: Signal<Option<Download>>,
    /// How fast the part coming down comes, in bytes a second; 0 until it is known.
    pub rate: Signal<f64>,
    /// The microphone test heard a voice, or could not listen.
    pub heard: Signal<bool>,
    pub mic_failed: Signal<bool>,
    /// The first run's last step is in sight: the shortcut dictates into its box.
    pub trying: Signal<bool>,
    /// The bytes free on the disk the models go to, where the system tells.
    pub free: Signal<Option<u64>>,
    /// Where the update of Tiro itself stands.
    pub update: Signal<crate::update::Update>,
    /// Tiro was just updated, from this version (empty when the Tiro before did not say):
    /// the dashboard tells so until the owner closes it.
    pub updated: Signal<Option<String>>,
    /// What changed in each version, as `tiro-engine --update` keeps it.
    pub releases: Signal<Vec<tiro_engine::notes::Release>>,
    /// The notice of a newer version is in sight.
    pub prompt: Signal<bool>,
    /// The restart into a newer version is under way: Tiro is closing.
    pub installing: Signal<bool>,
    /// Escape was pressed once while dictating: the widget asks whether to drop it.
    pub asking: Signal<bool>,
    /// A dictation was just dropped: the widget says so, with a button that takes it back.
    pub dropped: Signal<bool>,
}

/// The download going on: its process, to end it, and whether it was ended on purpose.
struct Installer {
    part: VoicePart,
    child: Arc<Mutex<Child>>,
    stopped: Arc<AtomicBool>,
}

/// A change dictated over the text under review.
struct Edit {
    /// The text it changes.
    base: String,
    /// The request the model was sent, once what was dictated is known.
    request: Option<u64>,
}

/// What is not a signal: the engine, the session and the history.
pub struct Core {
    pub store: Store,
    engine: RefCell<Engine>,
    session: RefCell<Session>,
    history: RefCell<History>,
    target: Cell<Option<Target>>,
    started_at: Cell<u64>,
    /// The history entry the review shows.
    reviewing: Cell<Option<u64>>,
    /// The changes dictated over the text under review, to undo and redo.
    changes: RefCell<Changes>,
    /// The keys held for the dictation or the review going on ([`sync_phase`]).
    registered: RefCell<Vec<&'static str>>,
    /// The shortcuts registered from the settings: to dictate, to dictate raw, to paste again.
    shortcuts: RefCell<Vec<String>>,
    /// The shortcut that started the dictation is still held.
    holding: Cell<bool>,
    /// A voice was heard in this dictation, and when it was last heard.
    spoke: Cell<bool>,
    last_voice: Cell<u64>,
    /// The settings of the dictation going on: the owner's, as they are for the app the
    /// text goes to ([`Settings::for_app`]).
    active: RefCell<Settings>,
    edit: RefCell<Option<Edit>>,
    edit_seq: Cell<u64>,
    /// The text as the review first showed it, to learn from what the owner changes.
    shown: RefCell<String>,
    /// The app root's owner: work started from a window that closes with it (the review's
    /// Insert) runs under it, or it would be cancelled with the window.
    root: Owner,
    installer: RefCell<Option<Installer>>,
    /// The first run's downloads follow one another: when a part is done the next one starts.
    chain: Cell<bool>,
    /// When the part coming down was first seen to move, and its bytes then: the rate's start.
    pace: Cell<Option<(u64, u64)>>,
    /// The microphone test going on, by its number.
    meter: RefCell<Option<(u64, Child)>>,
    meter_seq: Cell<u64>,
    /// The watch for a newer Tiro.
    pub(crate) watch: crate::update::Watch,
    /// The lines the widget shows while a long polish runs, in the order they come.
    pub(crate) deck: RefCell<crate::ui::phrases::Deck>,
    /// Caps Lock's taps and holds ([`crate::caps`]).
    caps: RefCell<Caps>,
    /// The dictation going on was dropped: its text is still made, to be taken back.
    dropping: Cell<bool>,
    /// The text of the dropped dictation, kept while it can still be taken back.
    dropped: RefCell<Option<Outcome>>,
    /// Counts the drops, so the wait of one is not taken for another's.
    drop_seq: Cell<u64>,
}

pub type App = Rc<Core>;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn launch(s: &Settings) -> Launch {
    Launch {
        exe: paths::engine_exe(),
        home: paths::home(),
        runtime: paths::runtime(),
        device: s.device.clone(),
        keep_warm_min: s.keep_warm_min,
        polish_keep_warm_min: s.polish_keep_warm_min,
        best: s.best_quality,
        env: Vec::new(),
    }
}

/// Makes the app's state and starts reading the engine.
pub fn start() -> App {
    let home = paths::home();
    let settings = Settings::load(&home.join("settings.json"));
    crate::lang::set(settings.lang);
    let history = History::open(&home.join("history.jsonl"));
    let (engine, rx) = Engine::new(launch(&settings));
    let active = settings.clone();
    let store = Store {
        settings: signal(settings),
        phase: signal(Phase::Idle),
        engine_state: signal(None),
        sandbox: signal(false),
        bands: signal([0.0; BANDS]),
        live: signal((String::new(), String::new())),
        review: signal(String::new()),
        review_other: signal(None),
        review_swap: signal("Sin pulir"),
        editing: signal(false),
        change: signal(None),
        can_undo: signal(false),
        can_redo: signal(false),
        retrying: signal(None),
        review_then: signal(None),
        notice: signal(None),
        done: signal(None),
        sandbox_text: signal(String::new()),
        dashboard: signal(false),
        history: signal(history.search("", 200)),
        query: signal(String::new()),
        speech_installed: signal(false),
        polish_installed: signal(false),
        quality_installed: signal(false),
        gpu: signal(None),
        download: signal(None),
        download_error: signal(None),
        shortcut_ok: signal(None),
        launch_at_login: signal(false),
        devices: signal(Vec::new()),
        target_name: signal(None),
        setup: signal(Step::Language),
        paused: signal(false),
        kept: signal(None),
        rate: signal(0.0),
        heard: signal(false),
        mic_failed: signal(false),
        trying: signal(false),
        free: signal(None),
        update: signal(crate::update::Update::Unknown),
        updated: signal(None),
        releases: signal(Vec::new()),
        prompt: signal(false),
        installing: signal(false),
        asking: signal(false),
        dropped: signal(false),
    };
    let app = Rc::new(Core {
        store,
        engine: RefCell::new(engine),
        session: RefCell::new(Session::default()),
        history: RefCell::new(history),
        target: Cell::new(None),
        started_at: Cell::new(0),
        reviewing: Cell::new(None),
        changes: RefCell::new(Changes::default()),
        registered: RefCell::new(Vec::new()),
        shortcuts: RefCell::new(Vec::new()),
        holding: Cell::new(false),
        spoke: Cell::new(false),
        last_voice: Cell::new(0),
        active: RefCell::new(active),
        edit: RefCell::new(None),
        edit_seq: Cell::new(0),
        shown: RefCell::new(String::new()),
        root: Owner::current(),
        installer: RefCell::new(None),
        chain: Cell::new(false),
        pace: Cell::new(None),
        meter: RefCell::new(None),
        meter_seq: Cell::new(0),
        watch: Default::default(),
        deck: Default::default(),
        caps: Default::default(),
        dropping: Cell::new(false),
        dropped: RefCell::new(None),
        drop_seq: Cell::new(0),
    });
    check_models(&app);
    prune(&app);
    read_engine(app.clone(), Arc::new(Mutex::new(rx)));
    let a = app.clone();
    later(&app, PREPARE_AFTER, move || prepare(&a));
    app
}

/// How long after Tiro opens the models are loaded ([`Settings::prepare_on_open`]): past the
/// busy moment of a sign-in, before most first dictations.
const PREPARE_AFTER: std::time::Duration = std::time::Duration::from_secs(20);

/// Loads the models ahead of the first dictation, the polish one too when the owner's text is
/// polished: the engine starts, loads them and keeps them for its keep-warm times.
pub fn prepare(app: &App) {
    let s = &app.store;
    let (on, done, polish) = s.settings.with_untracked(|st| (st.prepare_on_open, st.first_run_done, st.polish));
    if !on || !done || !s.speech_installed.get_untracked() || app.session.borrow().phase != Phase::Idle {
        return;
    }
    let polish = polish != Polish::Off && s.polish_installed.get_untracked();
    let _ = app.engine.borrow_mut().send(&tiro_engine::wire::Command::Prepare { project: None, polish });
}

/// The look as NSH names it.
fn appearance(look: Look) -> Appearance {
    match look {
        Look::System => Appearance::System,
        Look::Light => Appearance::Light,
        Look::Dark => Appearance::Dark,
    }
}

/// The look the settings ask for, for the app to start in it (`main.rs`).
pub fn saved_appearance() -> Appearance {
    appearance(Settings::load(&paths::home().join("settings.json")).look)
}

/// Shows the app light or dark from now on.
fn wear(look: Look) {
    set_color_scheme(appearance(look));
}

/// Drops the dictations older than the settings' days, and their kept audio.
fn prune(app: &App) {
    let days = app.store.settings.with_untracked(|s| s.keep_days) as u64;
    if days == 0 {
        return;
    }
    let gone = app.history.borrow_mut().prune(now_ms().saturating_sub(days * 86_400_000));
    if !gone.is_empty() {
        for id in gone {
            let _ = std::fs::remove_file(paths::audio(id));
        }
        refresh_history(app);
    }
}

/// Reads the engine's messages in batches, off the engine thread, and handles them on it.
fn read_engine(app: App, rx: Arc<Mutex<Receiver<Msg>>>) {
    spawn(async move {
        loop {
            let rx = rx.clone();
            let batch = blocking(move || {
                let rx = rx.lock().unwrap_or_else(|e| e.into_inner());
                let Ok(first) = rx.recv() else {
                    return None;
                };
                let mut out = vec![first];
                out.extend(rx.try_iter());
                Some(out)
            })
            .await;
            let Ok(Some(batch)) = batch else { return };
            for msg in batch {
                handle(&app, msg);
            }
        }
    });
}

/// Which model parts are on disk.
pub fn check_models(app: &App) {
    let home = paths::home();
    let installed = |part| {
        manifest::files(part)
            .iter()
            .all(|f| manifest::models_dir(&home).join(f.name).is_file())
    };
    app.store.speech_installed.set(installed(VoicePart::Speech));
    app.store.polish_installed.set(installed(VoicePart::Polish));
    app.store.quality_installed.set(installed(VoicePart::Quality));
}

/// Whether this computer has a dedicated GPU or an Apple chip, asked of the engine.
pub fn ask_gpu(app: &App) {
    let gpu = app.store.gpu;
    let launch = launch(&app.store.settings.get_untracked());
    spawn(async move {
        gpu.set(blocking(move || crate::engine::dedicated_gpu(&launch)).await.ok().flatten());
    });
}

/// How much room the disk the models go to has.
pub fn check_space(app: &App) {
    app.store.free.set(paths::free_bytes(&manifest::models_dir(&paths::home())));
}

/// Whether `part` is on disk, as the last look found it.
pub fn installed(s: &Store, part: VoicePart) -> bool {
    match part {
        VoicePart::Speech => s.speech_installed.get(),
        VoicePart::Polish => s.polish_installed.get(),
        VoicePart::Quality => s.quality_installed.get(),
    }
}

/// Whether the quality level is offered here: only with a dedicated GPU that holds it, or
/// on a Mac with memory enough.
pub fn offers_quality(s: &Store) -> bool {
    s.gpu.with(|g| g.as_ref().is_some_and(|g| g.holds_quality()))
}

/// Whether this is a Mac with an Apple chip, which runs the models on the computer's own
/// memory: it is spoken to of its chip and its memory, not of a graphics card.
pub fn on_apple_chip(s: &Store) -> bool {
    s.gpu.with(|g| g.as_ref().is_some_and(|g| g.shared))
}

/// The parts the owner's choices need ([`setup::parts`]).
pub fn plan(s: &Store) -> Vec<VoicePart> {
    let (polish, best) = s.settings.with(|st| (st.polish, st.best_quality));
    setup::parts(polish, best, offers_quality(s))
}

/// Downloads what the choices need and is not on disk, one part after another. A part
/// coming down that they no longer need is stopped; what came of it waits on disk.
pub fn download_plan(app: &App) {
    let s = &app.store;
    let plan = untracked(|| plan(s));
    if app.installer.borrow().as_ref().is_some_and(|i| !plan.contains(&i.part)) {
        stop_download(app);
    }
    s.paused.set(false);
    s.download_error.set(None);
    app.chain.set(true);
    check_models(app);
    if app.installer.borrow().is_some() {
        return;
    }
    match plan.into_iter().find(|p| untracked(|| !installed(s, *p))) {
        Some(next) => download(app, next),
        None => app.chain.set(false),
    }
}

/// Stops the downloads until [`download_plan`] is asked again; they go on from where they were.
pub fn pause(app: &App) {
    app.chain.set(false);
    let kept = app.store.download.get_untracked().filter(|d| d.total > 0);
    stop_download(app);
    app.store.kept.set(kept);
    app.store.paused.set(true);
}

fn stop_download(app: &App) {
    if let Some(installer) = app.installer.borrow_mut().take() {
        installer.stopped.store(true, Ordering::SeqCst);
        // Ending the process cancels the download; its `.part` file is resumed by the next.
        let _ = installer.child.lock().unwrap_or_else(|e| e.into_inner()).kill();
    }
    app.store.download.set(None);
    app.store.rate.set(0.0);
}

/// Starts or stops the first run's microphone test: the engine listens with no model
/// (`--meter`) and the bars show what it hears. Starting it again listens to the microphone
/// the settings name now.
pub fn meter(app: &App, on: bool) {
    let s = &app.store;
    if let Some((_, mut child)) = app.meter.borrow_mut().take() {
        // It ends when its input closes; one that does not is ended.
        drop(child.stdin.take());
        let _ = child.kill();
        let _ = child.wait();
    }
    s.heard.set(false);
    s.mic_failed.set(false);
    if s.phase.get_untracked() == Phase::Idle {
        s.bands.set([0.0; BANDS]);
    }
    if !on {
        return;
    }
    let id = app.meter_seq.get() + 1;
    app.meter_seq.set(id);
    let mut cmd = std::process::Command::new(paths::engine_exe());
    cmd.arg("--meter");
    if let Some(device) = s.settings.with_untracked(|st| st.device.clone()) {
        cmd.arg("--device").arg(device);
    }
    let Ok(mut child) = crate::engine::spawn_quiet(&mut cmd, &paths::home()) else {
        return s.mic_failed.set(true);
    };
    let (out, tx) = (child.stdout.take(), app.engine.borrow().sender());
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in out.into_iter().flat_map(|out| std::io::BufReader::new(out).lines().map_while(Result::ok)) {
            if let Ok(Event::Bands { bands }) = serde_json::from_str(&line) {
                if tx.send(Msg::Meter(id, bands)).is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(Msg::MeterEnded(id));
    });
    *app.meter.borrow_mut() = Some((id, child));
}

/// The first run is over: the dashboard takes its place.
pub fn finish_setup(app: &App) {
    change_settings(app, |s| s.first_run_done = true);
}

/// Shows the first run again, from its first step.
pub fn repeat_setup(app: &App) {
    app.store.setup.set(Step::Language);
    change_settings(app, |s| s.first_run_done = false);
}

/// The shortcut: start, or stop.
pub fn toggle(app: &App, sandbox: bool) {
    dictate(app, sandbox, false)
}

/// Starts a dictation, or stops the one going on. `raw` starts it without the polish.
fn dictate(app: &App, sandbox: bool, raw: bool) {
    let s = &app.store;
    let phase = app.session.borrow().phase;
    let editing = app.edit.borrow().is_some();
    if phase == Phase::Review {
        // The shortcut over a text under review dictates a change to it.
        if !editing {
            start_edit(app);
        }
        return;
    }
    if phase == Phase::Idle && !s.speech_installed.get_untracked() {
        s.dashboard.set(true);
        flash(app, tr("Faltan los modelos de voz: descárgalos en Tiro."));
        return;
    }
    // A change dictated over a text keeps that text's target and settings.
    if phase == Phase::Idle && !editing {
        if !sandbox {
            let target = insert::remember();
            app.target.set(target);
            s.target_name.set(target.and_then(insert::describe));
        }
        let mut st = s.settings.with_untracked(|st| for_target(st, app.target.get().filter(|_| !sandbox)));
        if raw {
            st.polish = Polish::Off;
        }
        let title = s.target_name.get_untracked().filter(|_| !sandbox);
        app.session.borrow_mut().terms = voice::terms(&st.dictionary, title.as_deref());
        *app.active.borrow_mut() = st;
    }
    let (polish, sounds, mute) = {
        let st = app.active.borrow();
        (st.polish, st.sounds, st.mute)
    };
    let polish = if s.polish_installed.get_untracked() && !editing {
        polish
    } else {
        Polish::Off
    };
    let command = app.session.borrow_mut().toggle(polish, sandbox);
    let Some(command) = command else { return };
    if matches!(command, tiro_engine::wire::Command::Start { .. }) {
        // A new dictation: the one dropped before can no longer be taken back.
        settle_drop(app);
        app.started_at.set(now_ms());
        app.spoke.set(false);
        s.notice.set(None);
        s.done.set(None);
        s.sandbox.set(sandbox);
        s.engine_state.set(None);
        // Muted speakers would not play the tone.
        if mute && !sandbox {
            sound::mute();
        } else if sounds {
            sound::play(Cue::Start);
        }
    }
    if app.engine.borrow_mut().send(&command).is_err() {
        app.session.borrow_mut().cancel();
        flash(app, tr("No se pudo iniciar el motor de voz (tiro-engine)."));
    }
    sync_phase(app);
}

/// Escape: drops the dictation and keeps what was heard in the history.
pub fn cancel(app: &App) {
    let cancelled = app.session.borrow_mut().cancel();
    if let Some((command, partial)) = cancelled {
        let _ = app.engine.borrow_mut().send(&command);
        if !partial.is_empty() && !app.store.sandbox.get_untracked() {
            save(app, partial, None, true);
        }
    }
    sync_phase(app);
}

fn handle(app: &App, msg: Msg) {
    let s = &app.store;
    match &msg {
        Msg::Event(Event::Bands { bands }) => {
            if s.phase.get_untracked() == Phase::Recording {
                s.bands.update(|shown| smooth(shown, bands));
                stop_on_silence(app, bands);
            }
            return;
        }
        Msg::Event(Event::Level { .. }) => return,
        Msg::Caps { down, shift } => return on_caps(app, *down, *shift),
        Msg::Meter(id, bands) => {
            let ours = app.meter.borrow().as_ref().is_some_and(|(m, _)| m == id);
            if ours && s.phase.get_untracked() == Phase::Idle {
                s.bands.update(|shown| smooth(shown, bands));
                if !s.heard.get_untracked() && bands.iter().any(|b| *b >= VOICE) {
                    s.heard.set(true);
                }
            }
            return;
        }
        Msg::MeterEnded(id) => {
            let ours = app.meter.borrow().as_ref().is_some_and(|(m, _)| m == id);
            if ours {
                app.meter.borrow_mut().take();
                s.mic_failed.set(true);
                s.bands.set([0.0; BANDS]);
            }
            return;
        }
        Msg::Event(Event::Polished { request, text }) => {
            let ours = app.edit.borrow().as_ref().is_some_and(|e| e.request == Some(*request));
            if ours {
                match text {
                    Some(text) => apply_edit(app, text.clone()),
                    None => end_edit(app, Some(tr("Ese cambio no se pudo aplicar."))),
                }
            }
            return;
        }
        Msg::Event(event @ Event::Update { .. }) => return crate::update::on_event(app, event),
        Msg::Event(Event::Install {
            part,
            state,
            done,
            total,
        }) => {
            // The last words of a download that was stopped are not news.
            if app.installer.borrow().as_ref().is_none_or(|i| i.part != *part) {
                return;
            }
            match state {
                VoiceInstallState::Installed => {
                    app.installer.borrow_mut().take();
                    s.download.set(None);
                    s.kept.set(None);
                    check_models(app);
                    check_space(app);
                    // The engine loads the quality level's models as it starts.
                    if *part == VoicePart::Quality && app.session.borrow().phase == Phase::Idle {
                        app.engine.borrow_mut().shutdown();
                    }
                    if app.chain.get() {
                        download_plan(app);
                    }
                }
                VoiceInstallState::Failed | VoiceInstallState::Cancelled => {
                    app.installer.borrow_mut().take();
                    app.chain.set(false);
                    s.kept.set(s.download.get_untracked().filter(|d| d.total > 0));
                    s.download.set(None);
                    s.download_error
                        .set(Some(tr("La descarga no terminó; vuelve a intentarlo.").into()));
                }
                _ => {
                    // The rate since the part was first seen to move: a part resumed starts
                    // with the bytes it had.
                    let now = now_ms();
                    match app.pace.get() {
                        Some((since, from)) if now > since + 1_000 && *done > from => {
                            s.rate.set((*done - from) as f64 * 1_000.0 / (now - since) as f64);
                        }
                        None if *total > 0 => app.pace.set(Some((now, *done))),
                        _ => {}
                    }
                    if *total > 0 {
                        s.kept.set(None);
                    }
                    s.download.set(Some(Download {
                        part: *part,
                        done: *done,
                        total: *total,
                    }));
                }
            }
            return;
        }
        _ => {}
    }
    if !app.engine.borrow().is_current(&msg) {
        return;
    }
    // The model that was making a change is gone with the engine.
    if matches!(msg, Msg::Exited(_)) && app.edit.borrow().as_ref().is_some_and(|e| e.request.is_some()) {
        end_edit(app, Some(tr("El motor de voz se detuvo.")));
    }
    let outcome = app.session.borrow_mut().on(&msg);
    let said_stop = {
        let session = app.session.borrow();
        s.engine_state.set(session.state);
        matches!(&msg, Msg::Event(Event::Text { phase: VoicePhase::Live, .. }))
            && session.phase == Phase::Recording
            && app.active.borrow().voice_keys
            && voice::ends_dictation(&session.live())
    };
    if let Some(outcome) = outcome {
        if app.dropping.get() {
            keep_dropped(app, outcome);
        } else {
            finish(app, outcome);
        }
    }
    if said_stop {
        // "Fin del dictado": the shortcut's second press, said.
        return dictate(app, s.sandbox.get_untracked(), false);
    }
    sync_phase(app);
}

/// The bars' targets from the bands heard: gated, each bar its own band ([`LAYOUT`]), the
/// differences between them widened, the middle favoured, then low-passed. The windows animate toward them
/// ([`crate::ui::bars`]).
pub fn smooth(shown: &mut [f32; BANDS], heard: &[f32; BANDS]) {
    let g = |h: f32| ((h - GATE) / (1.0 - GATE)).clamp(0.0, 1.0);
    let b: Vec<f32> = heard.iter().map(|&h| g(h)).collect();
    let level = b.iter().copied().fold(0.0, f32::max);
    let centre = BANDS / 2;
    for (i, s) in shown.iter_mut().enumerate() {
        let d = i.abs_diff(centre).min(3);
        let own = if level > 0.0 {
            level * (b[LAYOUT[i]] / level).powf(CONTRAST)
        } else {
            0.0
        };
        let target = SHAPE[d] * (SHARED * level + (1.0 - SHARED) * own);
        let k = if target > *s { RISE } else { FALL };
        *s += (target - *s) * k;
        if *s < 0.005 {
            *s = 0.0;
        }
    }
}

/// Ends the dictation when the owner has been silent for the settings' seconds after
/// speaking: the second press of the shortcut, not needed. Not while the shortcut is held.
fn stop_on_silence(app: &App, heard: &[f32; BANDS]) {
    let after = app.store.settings.with_untracked(|s| s.auto_stop_s) as u64 * 1000;
    if after == 0 || app.holding.get() {
        return;
    }
    let now = now_ms();
    if heard.iter().any(|h| *h >= VOICE) {
        app.spoke.set(true);
        app.last_voice.set(now);
    } else if app.spoke.get() && now.saturating_sub(app.last_voice.get()) >= after {
        app.spoke.set(false);
        dictate(app, app.store.sandbox.get_untracked(), false);
    }
}

/// The shortcut during the review: the next dictation is a change to the text shown ("hazlo
/// más corto", "cambia martes por jueves"). The review stays open meanwhile.
pub fn start_edit(app: &App) {
    let s = &app.store;
    if locked(app) || app.session.borrow().phase != Phase::Review {
        return;
    }
    *app.edit.borrow_mut() = Some(Edit { base: s.review.get_untracked(), request: None });
    s.editing.set(true);
    app.session.borrow_mut().reviewed();
    dictate(app, false, true);
    if app.session.borrow().phase != Phase::Recording {
        app.session.borrow_mut().open_review();
        end_edit(app, None);
        sync_phase(app);
    }
}

/// The change was dictated: a simple one is made here, any other by the polish model.
fn finish_edit(app: &App, outcome: Outcome) {
    let Some(base) = app.edit.borrow().as_ref().map(|e| e.base.clone()) else { return };
    let Outcome::Ready { heard, .. } = outcome else {
        app.session.borrow_mut().open_review();
        return end_edit(app, Some(tr("No se oyó el cambio.")));
    };
    let heard = voice::without_stop(&heard);
    if let Some(text) = voice::edit(&base, &heard) {
        return apply_edit(app, text);
    }
    if !app.store.polish_installed.get_untracked() {
        return end_edit(app, Some(tr("Ese cambio necesita el modelo de pulido (Modelos).")));
    }
    let request = app.edit_seq.get() + 1;
    app.edit_seq.set(request);
    if let Some(edit) = app.edit.borrow_mut().as_mut() {
        edit.request = Some(request);
    }
    let command = tiro_engine::wire::Command::Polish {
        request,
        text: base,
        project: None,
        typed: false,
        instruction: Some(heard),
    };
    if app.engine.borrow_mut().send(&command).is_err() {
        end_edit(app, Some(tr("No se pudo iniciar el motor de voz (tiro-engine).")));
    }
}

/// Shows the changed text, and where it changed; the one before stays a press away (undo).
fn apply_edit(app: &App, text: String) {
    let s = &app.store;
    let base = app.edit.borrow().as_ref().map(|e| e.base.clone());
    if let Some(base) = base {
        app.changes.borrow_mut().made(base.clone());
        // The polish's other text no longer matches the one shown: undo takes its place.
        s.review_other.set(None);
        // What the owner types after this is compared with the changed text.
        app.shown.borrow_mut().clone_from(&text);
        s.change.set(Some((base, text.clone())));
        s.review.set(text);
    }
    end_edit(app, None);
    changed(app);
}

/// Steps back to the text before the last dictated change (`back`), or forward to the one
/// undone last.
pub fn step_change(app: &App, back: bool) {
    if locked(app) || app.store.phase.get_untracked() != Phase::Review {
        return;
    }
    let s = &app.store;
    let shown = s.review.get_untracked();
    let next = {
        let mut changes = app.changes.borrow_mut();
        if back { changes.undo(shown) } else { changes.redo(shown) }
    };
    if let Some(text) = next {
        app.shown.borrow_mut().clone_from(&text);
        s.review.set(text);
        changed(app);
    }
}

/// The undo and redo arrows, and their keys, follow the changes.
fn changed(app: &App) {
    let (back, ahead) = {
        let c = app.changes.borrow();
        (c.can_undo(), c.can_redo())
    };
    app.store.can_undo.set(back);
    app.store.can_redo.set(ahead);
    sync_phase(app);
}

/// A change is being dictated, made or shown: the review takes no other order meanwhile.
pub fn locked(app: &App) -> bool {
    app.edit.borrow().is_some() || app.store.change.with_untracked(|c| c.is_some())
}

fn end_edit(app: &App, notice: Option<&str>) {
    app.edit.borrow_mut().take();
    app.store.editing.set(false);
    if let Some(notice) = notice {
        flash(app, notice);
    }
}

/// Puts `text` in the review: what will be inserted, its other form and the key after it.
fn show(app: &App, id: Option<u64>, text: String, other: Option<String>, then: Option<Key>) {
    let s = &app.store;
    app.reviewing.set(id);
    app.shown.borrow_mut().clone_from(&text);
    s.review.set(text);
    s.review_other.set(other);
    s.review_swap.set("Sin pulir");
    s.review_then.set(then);
    s.change.set(None);
    app.changes.borrow_mut().clear();
    changed(app);
}

/// `st` as it is for the app `target` is: its program and its window's class say whether it
/// is a terminal Tiro knows, and its line of the settings what differs in it.
fn for_target(st: &Settings, target: Option<Target>) -> Settings {
    st.for_app(target.and_then(insert::exe_name).as_deref(), target.and_then(insert::class_name).as_deref())
}

/// Says where the text ended up: in the pill when it went where it should, under it when
/// the owner has something to do.
fn tell(app: &App, done: Inserted) {
    match done {
        Inserted::Pasted => finished(app, tr("Pegado y copiado")),
        Inserted::Copied if !insert::can_paste() => {
            flash(app, tr("Copiado. Para pegarlo solo, da a Tiro el permiso de Accesibilidad."))
        }
        Inserted::Copied => finished(app, tr("Copiado · pégalo")),
        Inserted::Blocked => flash(
            app,
            tr("Copiado: esa ventana se abrió como administrador y Tiro no puede escribir en ella. Pégalo tú."),
        ),
        Inserted::Failed => flash(app, tr("No se pudo copiar el texto.")),
    }
}

/// The shortcut that changes by voice the text selected in the app in front: the selection
/// opens in the review and the dictation that follows is the change; Insert writes the
/// result over the selection.
pub fn edit_selection(app: &App) {
    if app.session.borrow().phase != Phase::Idle {
        return;
    }
    let target = insert::remember();
    // The selection is taken with Ctrl+C, which in a terminal interrupts what runs there.
    if app.store.settings.with_untracked(|st| for_target(st, target)).terminal {
        return flash(app, tr("En una terminal no se puede cambiar la selección por voz."));
    }
    let a = app.clone();
    app.root.run(move || spawn(async move {
        let selected = blocking(move || insert::selection(target)).await.ok().flatten();
        let Some(text) = selected else {
            return flash(&a, tr("Selecciona primero el texto que quieres cambiar."));
        };
        if a.session.borrow().phase != Phase::Idle {
            return;
        }
        let s = &a.store;
        a.target.set(target);
        s.target_name.set(target.and_then(insert::describe));
        *a.active.borrow_mut() = s.settings.with_untracked(|st| for_target(st, target));
        show(&a, None, text, None, None);
        a.session.borrow_mut().open_review();
        sync_phase(&a);
        start_edit(&a);
    }));
}

/// Moves the audio the engine kept of a dictation whose text could not be made beside the
/// history, under the entry `id`, to be transcribed again from there.
fn keep_audio(app: &App, id: u64) {
    let to = paths::audio(id);
    let moved = to.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
        && std::fs::rename(paths::pending_audio(), &to).is_ok();
    if moved {
        let _ = app.history.borrow_mut().update(id, |d| d.audio = true);
        refresh_history(app);
    }
}

/// Transcribes again the audio kept of the entry `id`: its text goes to the history.
pub fn retry(app: &App, id: u64) {
    if app.store.retrying.get_untracked().is_some() {
        return;
    }
    app.store.retrying.set(Some(id));
    let a = app.clone();
    app.root.run(move || spawn(async move {
        let text = blocking(move || {
            let mut cmd = std::process::Command::new(paths::engine_exe());
            cmd.arg("--home").arg(paths::home()).arg("--runtime").arg(paths::runtime());
            cmd.arg("--transcribe").arg(paths::audio(id));
            crate::engine::run_piped(&mut cmd, &paths::home(), "", std::time::Duration::from_secs(300))
        })
        .await
        .ok()
        .flatten();
        a.store.retrying.set(None);
        match text {
            Some(text) => {
                let dictionary = a.store.settings.with_untracked(|s| s.dictionary.clone());
                let _ = a.history.borrow_mut().update(id, |d| {
                    d.heard = voice::replace(&text, &dictionary);
                    d.cancelled = false;
                    d.audio = false;
                });
                let _ = std::fs::remove_file(paths::audio(id));
                flash(&a, tr("Texto recuperado: está en el historial."));
            }
            None => flash(&a, tr("No se pudo transcribir el audio guardado.")),
        }
        refresh_history(&a);
    }));
}

/// A word the owner put right in the review is offered for the dictionary.
fn learn(app: &App, used: &str) {
    let found = voice::correction(&app.shown.borrow(), used);
    if let Some(pair) = found {
        change_settings(app, |st| {
            if !st.suggestions.contains(&pair) {
                st.suggestions.push(pair);
                if st.suggestions.len() > 8 {
                    st.suggestions.remove(0);
                }
            }
        });
    }
}

/// Takes a suggestion off the list, into the dictionary when `add`.
pub fn settle_suggestion(app: &App, pair: &(String, String), add: bool) {
    change_settings(app, |st| {
        st.suggestions.retain(|p| p != pair);
        if add {
            st.dictionary = voice::teach(&st.dictionary, &pair.1, &pair.0);
        }
    });
}

fn finish(app: &App, outcome: Outcome) {
    if app.edit.borrow().is_some() {
        return finish_edit(app, outcome);
    }
    let s = &app.store;
    let sandbox = s.sandbox.get_untracked();
    match outcome {
        Outcome::Ready { heard, polished } => {
            let st = app.active.borrow().clone();
            match voice::said(&heard, polished.as_deref(), &st) {
                Said::Order(key) if sandbox => s.sandbox_text.set(format!("[{}]", key.name())),
                // Ctrl+Z, Ctrl+Y and Ctrl+A are other orders to what runs in a terminal.
                Said::Order(key) if st.terminal && matches!(key, Key::Undo | Key::Redo | Key::SelectAll) => {
                    save(app, heard, None, false);
                    app.session.borrow_mut().reviewed();
                    app.target.take();
                    flash(app, tr("Esa orden no se usa en una terminal."));
                }
                Said::Order(key) => {
                    save(app, heard, None, false);
                    app.session.borrow_mut().reviewed();
                    let target = app.target.take();
                    let a = app.clone();
                    app.root.run(move || spawn(async move {
                        let pressed = blocking(move || insert::press(target, key)).await.unwrap_or(false);
                        if pressed {
                            flash(&a, key.name());
                        } else {
                            flash(&a, tr("No se pudo pulsar la tecla: la aplicación ya no está al frente."));
                        }
                    }));
                }
                Said::Text { text, then, .. } if sandbox => s.sandbox_text.set(match then {
                    Some(key) => format!("{text} [{}]", key.name()),
                    None => text,
                }),
                Said::Text { text, raw, then } => {
                    let id = save(app, heard, polished, false);
                    show(app, Some(id), text.clone(), raw, then.or(st.auto_submit.then_some(Key::Enter)));
                    let hook = st.hook.trim().to_string();
                    if hook.is_empty() {
                        if !st.confirm {
                            review(app, Review::Insert);
                        }
                        return;
                    }
                    // The owner's program has its say; the text waits in the review meanwhile.
                    let a = app.clone();
                    app.root.run(move || spawn(async move {
                        let input = text.clone();
                        let out = blocking(move || {
                            let mut cmd = std::process::Command::new(hook);
                            crate::engine::run_piped(&mut cmd, &paths::home(), &input, std::time::Duration::from_secs(5))
                        })
                        .await
                        .ok()
                        .flatten();
                        if a.reviewing.get() != Some(id) || a.store.review.with_untracked(|r| *r != text) {
                            return;
                        }
                        if let Some(out) = out {
                            a.shown.borrow_mut().clone_from(&out);
                            a.store.review.set(out);
                        }
                        if !st.confirm {
                            review(&a, Review::Insert);
                        }
                    }));
                }
            }
        }
        Outcome::Nothing => {
            if sandbox {
                s.sandbox_text.set(String::new());
            }
            flash(app, tr("No se oyó nada."));
        }
        Outcome::Failed { message, partial } => {
            // The engine kept the audio when it was the text that failed: nothing is lost.
            let kept = !sandbox && paths::pending_audio().is_file();
            if !sandbox && (kept || !partial.is_empty()) {
                let id = save(app, partial, None, true);
                if kept {
                    keep_audio(app, id);
                }
            }
            if sandbox {
                s.sandbox_text.set(message.clone());
            }
            if kept {
                flash(app, &trf("{} El audio está en el historial.", &[&message]));
            } else {
                flash(app, &message);
            }
        }
    }
}

fn save(app: &App, heard: String, polished: Option<String>, cancelled: bool) -> u64 {
    let mut history = app.history.borrow_mut();
    let id = history.next_id();
    let at = app.started_at.get();
    let _ = history.add(Dictation {
        id,
        at,
        duration_ms: now_ms().saturating_sub(at),
        heard,
        polished,
        used: None,
        inserted: false,
        cancelled,
        audio: false,
    });
    drop(history);
    prune(app);
    refresh_history(app);
    id
}

pub fn refresh_history(app: &App) {
    let q = app.store.query.get_untracked();
    let list = app.history.borrow().search(&q, 200);
    app.store.history.set(list);
}

/// A sender into the engine's channel, for what another process says (the look for a newer
/// Tiro).
pub(crate) fn sender(app: &App) -> std::sync::mpsc::Sender<Msg> {
    app.engine.borrow().sender()
}

/// Runs `f` after `delay`, whichever window asked: the timer is the app's.
pub(crate) fn later(app: &App, delay: std::time::Duration, f: impl FnOnce() + 'static) {
    app.root.run(move || {
        set_timeout(delay, f);
    });
}

/// Shows `text` in the pill, with a check, for two seconds.
fn finished(app: &App, text: &'static str) {
    let done = app.store.done;
    done.set(Some(text));
    set_timeout(std::time::Duration::from_millis(2000), move || {
        if done.get_untracked() == Some(text) {
            done.set(None);
        }
    });
}

/// Shows `text` under the bars for a few seconds.
pub(crate) fn flash(app: &App, text: &str) {
    let notice = app.store.notice;
    notice.set(Some(text.to_string()));
    let shown = text.to_string();
    set_timeout(std::time::Duration::from_millis(3500), move || {
        if notice.with_untracked(|n| n.as_deref() == Some(shown.as_str())) {
            notice.set(None);
        }
    });
}

/// Escape: while dictating, asks first whether to drop the dictation and drops it when
/// pressed again; a change dictated over a review it applies, as the shortcut does. During
/// the review it discards the text under review, unless a change to it is still being made
/// or shown.
fn escape(app: &App) {
    let s = &app.store;
    match s.phase.get_untracked() {
        Phase::Recording if app.edit.borrow().is_some() => toggle(app, false),
        Phase::Recording if s.asking.get_untracked() => drop_dictation(app),
        Phase::Recording => s.asking.set(true),
        Phase::Review if !locked(app) => review(app, Review::Discard),
        _ => {}
    }
}

/// The widget's ×: asks whether to drop the dictation, as Escape does.
pub fn ask_drop(app: &App) {
    if app.store.phase.get_untracked() == Phase::Recording {
        app.store.asking.set(true);
    }
}

/// The question's "keep dictating".
pub fn keep_dictating(app: &App) {
    app.store.asking.set(false);
}

/// How long the dropped dictation can be taken back.
const UNDO_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// Drops the dictation going on. Its text is still made, without a sound, and kept for a
/// few seconds in case the owner takes it back ([`undo_drop`]); then it goes to the history,
/// marked as cancelled. In the first run's box it is dropped at once.
pub fn drop_dictation(app: &App) {
    let s = &app.store;
    s.asking.set(false);
    if s.phase.get_untracked() != Phase::Recording {
        return;
    }
    if s.sandbox.get_untracked() {
        return cancel(app);
    }
    app.dropping.set(true);
    s.dropped.set(true);
    let seq = app.drop_seq.get() + 1;
    app.drop_seq.set(seq);
    let command = app.session.borrow_mut().toggle(Polish::Off, false);
    if let Some(command) = command {
        let _ = app.engine.borrow_mut().send(&command);
    }
    sync_phase(app);
    let a = app.clone();
    later(app, UNDO_FOR, move || {
        if a.drop_seq.get() == seq {
            settle_drop(&a);
        }
    });
}

/// The dropped dictation can no longer be taken back: its text, if made, goes to the
/// history; if not, it goes there once it is.
fn settle_drop(app: &App) {
    if app.store.dropped.get_untracked() {
        app.store.dropped.set(false);
    }
    let parked = app.dropped.borrow_mut().take();
    if let Some(outcome) = parked {
        forget(app, outcome);
    }
}

/// The text of a dropped dictation is made: kept while it can be taken back, to the history
/// after.
fn keep_dropped(app: &App, outcome: Outcome) {
    app.session.borrow_mut().reviewed();
    app.dropping.set(false);
    if app.store.dropped.get_untracked() && matches!(outcome, Outcome::Ready { .. }) {
        *app.dropped.borrow_mut() = Some(outcome);
    } else {
        forget(app, outcome);
    }
}

/// A dropped dictation's text goes to the history, marked as cancelled, and nowhere else.
fn forget(app: &App, outcome: Outcome) {
    app.target.take();
    match outcome {
        Outcome::Ready { heard, polished } => {
            save(app, heard, polished, true);
        }
        Outcome::Failed { partial, .. } if !partial.is_empty() => {
            save(app, partial, None, true);
        }
        _ => {}
    }
}

/// "Deshacer": the dropped dictation goes on as if it had been ended: its text is inserted,
/// or shown for review, as soon as it is made.
pub fn undo_drop(app: &App) {
    let s = &app.store;
    if !s.dropped.get_untracked() {
        return;
    }
    s.dropped.set(false);
    app.dropping.set(false);
    if let Some(outcome) = app.dropped.borrow_mut().take() {
        app.session.borrow_mut().open_review();
        finish(app, outcome);
    }
    sync_phase(app);
}

/// The overlay's stop button: as the shortcut.
pub fn stop(app: &App) {
    if app.store.phase.get_untracked() == Phase::Recording {
        toggle(app, false);
    }
}

/// The keys held while they are needed: Escape while recording (stop) and during the review
/// (discard); during the review Ctrl+Enter (Cmd+Enter) to insert, Ctrl+Shift+C to copy, and
/// Ctrl+Z and Ctrl+Shift+Z to undo and redo a dictated change while there is one. They are
/// global because the review window floats without taking the keyboard from the app the
/// text goes to.
const ESCAPE_KEYS: &str = "escape";
const INSERT_KEYS: &str = "mod+enter";
const COPY_KEYS: &str = "mod+shift+c";
const UNDO_KEYS: &str = "mod+z";
const REDO_KEYS: &str = "mod+shift+z";

/// What each held key does.
fn on_key(app: &App, keys: &str) {
    match keys {
        ESCAPE_KEYS => escape(app),
        INSERT_KEYS => review(app, Review::Insert),
        COPY_KEYS => review(app, Review::Copy),
        UNDO_KEYS => step_change(app, true),
        REDO_KEYS => step_change(app, false),
        _ => {}
    }
}

/// Copies the session's phase into the store, and holds the review's keys only while they
/// are needed.
fn sync_phase(app: &App) {
    let phase = app.session.borrow().phase;
    let s = &app.store;
    let was = s.phase.get_untracked();
    // The text heard, for the widget: kept while the dictation is finished, gone after.
    let live = if matches!(phase, Phase::Recording | Phase::Finishing) && s.settings.with_untracked(|x| x.live_text) {
        app.session.borrow().live_parts()
    } else {
        Default::default()
    };
    if s.live.with_untracked(|l| *l != live) {
        s.live.set(live);
    }
    if phase != Phase::Recording && s.asking.get_untracked() {
        s.asking.set(false);
    }
    if was != phase {
        s.phase.set(phase);
        if phase != Phase::Recording {
            s.bands.set([0.0; BANDS]);
        }
        if was == Phase::Recording {
            sound::unmute();
            if phase == Phase::Finishing && app.active.borrow().sounds && !app.dropping.get() {
                sound::play(Cue::Stop);
            }
        }
    }
    let mut wanted = Vec::new();
    if matches!(phase, Phase::Recording | Phase::Review) {
        wanted.push(ESCAPE_KEYS);
    }
    if phase == Phase::Review {
        wanted.extend([INSERT_KEYS, COPY_KEYS]);
        // Ctrl+Z is the app's in front unless there is a change to undo.
        if s.can_undo.get_untracked() {
            wanted.push(UNDO_KEYS);
        }
        if s.can_redo.get_untracked() {
            wanted.push(REDO_KEYS);
        }
    }
    let mut held = app.registered.borrow_mut();
    for keys in held.iter().filter(|k| !wanted.contains(k)) {
        unregister_global_shortcut(keys);
    }
    for keys in wanted.iter().filter(|k| !held.contains(k)) {
        let (a, keys) = (app.clone(), *keys);
        let _ = register_global_shortcut(keys, move || on_key(&a, keys));
    }
    *held = wanted;
}

/// The review's button to its other text: the one without the polish; and back.
pub fn swap_raw(app: &App) {
    let s = &app.store;
    if locked(app) {
        return;
    }
    if let Some(other) = s.review_other.get_untracked() {
        s.review_other.set(Some(s.review.get_untracked()));
        app.shown.borrow_mut().clone_from(&other);
        s.review.set(other);
        s.review_swap.update(|label| *label = if *label == "Sin pulir" { "Pulido" } else { "Sin pulir" });
    }
}

/// Pastes the last dictation again, where the owner is now: for when it went to the wrong
/// place, or nowhere.
pub fn paste_last(app: &App) {
    if app.store.phase.get_untracked() != Phase::Idle {
        return;
    }
    let last = app.history.borrow().search("", 1).first().map(|d| d.text().to_string());
    let Some(text) = last else {
        return flash(app, tr("Aún no hay dictados."));
    };
    let target = insert::remember();
    let st = app.store.settings.with_untracked(|s| for_target(s, target));
    let a = app.clone();
    app.root.run(move || spawn(async move {
        let done = blocking(move || insert::insert(target, &text, st.paste_keys, None, st.terminal)).await;
        tell(&a, done.unwrap_or(Inserted::Failed));
    }));
}

/// What the review window's buttons do.
pub enum Review {
    Insert,
    Copy,
    Discard,
}

pub fn review(app: &App, action: Review) {
    let s = &app.store;
    // Insert and Copy wait for a change being dictated, made or shown; closing does not.
    if !matches!(action, Review::Discard) && locked(app) {
        return;
    }
    s.change.set(None);
    // A change being dictated or made ends with the review.
    if app.edit.borrow_mut().take().is_some() {
        s.editing.set(false);
        let cancelled = app.session.borrow_mut().cancel();
        if let Some((command, _)) = cancelled {
            let _ = app.engine.borrow_mut().send(&command);
        }
    }
    let text = s.review.get_untracked();
    let id = app.reviewing.take();
    app.session.borrow_mut().reviewed();
    sync_phase(app);
    if !matches!(action, Review::Discard) {
        learn(app, &text);
    }
    match action {
        Review::Discard => {
            if let Some(id) = id {
                let _ = app.history.borrow_mut().update(id, |d| d.cancelled = true);
            }
        }
        Review::Copy => {
            insert::copy(&text);
            if let Some(id) = id {
                let _ = app.history.borrow_mut().update(id, |d| d.used = Some(text.clone()));
            }
        }
        Review::Insert => {
            let target = app.target.take();
            let a = app.clone();
            let t = text.clone();
            let then = s.review_then.get_untracked();
            let (keys, terminal) = {
                let st = app.active.borrow();
                (st.paste_keys, st.terminal)
            };
            app.root.run(move || spawn(async move {
                let done = blocking(move || insert::insert(target, &t, keys, then, terminal)).await;
                let done = done.unwrap_or(Inserted::Failed);
                if let Some(id) = id {
                    let _ = a.history.borrow_mut().update(id, |d| {
                        d.used = Some(text.clone());
                        d.inserted = done == Inserted::Pasted;
                    });
                }
                tell(&a, done);
                refresh_history(&a);
            }));
        }
    }
    refresh_history(app);
}

/// Turns the start as administrator on or off ([`crate::elevate`]): Windows asks the owner
/// once to turn it on. With `now`, Tiro starts again as administrator at once; the first run
/// leaves that for the next start, so its steps are not gone through twice.
pub fn set_elevated(app: &App, on: bool, now: bool) {
    let a = app.clone();
    app.root.run(move || spawn(async move {
        let done = blocking(move || if on { elevate::enable() } else { elevate::disable() }).await;
        if !done.unwrap_or(false) {
            return flash(&a, tr("Windows no dio el permiso: Tiro sigue como estaba."));
        }
        change_settings(&a, |s| s.elevated = on);
        let elevated = elevate::elevated(None) == Some(true);
        if on && now && !elevated && elevate::restart() {
            nsh_core::element::desktop::quit();
        } else if on != elevated {
            flash(&a, tr("Listo: vale desde la próxima vez que abras Tiro."));
        }
    }));
}

/// Saves the settings, and applies what changed.
pub fn change_settings(app: &App, f: impl FnOnce(&mut Settings)) {
    let before = app.store.settings.get_untracked();
    let mut next = before.clone();
    f(&mut next);
    if next == before {
        return;
    }
    let _ = next.save(&paths::home().join("settings.json"));
    // Before the windows are built again in it (`lib.rs`).
    crate::lang::set(next.lang);
    if next.device != before.device
        || next.keep_warm_min != before.keep_warm_min
        || next.polish_keep_warm_min != before.polish_keep_warm_min
        || next.best_quality != before.best_quality
    {
        let mut engine = app.engine.borrow_mut();
        engine.set_launch(launch(&next));
        if app.session.borrow().phase == Phase::Idle {
            engine.shutdown();
        }
    }
    let shortcuts_changed = next.shortcut != before.shortcut
        || next.raw_shortcut != before.raw_shortcut
        || next.paste_last != before.paste_last
        || next.edit_shortcut != before.edit_shortcut;
    let days_changed = next.keep_days != before.keep_days;
    if next.look != before.look {
        wear(next.look);
    }
    app.store.settings.set(next);
    if shortcuts_changed {
        register_shortcut(app);
    }
    if days_changed {
        prune(app);
    }
}

/// Registers the settings' shortcuts in place of those there were: the one that dictates
/// (the store says whether the system took it), the one that dictates without the polish and
/// the one that pastes the last dictation again.
pub fn register_shortcut(app: &App) {
    for keys in app.shortcuts.borrow_mut().drain(..) {
        unregister_global_shortcut(&keys);
    }
    let st = app.store.settings.get_untracked();
    let ok = app.store.shortcut_ok;
    if CAPS_LOCK {
        ok.set(Some(caps::enable(sender(app), true)));
    }
    let dictates = |keys: String, raw: bool| {
        let a = app.clone();
        let held = keys.clone();
        app.shortcuts.borrow_mut().push(keys.clone());
        register_global_shortcut(&keys, move || pressed(&a, &held, raw))
    };
    if !CAPS_LOCK {
        let taken = dictates(st.shortcut.clone(), false);
        ok.set(None);
        spawn(async move { ok.set(Some(taken.await)) });
        if st.raw_shortcut && !st.raw_keys().is_empty() {
            let _ = dictates(st.raw_keys(), true);
        }
    }
    if st.paste_last {
        let a = app.clone();
        app.shortcuts.borrow_mut().push(PASTE_LAST_KEYS.into());
        let _ = register_global_shortcut(PASTE_LAST_KEYS, move || {
            insert::mask_menu_key();
            paste_last(&a)
        });
    }
    if st.edit_shortcut {
        let a = app.clone();
        app.shortcuts.borrow_mut().push(EDIT_KEYS.into());
        let _ = register_global_shortcut(EDIT_KEYS, move || {
            insert::mask_menu_key();
            edit_selection(&a)
        });
    }
}

/// A shortcut that dictates was pressed. While it stays held past [`HOLD_MS`] the dictation
/// lasts as long as the hold; released sooner it goes on until the next press.
fn pressed(app: &App, keys: &str, raw: bool) {
    insert::mask_menu_key();
    // The system repeats a held shortcut: those presses are the same hold.
    if app.holding.get() {
        return;
    }
    // It starts a dictation, or over a text under review the dictation of a change to it.
    let was_idle = match app.session.borrow().phase {
        Phase::Idle => true,
        Phase::Review => app.edit.borrow().is_none(),
        _ => false,
    };
    // In the first run's last step the text goes to its box, not to a window.
    let sandbox = app.store.trying.get_untracked() && app.store.dashboard.get_untracked();
    dictate(app, sandbox, raw);
    let recording = app.store.phase.get_untracked() == Phase::Recording;
    if was_idle && recording && app.store.settings.with_untracked(|s| s.hold) {
        app.holding.set(true);
        watch_release(app.clone(), keys.to_string(), now_ms());
    }
}

/// Caps Lock went down or up ([`crate::caps`]).
fn on_caps(app: &App, down: bool, shift: bool) {
    let recording = app.store.phase.get_untracked() == Phase::Recording;
    let out = if down {
        app.caps.borrow_mut().down(shift, recording)
    } else {
        app.caps.borrow_mut().up(recording)
    };
    caps_out(app, out);
}

/// Does what Caps Lock asked for.
fn caps_out(app: &App, out: caps::Out) {
    let s = &app.store;
    match out {
        caps::Out::Nothing => {}
        caps::Out::Tap => caps::tap(),
        caps::Out::Wait(seq, ms) => {
            let a = app.clone();
            later(app, std::time::Duration::from_millis(ms), move || {
                let out = a.caps.borrow_mut().expire(seq);
                caps_out(&a, out);
            });
        }
        caps::Out::Start { raw, hold } => {
            let raw = raw && s.settings.with_untracked(|st| st.raw_shortcut);
            // In the first run's last step the text goes to its box, not to a window.
            let sandbox = s.trying.get_untracked() && s.dashboard.get_untracked();
            dictate(app, sandbox, raw);
            if hold && s.phase.get_untracked() == Phase::Recording {
                app.holding.set(true);
            }
        }
        caps::Out::Stop => {
            app.holding.set(false);
            stop(app);
        }
    }
}

/// Looks every 30 ms whether `keys` are still held, and ends the dictation they started
/// when they were held long enough to be a hold.
fn watch_release(app: App, keys: String, since: u64) {
    let root = app.clone();
    root.root.run(move || {
        set_timeout(std::time::Duration::from_millis(30), move || {
            if insert::keys_down(&keys) {
                return watch_release(app, keys, since);
            }
            app.holding.set(false);
            let s = &app.store;
            let held = now_ms().saturating_sub(since) >= HOLD_MS;
            if held && s.phase.get_untracked() == Phase::Recording {
                dictate(&app, s.sandbox.get_untracked(), false);
            }
        });
    });
}

/// Downloads `part` with `tiro-engine --install`, its progress through the engine channel.
pub fn download(app: &App, part: VoicePart) {
    let s = &app.store;
    if app.installer.borrow().is_some() {
        return;
    }
    s.download_error.set(None);
    s.rate.set(0.0);
    app.pace.set(None);
    let home = paths::home();
    let mut cmd = std::process::Command::new(paths::engine_exe());
    cmd.arg("--home").arg(&home).arg("--install").arg(match part {
        VoicePart::Speech => "speech",
        VoicePart::Polish => "polish",
        VoicePart::Quality => "quality",
    });
    let Ok(mut child) = crate::engine::spawn_quiet(&mut cmd, &home) else {
        app.chain.set(false);
        return s.download_error.set(Some(tr("No se pudo iniciar la descarga (tiro-engine).").into()));
    };
    s.download.set(Some(Download { part, done: 0, total: 0 }));
    let out = child.stdout.take();
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(AtomicBool::new(false));
    *app.installer.borrow_mut() = Some(Installer { part, child: child.clone(), stopped: stopped.clone() });
    let tx = app.engine.borrow().sender();
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut last = None;
        for line in out.into_iter().flat_map(|out| std::io::BufReader::new(out).lines().map_while(Result::ok)) {
            if let Ok(e) = serde_json::from_str::<Event>(&line) {
                last = Some(e.clone());
                let _ = tx.send(Msg::Event(e));
            }
        }
        let ok = child.lock().unwrap_or_else(|e| e.into_inner()).wait().map(|s| s.success()).unwrap_or(false);
        let ended = matches!(
            last,
            Some(Event::Install {
                state: VoiceInstallState::Installed | VoiceInstallState::Failed,
                ..
            })
        );
        // A process that ended badly without saying so failed, unless it was ended on purpose.
        if !ok && !ended && !stopped.load(Ordering::SeqCst) {
            let _ = tx.send(Msg::Event(Event::Install {
                part,
                state: VoiceInstallState::Failed,
                done: 0,
                total: 0,
            }));
        }
    });
}

/// The microphones, asked of the engine.
pub fn list_devices(app: &App) {
    let devices = app.store.devices;
    let exe = paths::engine_exe();
    let home = paths::home();
    spawn(async move {
        let names = blocking(move || {
            let mut cmd = std::process::Command::new(exe);
            cmd.arg("--list-devices");
            let Ok(child) = crate::engine::spawn_quiet(&mut cmd, &home) else {
                return Vec::new();
            };
            child
                .wait_with_output()
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();
        devices.set(names);
    });
}

pub fn delete_entry(app: &App, id: u64) {
    let _ = app.history.borrow_mut().remove(id);
    let _ = std::fs::remove_file(paths::audio(id));
    refresh_history(app);
}

/// Stops the engine (quitting).
pub fn shutdown(app: &App) {
    app.engine.borrow_mut().shutdown();
}
