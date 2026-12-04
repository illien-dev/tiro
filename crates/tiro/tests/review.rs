//! The review window on its own, with no engine beside it: its keys, and a change dictated
//! over its text played where it fell before the review takes orders again.

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;

const BEFORE: &str = "nos vemos el jueves a las diez.";
const AFTER: &str = "nos vemos el viernes a las diez. Llevo el informe.";

/// The review just after a change was made over its text.
#[component]
fn Changed() -> impl IntoElement {
    let app = tiro::app::start();
    app.store.review.set(AFTER.into());
    app.store.change.set(Some((BEFORE.into(), AFTER.into())));
    tiro::ui::review::review(app)
}

#[test]
fn a_change_plays_over_the_text_and_then_the_review_takes_orders_again() -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    // SAFETY: set before any thread of this test reads them; the only test in this file.
    unsafe {
        std::env::set_var("TIRO_HOME", dir.path());
        std::env::set_var("TIRO_ENGINE", dir.path().join("no-engine"));
    }
    tiro::settings::Settings { lang: tiro::lang::Lang::Es, ..Default::default() }
        .save(&dir.path().join("settings.json"))
        .unwrap();
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(tiro::ui::review::WIDTH), Points(tiro::ui::review::HEIGHT)),
        ..EngineConfig::new(Root::of::<Changed>())
    })
    .unwrap();
    // While it plays: the review says so, and the words that go are shown.
    app.wait_for("Aplicando el cambio…")?;
    app.wait_for("jueves")?;
    let texts = app.screen().texts();
    assert!(texts.iter().any(|t| *t == "Mientras corriges: Esc aplica el cambio") || texts.iter().any(|t| t.contains("Esc o ×")));
    // Then the text is the one after, editable again, with the keys of each action.
    app.wait_for_within("Sin destino: se copiará al portapapeles", std::time::Duration::from_secs(10))?;
    let texts = app.screen().texts();
    let keys = if cfg!(target_os = "macos") { ["⌘ ↩", "⌘ ⇧ C"] } else { ["Ctrl ↵", "Ctrl ⇧ C"] };
    for key in keys.into_iter().chain(["Esc", "Cambiar por voz"]) {
        assert!(texts.iter().any(|t| *t == key), "{key} not in {texts:?}");
    }
    assert!(!texts.iter().any(|t| *t == "jueves"));
    Ok(())
}
