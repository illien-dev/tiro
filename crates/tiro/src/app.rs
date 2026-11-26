//! The app's state and what the shortcut, the engine and the buttons do to it. Everything
//! here runs on NSH's engine thread; blocking work goes to `blocking`.

use crate::dictation::{Outcome, Phase, Session};
use crate::engine::{Engine, Launch, Msg};
use crate::history::{Dictation, History};
use crate::insert::{self, Inserted, Target};
use crate::paths;
use crate::settings::Settings;
use nsh_core::element::desktop::{register_global_shortcut, unregister_global_shortcut};
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use tiro_engine::manifest;
use tiro_engine::types::{VoiceInstallState, VoicePart, VoiceState};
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
    pub live: Signal<String>,
    /// The text in the review window, editable.
    pub review: Signal<String>,
    /// A short message under the bars (a failure), cleared after a while.
    pub notice: Signal<Option<String>>,
    /// The sandbox's last result.
    pub sandbox_text: Signal<String>,
    pub dashboard: Signal<bool>,
    pub history: Signal<Vec<Dictation>>,
    pub query: Signal<String>,
    pub speech_installed: Signal<bool>,
    pub polish_installed: Signal<bool>,
    pub download: Signal<Option<Download>>,
    pub download_error: Signal<Option<String>>,
    /// Whether the system took the shortcut: `None` until it answers.
    pub shortcut_ok: Signal<Option<bool>>,
    pub launch_at_login: Signal<bool>,
    pub devices: Signal<Vec<String>>,
    /// Where the text will go: the target window's title, for the review to show.
    pub target_name: Signal<Option<String>>,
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
    registered: RefCell<Option<String>>,
    /// The app root's owner: work started from a window that closes with it (the review's
    /// Insert) runs under it, or it would be cancelled with the window.
    root: Owner,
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
        env: Vec::new(),
    }
}

/// Makes the app's state and starts reading the engine.
pub fn start() -> App {
    let home = paths::home();
    let settings = Settings::load(&home.join("settings.json"));
    let history = History::open(&home.join("history.jsonl"));
    let (engine, rx) = Engine::new(launch(&settings));
    let store = Store {
        settings: signal(settings),
        phase: signal(Phase::Idle),
        engine_state: signal(None),
        sandbox: signal(false),
        bands: signal([0.0; BANDS]),
        live: signal(String::new()),
        review: signal(String::new()),
        notice: signal(None),
        sandbox_text: signal(String::new()),
        dashboard: signal(false),
        history: signal(history.search("", 200)),
        query: signal(String::new()),
        speech_installed: signal(false),
        polish_installed: signal(false),
        download: signal(None),
        download_error: signal(None),
        shortcut_ok: signal(None),
        launch_at_login: signal(false),
        devices: signal(Vec::new()),
        target_name: signal(None),
    };
    let app = Rc::new(Core {
        store,
        engine: RefCell::new(engine),
        session: RefCell::new(Session::default()),
        history: RefCell::new(history),
        target: Cell::new(None),
        started_at: Cell::new(0),
        reviewing: Cell::new(None),
        registered: RefCell::new(None),
        root: Owner::current(),
    });
    check_models(&app);
    read_engine(app.clone(), Arc::new(Mutex::new(rx)));
    app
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
}

/// The shortcut: start, or stop.
pub fn toggle(app: &App, sandbox: bool) {
    let s = &app.store;
    if s.phase.get_untracked() == Phase::Review {
        return;
    }
    if s.phase.get_untracked() == Phase::Idle && !s.speech_installed.get_untracked() {
        s.dashboard.set(true);
        flash(app, "Faltan los modelos de voz: descárgalos en Tiro.");
        return;
    }
    if s.phase.get_untracked() == Phase::Idle && !sandbox {
        let target = insert::remember();
        app.target.set(target);
        s.target_name.set(target.and_then(insert::describe));
    }
    let polish = s.settings.with_untracked(|s| s.polish);
    let polish = if s.polish_installed.get_untracked() {
        polish
    } else {
        crate::settings::Polish::Off
    };
    let command = app.session.borrow_mut().toggle(polish, sandbox);
    let Some(command) = command else { return };
    if matches!(command, tiro_engine::wire::Command::Start { .. }) {
        app.started_at.set(now_ms());
        s.live.set(String::new());
        s.notice.set(None);
        s.sandbox.set(sandbox);
        s.engine_state.set(None);
    }
    if app.engine.borrow_mut().send(&command).is_err() {
        app.session.borrow_mut().cancel();
        flash(app, "No se pudo iniciar el motor de voz (tiro-engine).");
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
            }
            return;
        }
        Msg::Event(Event::Level { .. }) => return,
        Msg::Event(Event::Install {
            part,
            state,
            done,
            total,
        }) => {
            match state {
                VoiceInstallState::Installed => {
                    s.download.set(None);
                    check_models(app);
                }
                VoiceInstallState::Failed | VoiceInstallState::Cancelled => {
                    s.download.set(None);
                    s.download_error
                        .set(Some("La descarga no terminó; vuelve a intentarlo.".into()));
                }
                _ => s.download.set(Some(Download {
                    part: *part,
                    done: *done,
                    total: *total,
                })),
            }
            return;
        }
        _ => {}
    }
    if !app.engine.borrow().is_current(&msg) {
        return;
    }
    let outcome = app.session.borrow_mut().on(&msg);
    {
        let session = app.session.borrow();
        s.engine_state.set(session.state);
        let live = session.live();
        if s.live.with_untracked(|l| *l != live) {
            s.live.set(live);
        }
    }
    if let Some(outcome) = outcome {
        finish(app, outcome);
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

fn finish(app: &App, outcome: Outcome) {
    let s = &app.store;
    let sandbox = s.sandbox.get_untracked();
    match outcome {
        Outcome::Ready { heard, polished } => {
            let text = polished.clone().unwrap_or_else(|| heard.clone());
            if sandbox {
                s.sandbox_text.set(text);
            } else {
                let id = save(app, heard, polished, false);
                app.reviewing.set(Some(id));
                s.review.set(text);
                if !s.settings.with_untracked(|s| s.confirm) {
                    review(app, Review::Insert);
                }
            }
        }
        Outcome::Nothing => {
            if sandbox {
                s.sandbox_text.set(String::new());
            }
            flash(app, "No se oyó nada.");
        }
        Outcome::Failed { message, partial } => {
            if !partial.is_empty() && !sandbox {
                save(app, partial, None, true);
            }
            if sandbox {
                s.sandbox_text.set(message.clone());
            }
            flash(app, &message);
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
    });
    drop(history);
    refresh_history(app);
    id
}

pub fn refresh_history(app: &App) {
    let q = app.store.query.get_untracked();
    let list = app.history.borrow().search(&q, 200);
    app.store.history.set(list);
}

/// Shows `text` under the bars for a few seconds.
fn flash(app: &App, text: &str) {
    let notice = app.store.notice;
    notice.set(Some(text.to_string()));
    let shown = text.to_string();
    set_timeout(std::time::Duration::from_millis(3500), move || {
        if notice.with_untracked(|n| n.as_deref() == Some(shown.as_str())) {
            notice.set(None);
        }
    });
}

/// Escape: ends the dictation (as the shortcut does, so its text goes on to be inserted),
/// or discards the text under review.
fn escape(app: &App) {
    match app.store.phase.get_untracked() {
        Phase::Recording => toggle(app, false),
        Phase::Review => review(app, Review::Discard),
        _ => {}
    }
}

/// The overlay's stop button: as the shortcut.
pub fn stop(app: &App) {
    if app.store.phase.get_untracked() == Phase::Recording {
        toggle(app, false);
    }
}

/// The keys held while they are needed: Escape while recording (stop) and during the review
/// (discard), and Ctrl+Enter (Cmd+Enter) to insert during the review. They are global
/// because the review window floats without taking the keyboard from the app the text goes
/// to.
const INSERT_KEYS: &str = "mod+enter";

/// Copies the session's phase into the store, and holds Escape and Ctrl+Enter only while
/// they are needed.
fn sync_phase(app: &App) {
    let phase = app.session.borrow().phase;
    let s = &app.store;
    if s.phase.get_untracked() != phase {
        s.phase.set(phase);
        if phase != Phase::Recording {
            s.bands.set([0.0; BANDS]);
        }
    }
    let wants_escape = matches!(phase, Phase::Recording | Phase::Review);
    let wants_insert = phase == Phase::Review;
    let mut held = app.registered.borrow_mut();
    let has_escape = held.as_deref().is_some();
    if wants_escape && !has_escape {
        let a = app.clone();
        let _ = register_global_shortcut("escape", move || escape(&a));
    } else if !wants_escape && has_escape {
        unregister_global_shortcut("escape");
    }
    let has_insert = held.as_deref() == Some(INSERT_KEYS);
    if wants_insert && !has_insert {
        let a = app.clone();
        let _ = register_global_shortcut(INSERT_KEYS, move || review(&a, Review::Insert));
    } else if !wants_insert && has_insert {
        unregister_global_shortcut(INSERT_KEYS);
    }
    *held = match (wants_escape, wants_insert) {
        (_, true) => Some(INSERT_KEYS.into()),
        (true, false) => Some("escape".into()),
        _ => None,
    };
}

/// What the review window's buttons do.
pub enum Review {
    Insert,
    Copy,
    Discard,
}

pub fn review(app: &App, action: Review) {
    let s = &app.store;
    let text = s.review.get_untracked();
    let id = app.reviewing.take();
    app.session.borrow_mut().reviewed();
    sync_phase(app);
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
            app.root.run(move || spawn(async move {
                let done = blocking(move || insert::insert(target, &t)).await;
                let done = done.unwrap_or(Inserted::Failed);
                if let Some(id) = id {
                    let _ = a.history.borrow_mut().update(id, |d| {
                        d.used = Some(text.clone());
                        d.inserted = done == Inserted::Pasted;
                    });
                }
                match done {
                    Inserted::Pasted => {}
                    Inserted::Copied if !insert::can_paste() => flash(
                        &a,
                        "Copiado. Para pegarlo solo, da a Tiro el permiso de Accesibilidad.",
                    ),
                    Inserted::Copied => flash(&a, "Copiado: pégalo donde quieras."),
                    Inserted::Failed => flash(&a, "No se pudo copiar el texto."),
                }
                refresh_history(&a);
            }));
        }
    }
    refresh_history(app);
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
    if next.device != before.device || next.keep_warm_min != before.keep_warm_min {
        let mut engine = app.engine.borrow_mut();
        engine.set_launch(launch(&next));
        if app.session.borrow().phase == Phase::Idle {
            engine.shutdown();
        }
    }
    let shortcut_changed = next.shortcut != before.shortcut;
    app.store.settings.set(next);
    if shortcut_changed {
        unregister_global_shortcut(&before.shortcut);
        register_shortcut(app);
    }
}

/// Registers the settings' shortcut; the store says whether the system took it.
pub fn register_shortcut(app: &App) {
    let keys = app.store.settings.with_untracked(|s| s.shortcut.clone());
    let a = app.clone();
    let taken = register_global_shortcut(&keys, move || {
        insert::mask_menu_key();
        toggle(&a, false)
    });
    let ok = app.store.shortcut_ok;
    ok.set(None);
    spawn(async move { ok.set(Some(taken.await)) });
}

/// Downloads `part` with `tiro-engine --install`, its progress through the engine channel.
pub fn download(app: &App, part: VoicePart) {
    if app.store.download.get_untracked().is_some() {
        return;
    }
    app.store.download_error.set(None);
    app.store.download.set(Some(Download {
        part,
        done: 0,
        total: 0,
    }));
    let tx = app.engine.borrow().sender();
    let name = match part {
        VoicePart::Speech => "speech",
        VoicePart::Polish => "polish",
    };
    let home = paths::home();
    let mut cmd = std::process::Command::new(paths::engine_exe());
    cmd.arg("--home").arg(&home).arg("--install").arg(name);
    std::thread::spawn(move || {
        use std::io::BufRead;
        let failed = || {
            let _ = tx.send(Msg::Event(Event::Install {
                part,
                state: VoiceInstallState::Failed,
                done: 0,
                total: 0,
            }));
        };
        let Ok(mut child) = crate::engine::spawn_quiet(&mut cmd, &home) else {
            return failed();
        };
        let mut last = None;
        if let Some(out) = child.stdout.take() {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(e) = serde_json::from_str::<Event>(&line) {
                    last = Some(e.clone());
                    let _ = tx.send(Msg::Event(e));
                }
            }
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        let ended = matches!(
            last,
            Some(Event::Install {
                state: VoiceInstallState::Installed | VoiceInstallState::Failed,
                ..
            })
        );
        if !ok && !ended {
            failed();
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
    refresh_history(app);
}

/// Stops the engine (quitting).
pub fn shutdown(app: &App) {
    app.engine.borrow_mut().shutdown();
}
