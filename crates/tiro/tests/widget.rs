//! The widget with a text Tiro could not paste: the card over the pill shows it, opens it
//! whole, closes on its ×, and closes on its own once its time runs out. No engine is beside
//! this test.

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tiro::app::{Unpasted, Why};

/// Twenty sentences of seven words: longer than the four lines the card shows closed.
fn long_text() -> String {
    "Mañana revisamos el informe con el equipo. ".repeat(20).trim_end().to_string()
}

/// The text the next widget starts with: the widget is made on the engine's thread.
static TEXT: Mutex<String> = Mutex::new(String::new());

#[component]
fn Widget() -> impl IntoElement {
    let app = tiro::app::start();
    let text = TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    app.store.unpasted.set(Some(Unpasted { seq: 1, text, why: Why::Nowhere }));
    tiro::ui::overlay::overlay(app)
}

/// Tiro's home for these tests, empty again for each one; they run one at a time.
fn home() -> MutexGuard<'static, ()> {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = HOME.get_or_init(|| tempfile::tempdir().unwrap()).path().to_path_buf();
    // SAFETY: set before any thread of this test reads it, and to the same value each time.
    unsafe {
        std::env::set_var("TIRO_HOME", &dir);
        std::env::set_var("TIRO_ENGINE", dir.join("no-engine"));
    }
    let spanish = tiro::settings::Settings { lang: tiro::lang::Lang::Es, ..Default::default() };
    spanish.save(&dir.join("settings.json")).unwrap();
    one
}

fn start(text: String) -> Headless {
    *TEXT.lock().unwrap_or_else(|e| e.into_inner()) = text;
    Headless::start(EngineConfig {
        viewport: Size::new(Points(460.0), Points(480.0)),
        ..EngineConfig::new(Root::of::<Widget>())
    })
    .unwrap()
}

#[test]
fn a_long_text_not_pasted_opens_whole_and_closes_on_its_x() -> Result<(), String> {
    let _home = home();
    let mut app = start(long_text());
    app.wait_for("Pégalo donde quieras")?;
    app.wait_for("140 palabras")?;
    app.wait_for("Copiado · pégalo")?;
    app.press("Ver todo")?;
    app.wait_for("Ver menos")?;
    app.press("label:Cerrar")?;
    app.wait_for_gone("Pégalo donde quieras", Duration::from_secs(2))
}

#[test]
fn a_short_text_not_pasted_closes_on_its_own() -> Result<(), String> {
    let _home = home();
    let mut app = start("veamos qué tal logré escribir aquí".into());
    app.wait_for("6 palabras")?;
    // Too short to open: the whole of it shows.
    assert!(!app.screen().texts().iter().any(|t| *t == "Ver todo"));
    app.wait_for_gone("Pégalo donde quieras", Duration::from_secs(10))
}
