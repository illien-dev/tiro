//! Tiro's own installer on Windows: what it hands Inno Setup, and its steps, walked in a
//! window with nothing installed (the install itself is never started here).
#![cfg(windows)]

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
use tiro::installer::{Choices, Mode, Step, files_written, inno_args, mode, valid_dir};
use tiro::lang::Lang;

#[test]
fn the_update_may_open_its_window() {
    use nsh_core::access::{Access, Capabilities};
    use nsh_core::desktop::{WindowAttributes, WindowKind};
    let mut attrs = WindowAttributes::default();
    attrs.focusable = Some(false);
    attrs.activate = Some(false);
    // Without a declaration, as the update started before, NSH refuses an overlay.
    assert!(Access::all().check_window(WindowKind::Overlay, &attrs, 0).is_err());
    let json = serde_json::from_str(tiro::installer::UPDATER_CAPABILITIES).unwrap();
    let granted = Access { declared: Capabilities::from_json(&json).unwrap(), granted: None };
    assert_eq!(granted.check_window(WindowKind::Overlay, &attrs, 0), Ok(()));
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

#[test]
fn the_start_says_what_it_is_for() {
    // Tiro itself: no payload and nothing asked.
    assert_eq!(mode(&[], false), None);
    assert_eq!(mode(&args(&["--toggle"]), false), None);
    // The installer opens its windows, unless an update or a script runs it.
    assert_eq!(mode(&[], true), Some(Mode::Install));
    let update = args(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE"]);
    assert_eq!(mode(&update, true), Some(Mode::Update(update.clone())));
    let script = args(&["/VERYSILENT", "/SUPPRESSMSGBOXES"]);
    assert_eq!(mode(&script, true), Some(Mode::Silent(script.clone())));
    assert_eq!(mode(&args(&["/silent"]), true), Some(Mode::Silent(args(&["/silent"]))));
    // The installed Tiro hands the uninstall to a copy of itself.
    assert_eq!(mode(&args(&["--uninstall"]), false), Some(Mode::Relaunch));
    assert_eq!(
        mode(&args(&["--uninstall-from", r"C:\Apps\Tiro"]), false),
        Some(Mode::Uninstall(PathBuf::from(r"C:\Apps\Tiro")))
    );
}

#[test]
fn inno_setup_gets_every_choice_and_asks_nothing() {
    let log = Path::new(r"C:\Temp\setup.log");
    let mut choices = Choices { lang: Lang::En, dir: PathBuf::from(r"D:\Mis programas\Tiro"), startup: true, desktop: true };
    assert_eq!(
        inno_args(&choices, log),
        args(&[
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            r"/DIR=D:\Mis programas\Tiro",
            "/LANG=en",
            "/TASKS=startup,desktopicon",
            r"/LOG=C:\Temp\setup.log",
        ])
    );
    choices.desktop = false;
    assert!(inno_args(&choices, log).contains(&"/TASKS=startup".to_string()));
    // No task at all: both turned off, not left to Inno Setup's defaults.
    choices.startup = false;
    choices.lang = Lang::Es;
    let none = inno_args(&choices, log);
    assert!(none.contains(&"/MERGETASKS=!startup,!desktopicon".to_string()));
    assert!(none.contains(&"/LANG=es".to_string()));
}

#[test]
fn only_a_whole_path_is_a_folder() {
    assert_eq!(valid_dir(r" C:\Users\ana\Tiro\ "), Some(PathBuf::from(r"C:\Users\ana\Tiro")));
    assert_eq!(valid_dir("d:/Tiro"), Some(PathBuf::from("d:/Tiro")));
    for bad in ["", "Tiro", r"C:\", r"\\server\Tiro", r"C:\Ti?ro", r"C:\a:b", "C:Tiro"] {
        assert_eq!(valid_dir(bad), None, "{bad:?}");
    }
}

#[test]
fn the_steps_go_one_way_and_back() {
    assert_eq!(Step::Options.next(false), Step::Installing);
    assert_eq!(Step::Options.next(true), Step::Running);
    assert_eq!(Step::Running.next(true), Step::Installing);
    assert_eq!(Step::Failed.next(false), Step::Installing);
    assert_eq!(Step::Running.back(), Step::Options);
    assert_eq!(Step::Confirm.next(false), Step::Removing);
    assert!(Step::Removed.removing() && !Step::Done.removing());
    assert!(Step::Done.place() > Step::Installing.place());
}

#[test]
fn the_log_tells_the_files_written() {
    let log = b"Dest filename: C:\\a\\Tiro.exe\r\nTime stamp\r\nDest filename: C:\\a\\tiro-engine.exe\r\n";
    assert_eq!(files_written(log), 2);
    assert_eq!(files_written(b""), 0);
}

#[component]
fn Steps() -> impl IntoElement {
    tiro::ui::installer::install_steps()
}

fn installer() -> Headless {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(720.0), Points(480.0)),
        ..EngineConfig::new(Root::of::<Steps>())
    })
    .unwrap();
    app.wait_for("English").unwrap();
    // Spanish whatever the system's language: the texts these tests read.
    app.press("Español").unwrap();
    app.wait_for("Elige el idioma").unwrap();
    app
}

#[test]
fn the_installer_walks_to_its_options_and_waits_for_the_license() -> Result<(), String> {
    let mut app = installer();
    app.press("English").map_err(|e| e.to_string())?;
    app.wait_for("Choose the language").map_err(|e| e.to_string())?;
    app.press("Español").map_err(|e| e.to_string())?;
    app.press("Siguiente").map_err(|e| e.to_string())?;
    app.wait_for("Escribe con la voz, en cualquier aplicación").map_err(|e| e.to_string())?;
    app.press("Siguiente").map_err(|e| e.to_string())?;
    app.wait_for("He leído y acepto la licencia").map_err(|e| e.to_string())?;
    // Not on without the license accepted.
    let _ = app.press("Siguiente");
    app.wait_for("Paso 3 de 6").map_err(|e| e.to_string())?;
    app.press("He leído y acepto la licencia").map_err(|e| e.to_string())?;
    app.press("Siguiente").map_err(|e| e.to_string())?;
    app.wait_for("¿Dónde lo instalo?").map_err(|e| e.to_string())?;
    app.press("Siguiente").map_err(|e| e.to_string())?;
    app.wait_for("Iniciar Tiro con el sistema").map_err(|e| e.to_string())?;
    app.press("Atrás").map_err(|e| e.to_string())?;
    app.wait_for("¿Dónde lo instalo?").map_err(|e| e.to_string())?;
    Ok(())
}
