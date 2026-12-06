//! Updates of Tiro itself: the watch, where things stand and the restart.
//!
//! The watch is one timer: it looks 30 seconds after the start and then every 15 minutes, and
//! when the dashboard is opened. A look is a short run of the engine (`tiro-engine
//! --update`), which asks GitHub, downloads the installer and verifies it, and keeps the notes
//! of the releases on disk, so the app holds no network code and nothing stays in memory
//! between looks. A look nobody asked for that fails says nothing. Nothing is installed and
//! nothing restarts unless the owner asks.
//!
//! A version that waits is offered by a notice of Tiro's own (`ui::notice`), never beside a
//! dictation and not before the time the owner chose with "later". After the restart Tiro
//! opens on what changed since the version before.

use crate::app::{self, App};
use crate::dictation::Phase;
use crate::engine::Msg;
use crate::app::Store;
use crate::lang::{tr, trf};
use crate::paths;
use nsh_core::element::desktop::quit;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tiro_engine::types::UpdateState;
use tiro_engine::wire::Event;

/// The first look waits, so it does not compete with the start.
const FIRST_LOOK: Duration = Duration::from_secs(30);
/// How often to look while Tiro runs.
const EVERY: Duration = Duration::from_secs(15 * 60);
/// Opening the dashboard looks again when the last look is older than this.
const ON_OPEN_MS: u64 = 10 * 60 * 1000;
/// A look that falls in a dictation waits this long and tries again.
const BUSY_WAIT: Duration = Duration::from_secs(60);
/// Names the version a restart was installing, and on a second line the one it left: still
/// there with another version running, the restart did not work.
const RESTARTING: &str = "update-restart";
/// Names the version that could not replace itself: while it runs, a newer one is only told.
const BY_HAND: &str = "update-by-hand";
/// The only pages the button opens.
const RELEASES: &str = "https://github.com/illien-dev/tiro/releases/";
/// How often the notice's time is checked: a reminder "in an hour" comes within this.
const RECHECK: Duration = Duration::from_secs(15 * 60);
/// The notice's choices of "later", in milliseconds; a notice left alone or closed comes
/// back after `SOON`.
pub const SOON: u64 = 15 * 60 * 1000;
pub const HOUR: u64 = 60 * 60 * 1000;
pub const DAY: u64 = 24 * HOUR;

/// Where the update of Tiro stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Nothing known yet.
    Unknown,
    /// A look the owner asked for, under way.
    Looking,
    Current,
    /// A newer version this Tiro cannot install by itself: the button opens its page.
    Available { version: String, page: String },
    Downloading { version: String, done: u64, total: u64 },
    /// Its installer is on disk, verified, waiting for the owner's restart.
    Ready { version: String, path: PathBuf, page: String },
    /// A look the owner asked for failed, or the restart did.
    Failed(String),
}

/// What the watch keeps that no window reads.
#[derive(Default)]
pub struct Watch {
    /// A look is under way.
    running: Cell<bool>,
    /// The owner asked for it: its failure is told.
    asked: Cell<bool>,
    /// When the last look ended.
    last: Cell<u64>,
    /// This Tiro failed to replace itself: it only tells.
    by_hand: Cell<bool>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What an engine's word makes of `now`; `None` leaves it as it is. `asked`: the owner asked
/// for this look.
pub fn next(now: &Update, event: &Event, asked: bool) -> Option<Update> {
    let Event::Update { state, version, done, total, path, page, message } = event else {
        return None;
    };
    let version = version.clone();
    match state {
        // Whatever was waiting is gone too: the engine keeps no installer of this version.
        UpdateState::Current => Some(Update::Current),
        UpdateState::Available => Some(Update::Available { version, page: page.clone() }),
        UpdateState::Downloading => Some(Update::Downloading { version, done: *done, total: *total }),
        UpdateState::Ready => {
            path.as_ref().map(|path| Update::Ready { version, path: path.clone(), page: page.clone() })
        }
        UpdateState::Failed if asked => Some(Update::Failed(message.clone().unwrap_or_default())),
        // Nobody asked: nothing is said, and a download that stopped is not left on screen.
        UpdateState::Failed => {
            matches!(now, Update::Looking | Update::Downloading { .. }).then_some(Update::Unknown)
        }
    }
}

/// Whether a restart would close nothing the owner has under way.
pub fn may_restart(phase: Phase, downloading_models: bool) -> bool {
    phase == Phase::Idle && !downloading_models
}

/// Whether a restart is free to happen now.
fn idle(store: &Store) -> bool {
    may_restart(store.phase.get(), store.download.with(|d| d.is_some()))
}

/// Where things stand, in the owner's words.
pub fn status(store: &Store) -> String {
    let running = env!("CARGO_PKG_VERSION");
    store.update.with(|update| match update {
        Update::Unknown => trf("Tienes Tiro {}.", &[&running]),
        Update::Looking => tr("Buscando una versión nueva…").to_string(),
        Update::Current => trf("Tienes Tiro {}, la última versión.", &[&running]),
        Update::Available { version, .. } => {
            trf("Tiro {} ya salió. Este Tiro no se instala solo: descárgala de su página.", &[version])
        }
        Update::Downloading { version, done, total } => {
            trf("Descargando Tiro {}: {} %", &[version, &(done * 100 / (*total).max(1)).min(100)])
        }
        Update::Ready { version, .. } if idle(store) => {
            trf("Tiro {} está descargada. Se instala cuando reinicies.", &[version])
        }
        Update::Ready { version, .. } => {
            trf("Tiro {} está descargada. Termina lo que tienes en marcha para reiniciar.", &[version])
        }
        Update::Failed(why) => trf("No se pudo actualizar: {}", &[why]),
    })
}

/// The newer version on offer, in a line: for the dashboard's side.
pub fn news(store: &Store) -> Option<String> {
    store.update.with(|update| match update {
        Update::Ready { version, .. } => Some(trf("Tiro {} está lista.", &[version])),
        Update::Available { version, .. } => Some(trf("Tiro {} ya salió.", &[version])),
        _ => None,
    })
}

/// What the one button says ([`act`]).
pub fn button(store: &Store) -> &'static str {
    store.update.with(|update| match update {
        Update::Ready { .. } => tr("Reiniciar y actualizar"),
        Update::Available { .. } => tr("Ver la versión"),
        Update::Looking => tr("Buscando…"),
        Update::Downloading { .. } => tr("Descargando…"),
        Update::Unknown | Update::Current | Update::Failed(_) => tr("Buscar ahora"),
    })
}

/// The `Tiro.app` that holds `exe`, when it is one that can be replaced: not on a disk image
/// and not run from the read-only copy macOS makes of an app still in quarantine.
pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let app = exe.parent()?.parent()?.parent()?;
    let text = app.to_str()?;
    (app.extension().is_some_and(|e| e == "app")
        && exe.parent()?.ends_with("Contents/MacOS")
        && !text.starts_with("/Volumes/")
        && !text.contains("/AppTranslocation/"))
    .then(|| app.to_path_buf())
}

/// Whether the Tiro at `exe` can replace itself: the one the installer put there on
/// Windows, a `Tiro.app` in a folder the owner can write to on macOS. A build in `target/`
/// and the portable zip cannot.
pub fn installable(exe: &Path) -> bool {
    #[cfg(windows)]
    {
        exe.parent().is_some_and(|dir| dir.join("unins000.exe").is_file())
    }
    #[cfg(not(windows))]
    {
        let Some(folder) = bundle_of(exe).and_then(|app| app.parent().map(Path::to_path_buf)) else {
            return false;
        };
        let probe = folder.join(".tiro-update-probe");
        let writable = std::fs::File::create(&probe).is_ok();
        let _ = std::fs::remove_file(&probe);
        writable
    }
}

fn installs_itself(app: &App) -> bool {
    !app.watch.by_hand.get() && std::env::current_exe().is_ok_and(|exe| installable(&exe))
}

/// Starts the watch. A restart that came back as the same version is told once, and from
/// then on this Tiro only tells of a newer one.
pub fn start(app: &App) {
    let home = paths::home();
    let running = env!("CARGO_PKG_VERSION");
    let read = |name: &str| std::fs::read_to_string(home.join(name)).unwrap_or_default();
    let marker = read(RESTARTING);
    let _ = std::fs::remove_file(home.join(RESTARTING));
    match restarted(&marker, running) {
        Restarted::Failed(wanted) => {
            let _ = std::fs::write(home.join(BY_HAND), running);
            app::flash(app, &trf("No se pudo instalar Tiro {}. Descárgalo desde Ajustes.", &[&wanted]));
        }
        Restarted::Updated(from) => app.store.updated.set(Some(from)),
        Restarted::No => {}
    }
    app.store.releases.set(tiro_engine::notes::read(&home));
    // Another version runs: the owner installed it by hand, and it may update itself again.
    if read(BY_HAND).trim() == running {
        app.watch.by_hand.set(true);
    } else {
        let _ = std::fs::remove_file(home.join(BY_HAND));
    }
    let (first, every, often, freed) = (app.clone(), app.clone(), app.clone(), app.clone());
    set_timeout(FIRST_LOOK, move || on_open(&first));
    set_interval(EVERY, move || look(&every, false));
    set_interval(RECHECK, move || consider(&often));
    // A notice that waited for a dictation to end, or for the dashboard to leave the front,
    // comes when it does.
    let store = app.store;
    effect(move || {
        if store.phase.get() == Phase::Idle && !store.dashboard_front.get() {
            consider(&freed);
        }
    });
}

/// What the marker a restart left says of this start of `running`.
#[derive(Debug, PartialEq)]
pub enum Restarted {
    /// No restart into a new version came before.
    No,
    /// The restart worked, from this version (empty when the Tiro before did not say).
    Updated(String),
    /// The restart was to install this version, and another one runs.
    Failed(String),
}

pub fn restarted(marker: &str, running: &str) -> Restarted {
    let mut lines = marker.lines().map(str::trim);
    let (wanted, from) = (lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
    match wanted {
        "" => Restarted::No,
        w if w == running => Restarted::Updated(from.to_string()),
        w => Restarted::Failed(w.to_string()),
    }
}

/// Whether Tiro was just updated: the dashboard opens to say so.
pub fn just_updated(store: &Store) -> bool {
    store.updated.with_untracked(Option::is_some)
}

/// Shows the notice of the version that waits, when it is time: not beside a dictation,
/// not with the dashboard in front (its side says it; minimized or behind another app it
/// does not), not before the time the owner chose.
pub fn consider(app: &App) {
    let s = &app.store;
    let due = untracked(|| {
        due(&s.update.get(), now_ms(), s.settings.with(|x| x.remind_after), idle(s), s.dashboard_front.get())
    });
    if due && !s.prompt.get_untracked() {
        s.prompt.set(true);
    }
}

/// Whether the notice of `update` is due at `now`; `front`: the dashboard has the focus.
pub fn due(update: &Update, now: u64, remind_after: u64, idle: bool, front: bool) -> bool {
    matches!(update, Update::Ready { .. } | Update::Available { .. }) && now >= remind_after && idle && !front
}

/// Puts the notice away until `after` milliseconds from now, and brings it back then rather
/// than at the next of the watch's checks.
pub fn snooze(app: &App, after: u64) {
    app::change_settings(app, |s| s.remind_after = now_ms() + after);
    app.store.prompt.set(false);
    let again = app.clone();
    app::later(app, Duration::from_millis(after + 1000), move || consider(&again));
}

/// The dashboard was opened: look, unless a look was made a moment ago.
pub fn on_open(app: &App) {
    if now_ms().saturating_sub(app.watch.last.get()) > ON_OPEN_MS {
        look(app, false);
    }
}

/// Looks for a newer version and, when this Tiro installs itself, downloads it. `asked`: the
/// owner pressed the button, so a failure is told and the setting does not stop it.
pub fn look(app: &App, asked: bool) {
    let (w, s) = (&app.watch, &app.store);
    if asked {
        w.asked.set(true);
        if !matches!(s.update.get_untracked(), Update::Downloading { .. } | Update::Ready { .. }) {
            s.update.set(Update::Looking);
        }
    }
    if w.running.get() {
        return;
    }
    if !asked {
        if !s.settings.with_untracked(|s| s.auto_update) {
            return;
        }
        // Never beside a dictation: the engine that listens has the machine.
        if s.phase.get_untracked() != Phase::Idle {
            let again = app.clone();
            app::later(app, BUSY_WAIT, move || look(&again, false));
            return;
        }
    }
    let home = paths::home();
    let mut cmd = std::process::Command::new(paths::engine_exe());
    cmd.arg("--home").arg(&home).arg("--update");
    cmd.arg(if installs_itself(app) { "download" } else { "look" });
    let tx = app::sender(app);
    let failed = |message: &str| Event::Update {
        state: UpdateState::Failed,
        version: String::new(),
        done: 0,
        total: 0,
        path: None,
        page: String::new(),
        message: Some(message.to_string()),
    };
    let Ok(mut child) = crate::engine::spawn_quiet(&mut cmd, &home) else {
        return on_event(app, &failed("tiro-engine did not start"));
    };
    w.running.set(true);
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut ended = false;
        let out = child.stdout.take();
        for line in out.into_iter().flat_map(|out| std::io::BufReader::new(out).lines().map_while(Result::ok)) {
            if let Ok(event) = serde_json::from_str::<Event>(&line) {
                ended = matches!(&event, Event::Update { state, .. } if *state != UpdateState::Downloading);
                let _ = tx.send(Msg::Event(event));
            }
        }
        let _ = child.wait();
        // A run that ended without its last word failed.
        if !ended {
            let _ = tx.send(Msg::Event(failed("tiro-engine stopped before it finished")));
        }
    });
}

/// Takes in what the engine says of a look.
pub fn on_event(app: &App, event: &Event) {
    let (w, s) = (&app.watch, &app.store);
    let asked = w.asked.get();
    if matches!(event, Event::Update { state, .. } if *state != UpdateState::Downloading) {
        w.running.set(false);
        w.asked.set(false);
        w.last.set(now_ms());
    }
    if matches!(event, Event::Update { state, .. } if *state != UpdateState::Downloading) {
        // The look kept the notes of the releases: what changed is read again.
        s.releases.set(tiro_engine::notes::read(&paths::home()));
    }
    let Some(update) = next(&s.update.get_untracked(), event, asked) else { return };
    s.update.set(update);
    consider(app);
}

/// What the one button does: restart into the version that waits, open the page of one
/// this Tiro cannot install, or look.
pub fn act(app: &App) {
    match app.store.update.get_untracked() {
        Update::Ready { .. } => restart(app),
        Update::Available { page, .. } => open_page(&page),
        Update::Looking | Update::Downloading { .. } => {}
        Update::Unknown | Update::Current | Update::Failed(_) => look(app, true),
    }
}

/// Installs the version that waits and closes Tiro, which the installer opens again. Does
/// nothing while a dictation or a download of models is under way. On Windows the
/// installer shows how it goes; on macOS, where the swap takes an instant, Tiro shows that it
/// is closing for a moment before it does.
pub fn restart(app: &App) {
    let s = &app.store;
    let Update::Ready { version, path, .. } = s.update.get_untracked() else { return };
    if !untracked(|| idle(s)) || s.installing.get_untracked() {
        return;
    }
    let marker = paths::home().join(RESTARTING);
    let _ = std::fs::write(&marker, format!("{version}\n{}", env!("CARGO_PKG_VERSION")));
    match install(&path) {
        Ok(()) if cfg!(target_os = "macos") => {
            s.prompt.set(true);
            s.installing.set(true);
            app::later(app, Duration::from_millis(1500), quit);
        }
        Ok(()) => quit(),
        Err(e) => {
            let _ = std::fs::remove_file(&marker);
            s.update.set(Update::Failed(e.to_string()));
        }
    }
}

/// Starts the installer: silent, told that it is an update (`tools/tiro.iss` then opens Tiro
/// again and leaves the owner's choices alone). Not in the job that ends with Tiro.
#[cfg(windows)]
fn install(installer: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(installer)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
}

/// Waits for Tiro (`$1`) to end, puts the new `Tiro.app` (`$2`) where the old one is (`$3`)
/// and opens it. If the new one cannot be put there, the old one goes back.
#[cfg(not(windows))]
const SWAP: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$3.old"
if mv "$3" "$3.old" && mv "$2" "$3"; then rm -rf "$3.old"; else [ -e "$3" ] || mv "$3.old" "$3"; fi
open "$3""#;

/// Starts the script that swaps `Tiro.app` once Tiro has closed, in a process group of its
/// own so that it outlives Tiro.
#[cfg(not(windows))]
fn install(new: &Path) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let old = std::env::current_exe()
        .ok()
        .and_then(|exe| bundle_of(&exe))
        .ok_or_else(|| std::io::Error::other("Tiro.app was not found"))?;
    if !new.is_dir() {
        return Err(std::io::Error::other("the new Tiro.app is gone"));
    }
    std::process::Command::new("/bin/sh")
        .args(["-c", SWAP, "tiro-update"])
        .arg(std::process::id().to_string())
        .arg(new)
        .arg(old)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
}

/// Opens a release's page in the browser; any other address is ignored.
fn open_page(page: &str) {
    if !page.starts_with(RELEASES) {
        return;
    }
    let _ = std::process::Command::new(if cfg!(windows) { "explorer" } else { "open" }).arg(page).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(state: UpdateState, version: &str, path: Option<&str>) -> Event {
        Event::Update {
            state,
            version: version.into(),
            done: 5,
            total: 10,
            path: path.map(PathBuf::from),
            page: format!("{RELEASES}tag/v{version}"),
            message: (state == UpdateState::Failed).then(|| "no network".to_string()),
        }
    }

    fn ready(version: &str) -> Update {
        next(&Update::Unknown, &said(UpdateState::Ready, version, Some("setup.exe")), false).unwrap()
    }

    #[test]
    fn a_look_nobody_asked_for_that_fails_says_nothing() {
        let failed = said(UpdateState::Failed, "", None);
        assert_eq!(next(&Update::Unknown, &failed, false), None);
        assert_eq!(next(&Update::Current, &failed, false), None);
        assert_eq!(next(&Update::Looking, &failed, true), Some(Update::Failed("no network".into())));
    }

    #[test]
    fn a_failure_nobody_asked_for_keeps_the_version_that_waits() {
        let failed = said(UpdateState::Failed, "", None);
        assert_eq!(next(&ready("0.4.0"), &failed, false), None);
        let available = Update::Available { version: "0.4.0".into(), page: String::new() };
        assert_eq!(next(&available, &failed, false), None);
    }

    #[test]
    fn a_download_that_stopped_is_not_left_on_screen() {
        let downloading = Update::Downloading { version: "0.4.0".into(), done: 1, total: 10 };
        assert_eq!(next(&downloading, &said(UpdateState::Failed, "0.4.0", None), false), Some(Update::Unknown));
    }

    #[test]
    fn a_download_goes_from_bytes_to_ready_and_a_newer_one_replaces_it() {
        let coming = next(&Update::Unknown, &said(UpdateState::Downloading, "0.4.0", None), false);
        assert_eq!(coming, Some(Update::Downloading { version: "0.4.0".into(), done: 5, total: 10 }));
        let waits = ready("0.4.0");
        assert!(matches!(&waits, Update::Ready { version, path, .. } if version == "0.4.0" && path.ends_with("setup.exe")));
        let newer = next(&waits, &said(UpdateState::Ready, "0.4.1", Some("new.exe")), false).unwrap();
        assert!(matches!(newer, Update::Ready { version, .. } if version == "0.4.1"));
    }

    #[test]
    fn ready_without_a_path_is_not_ready() {
        assert_eq!(next(&Update::Unknown, &said(UpdateState::Ready, "0.4.0", None), false), None);
    }

    #[test]
    fn current_drops_an_installer_the_engine_no_longer_keeps() {
        assert_eq!(next(&ready("0.4.0"), &said(UpdateState::Current, "", None), false), Some(Update::Current));
    }

    #[test]
    fn the_marker_says_from_which_version_a_restart_came() {
        assert_eq!(restarted("", "0.8.0"), Restarted::No);
        assert_eq!(restarted("0.8.0
0.7.3", "0.8.0"), Restarted::Updated("0.7.3".into()));
        assert_eq!(restarted("0.8.0", "0.8.0"), Restarted::Updated(String::new()), "a Tiro before this one wrote only the version");
        assert_eq!(restarted("0.8.0
0.7.3", "0.7.3"), Restarted::Failed("0.8.0".into()));
    }

    #[test]
    fn the_notice_comes_unless_the_dashboard_is_in_front() {
        let waits = ready("0.4.0");
        assert!(due(&waits, 10, 10, true, false), "dashboard closed, minimized or behind another app");
        assert!(!due(&waits, 10, 10, true, true), "dashboard in front: its side says it");
        assert!(!due(&waits, 9, 10, true, false), "before the time the owner chose");
        assert!(!due(&waits, 10, 10, false, false), "beside a dictation");
        assert!(!due(&Update::Current, 10, 10, true, false));
    }

    #[test]
    fn a_notice_left_alone_comes_back_in_15_minutes() {
        assert_eq!(SOON, 15 * 60 * 1000);
    }

    #[test]
    fn other_events_are_not_about_updates() {
        assert_eq!(next(&Update::Unknown, &Event::Ready, true), None);
    }

    #[test]
    fn a_restart_closes_nothing_under_way() {
        assert!(may_restart(Phase::Idle, false));
        for phase in [Phase::Recording, Phase::Finishing] {
            assert!(!may_restart(phase, false), "{phase:?}");
        }
        assert!(!may_restart(Phase::Idle, true), "the models are coming down");
    }

    #[test]
    fn only_an_app_in_a_folder_of_its_own_can_be_replaced() {
        let app = |exe: &str| bundle_of(Path::new(exe));
        assert_eq!(app("/Applications/Tiro.app/Contents/MacOS/Tiro"), Some(PathBuf::from("/Applications/Tiro.app")));
        assert_eq!(app("/Volumes/Tiro/Tiro.app/Contents/MacOS/Tiro"), None, "run from the disk image");
        assert_eq!(
            app("/private/var/folders/x/AppTranslocation/1F/d/Tiro.app/Contents/MacOS/Tiro"),
            None,
            "run from the copy macOS makes of an app in quarantine"
        );
        assert_eq!(app("/Users/a/tiro/target/release/tiro"), None, "a build");
    }

    #[test]
    fn a_build_in_target_does_not_install_itself() {
        assert!(!installable(&std::env::current_exe().unwrap()));
    }

    #[test]
    fn only_a_release_page_is_opened() {
        // Nothing to assert on a browser: these must not start one.
        open_page("https://example.com/evil");
        open_page("file:///C:/Windows/System32/calc.exe");
    }
}
