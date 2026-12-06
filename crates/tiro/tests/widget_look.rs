//! The floating widget wears the look the app does not, unless the settings turn that off:
//! then it wears the app's. Read on the card of a text not pasted. No engine is beside this
//! test.

use nsh_core::platform::Appearance;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tiro::app::{Unpasted, Why};

const THEME: &str = include_str!("../theme.json");

#[component]
fn Widget() -> impl IntoElement {
    let app = tiro::app::start();
    app.store.unpasted.set(Some(Unpasted { seq: 1, text: "Hola.".into(), why: Why::Nowhere }));
    tiro::ui::overlay::overlay(app)
}

/// Tiro's home for these tests, with `contrast` in its settings; they run one at a time.
fn home(contrast: bool) -> MutexGuard<'static, ()> {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = HOME.get_or_init(|| tempfile::tempdir().unwrap()).path().to_path_buf();
    // SAFETY: set before any thread of this test reads it, and to the same value each time.
    unsafe {
        std::env::set_var("TIRO_HOME", &dir);
        std::env::set_var("TIRO_ENGINE", dir.join("no-engine"));
    }
    let settings =
        tiro::settings::Settings { lang: tiro::lang::Lang::Es, widget_contrast: contrast, ..Default::default() };
    settings.save(&dir.join("settings.json")).unwrap();
    one
}

/// How light the card is in a light app, 0 to 255: the mean of its background's channels.
fn lightness(contrast: bool) -> Result<u32, String> {
    let _home = home(contrast);
    let tokens = nsh_base::tokens_of(Some(THEME)).expect("theme.json");
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(460.0), Points(480.0)),
        ..EngineConfig::new(Root::of::<Widget>().tokens(tokens).appearance(Appearance::Light))
    })
    .map_err(|e| e.to_string())?;
    app.wait_for("Pégalo donde quieras")?;
    let bg = app.screen().view_style("id:unpasted")?.ok_or("no card")?.background_color.ok_or("no background")?;
    Ok(((bg >> 24) + (bg >> 16 & 0xff) + (bg >> 8 & 0xff)) / 3)
}

#[test]
fn the_widget_wears_the_other_look_by_default() -> Result<(), String> {
    assert!(lightness(true)? < 60, "the widget is not dark in a light app");
    Ok(())
}

#[test]
fn the_widget_wears_the_apps_look_when_asked() -> Result<(), String> {
    assert!(lightness(false)? > 200, "the widget is not light in a light app");
    Ok(())
}
