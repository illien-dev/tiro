//! The notice of a newer version wears the app's look: light in a light app, dark in a dark
//! one. Only the floating widget wears the other. No engine is beside this test.

use nsh_core::platform::Appearance;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tiro::update::Update;

const THEME: &str = include_str!("../theme.json");

#[component]
fn Notice() -> impl IntoElement {
    let app = tiro::app::start();
    app.store.update.set(Update::Available { version: "9.9.9".into(), page: String::new() });
    tiro::ui::notice::notice(app)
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

/// The notice's background in `look`, as `0xRRGGBBAA`.
fn background(look: Appearance) -> Result<u32, String> {
    let _home = home();
    let tokens = nsh_base::tokens_of(Some(THEME)).expect("theme.json");
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(384.0), Points(260.0)),
        ..EngineConfig::new(Root::of::<Notice>().tokens(tokens).appearance(look))
    })
    .map_err(|e| e.to_string())?;
    app.wait_for("Tiro 9.9.9 ya salió")?;
    let style = app.screen().view_style("id:notice")?.ok_or("no notice")?;
    style.background_color.ok_or_else(|| "no background".into())
}

/// How light `rgba` is, 0 to 255: the mean of its channels.
fn lightness(rgba: u32) -> u32 {
    ((rgba >> 24) + (rgba >> 16 & 0xff) + (rgba >> 8 & 0xff)) / 3
}

#[test]
fn the_notice_is_light_in_a_light_app() -> Result<(), String> {
    let bg = background(Appearance::Light)?;
    assert!(lightness(bg) > 200, "#{bg:08x} is not light");
    Ok(())
}

#[test]
fn the_notice_is_dark_in_a_dark_app() -> Result<(), String> {
    let bg = background(Appearance::Dark)?;
    assert!(lightness(bg) < 60, "#{bg:08x} is not dark");
    Ok(())
}
