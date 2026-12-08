//! The window an update shows wears the app's look, as the notice before it: light in a light
//! app, dark in a dark one.
#![cfg(windows)]

use nsh_core::platform::Appearance;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use tiro::ui::installer::{Stage, update_card};

const THEME: &str = include_str!("../theme.json");

#[component]
fn Card() -> impl IntoElement {
    tiro::lang::set(tiro::lang::Lang::Es);
    update_card(signal(Stage::Installing), || 0.4)
}

/// The card's background in `look`, as `0xRRGGBBAA`.
fn background(look: Appearance) -> Result<u32, String> {
    let tokens = nsh_base::tokens_of(Some(THEME)).expect("theme.json");
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(384.0), Points(250.0)),
        ..EngineConfig::new(Root::of::<Card>().tokens(tokens).appearance(look))
    })
    .map_err(|e| e.to_string())?;
    app.wait_for("Actualizando Tiro")?;
    let style = app.screen().view_style("id:update")?.ok_or("no card")?;
    style.background_color.ok_or_else(|| "no background".into())
}

/// How light `rgba` is, 0 to 255: the mean of its channels.
fn lightness(rgba: u32) -> u32 {
    ((rgba >> 24) + (rgba >> 16 & 0xff) + (rgba >> 8 & 0xff)) / 3
}

#[test]
fn the_update_window_is_light_in_a_light_app() -> Result<(), String> {
    let bg = background(Appearance::Light)?;
    assert!(lightness(bg) > 200, "#{bg:08x} is not light");
    Ok(())
}

#[test]
fn the_update_window_is_dark_in_a_dark_app() -> Result<(), String> {
    let bg = background(Appearance::Dark)?;
    assert!(lightness(bg) < 60, "#{bg:08x} is not dark");
    Ok(())
}
