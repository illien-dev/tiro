//! The first run, step by step, on a computer with no dedicated GPU and nothing downloaded.
//! No engine is beside this test, so nothing is listened to and nothing can come down.

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tiro_engine::types::VoicePart;

#[component]
fn FirstRun() -> impl IntoElement {
    tiro::ui::setup::setup(tiro::app::start())
}

/// Tiro's home for these tests, empty again for each one; they run one at a time.
fn home() -> (MutexGuard<'static, ()>, PathBuf) {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = HOME.get_or_init(|| tempfile::tempdir().unwrap()).path().to_path_buf();
    // SAFETY: set before any thread of this test reads it, and to the same value each time.
    unsafe {
        std::env::set_var("TIRO_HOME", &dir);
        std::env::set_var("TIRO_ENGINE", dir.join("no-engine"));
    }
    // Spanish whatever the system's language: the texts these tests read.
    spanish().save(&dir.join("settings.json")).unwrap();
    let _ = std::fs::remove_dir_all(dir.join("models"));
    (one, dir)
}

/// The first run, at its first step.
fn start() -> Headless {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<FirstRun>())
    })
    .unwrap();
    app.wait_for("El idioma de la interfaz").unwrap();
    app.press("Continuar").unwrap();
    app.wait_for("Escribe con la voz, en cualquier aplicación").unwrap();
    app
}

/// Puts a part's files on disk, as a download leaves them.
fn install(home: &std::path::Path, part: VoicePart) {
    let models = tiro_engine::manifest::models_dir(home);
    std::fs::create_dir_all(&models).unwrap();
    for file in tiro_engine::manifest::files(part) {
        std::fs::write(models.join(file.name), b"").unwrap();
    }
}

/// Whether a text on screen holds `part`.
fn has(app: &Headless, part: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(part))
}

fn spanish() -> tiro::settings::Settings {
    tiro::settings::Settings { lang: tiro::lang::Lang::Es, ..Default::default() }
}

fn settings(home: &std::path::Path) -> tiro::settings::Settings {
    tiro::settings::Settings::load(&home.join("settings.json"))
}

#[test]
fn the_steps_follow_one_another_and_keep_each_choice() -> Result<(), String> {
    let (_one, home) = home();
    let mut app = start();
    assert!(app.shows("PASO 2 DE 8"));
    app.press("Empezar")?;
    app.wait_for("¿Con qué micrófono?")?;
    app.press("label:Silenciar los altavoces mientras dicto")?;
    app.press("Continuar")?;
    app.wait_for("El atajo para dictar")?;
    if tiro::settings::CAPS_LOCK {
        // Caps Lock dictates: there is nothing to change, and holding it always dictates.
        assert!(app.shows("Bloq Mayús") && !app.shows("Cambiar"));
    } else {
        assert!(app.shows("Espacio") && !app.shows("Shift"));
        app.press("Cambiar")?;
        app.wait_for("Shift")?;
        app.press("label:Mantenerlo pulsado también dicta")?;
    }
    app.press("Continuar")?;
    app.wait_for("¿Qué hace Tiro con lo que dices?")?;
    // Clean is the default: what Tiro takes out is struck through.
    assert!(app.shows("Tachado: lo que Tiro quita."));
    app.press("label:Con formato")?;
    app.wait_for("1. El plazo.")?;
    app.press("Atrás")?;
    app.wait_for("El atajo para dictar")?;
    let s = settings(&home);
    assert!(s.mute && s.hold == tiro::settings::CAPS_LOCK);
    let shortcut = tiro::settings::SHORTCUTS[if tiro::settings::CAPS_LOCK { 0 } else { 1 }];
    assert_eq!((s.shortcut.as_str(), s.polish), (shortcut, tiro::settings::Polish::Format));
    assert!(!s.first_run_done);
    Ok(())
}

#[test]
fn without_a_dedicated_gpu_the_quality_level_is_never_offered() -> Result<(), String> {
    let (_one, home) = home();
    // Even with settings that ask for it, written on another computer.
    let asked = tiro::settings::Settings { best_quality: true, ..spanish() };
    asked.save(&home.join("settings.json")).unwrap();
    let mut app = start();
    for (button, title) in [
        ("Empezar", "¿Con qué micrófono?"),
        ("Continuar", "El atajo para dictar"),
        ("Continuar", "¿Qué hace Tiro con lo que dices?"),
        ("Continuar", "Los modelos para tu equipo"),
    ] {
        app.press(button)?;
        app.wait_for(title)?;
    }
    app.wait_for("text:/^Sin GPU dedicada/")?;
    assert!(app.shows("Necesita GPU") && app.shows("El tuyo"));
    assert!(!app.shows("Usa la GPU") && !app.shows("Recomendado"));
    // Voice and polish only: 1,3 and 4,7 GB.
    app.wait_for("text:/^Descarga: 6,0 GB/")?;
    app.press("Descargar")?;
    app.wait_for("PASO 7 DE 8")?;
    assert!(has(&app, "Nemotron 3.5 y Parakeet Ultra") && has(&app, "Gemma 4 E4B"));
    assert!(!app.shows("Máxima calidad"));
    Ok(())
}

#[test]
fn the_download_holds_the_last_step_back_until_the_models_are_there() -> Result<(), String> {
    let (_one, home) = home();
    let mut app = start();
    // The recommended settings, straight to the download.
    app.press("Usar los ajustes recomendados y descargar")?;
    app.wait_for("PASO 7 DE 8")?;
    assert!(!app.screen().enabled("Espera mientras se descargan los modelos")?);
    // No engine here: the download says it did not start, and can be tried again.
    app.wait_for("No se pudo iniciar la descarga (tiro-engine).")?;
    install(&home, VoicePart::Speech);
    app.press("Reintentar")?;
    app.wait_for("text:/^En el equipo · 1,3 GB/")?;
    // The polish is still missing: the last step stays shut.
    assert!(!app.screen().enabled("Espera mientras se descargan los modelos")?);
    install(&home, VoicePart::Polish);
    app.press("Reintentar")?;
    app.wait_for("Modelos descargados")?;
    assert!(app.shows("Cada archivo coincide con su huella publicada."));
    assert!(has(&app, "6,0 de 6,0 GB"));
    app.press("Continuar")?;
    app.wait_for("Pruébalo aquí")?;
    assert!(!settings(&home).first_run_done);
    app.press("Terminar")?;
    app.wait_until("the first run is recorded as finished", Duration::from_secs(2), |_| settings(&home).first_run_done)?;
    Ok(())
}

#[test]
fn as_it_was_heard_still_downloads_the_whole_mode() -> Result<(), String> {
    let (_one, _home) = home();
    let mut app = start();
    for (button, title) in [
        ("Empezar", "¿Con qué micrófono?"),
        ("Continuar", "El atajo para dictar"),
        ("Continuar", "¿Qué hace Tiro con lo que dices?"),
    ] {
        app.press(button)?;
        app.wait_for(title)?;
    }
    app.press("label:Tal cual")?;
    app.wait_for("Tiro solo añade la puntuación.")?;
    app.press("Continuar")?;
    // The polish comes too: no part of the mode is missing when the text is polished later.
    app.wait_for("text:/^Descarga: 6,0 GB/")?;
    Ok(())
}

#[test]
fn the_first_step_chooses_the_language_of_the_interface_and_lists_those_it_hears() -> Result<(), String> {
    let (_one, home) = home();
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<FirstRun>())
    })
    .unwrap();
    app.wait_for("El idioma de la interfaz")?;
    assert!(app.shows("PASO 1 DE 8") && app.shows("Español") && app.shows("English"));
    // Two languages for the interface, many more for the voice.
    assert!(has(&app, "Al dictar, Tiro reconoce 33"));
    app.press("label:English")?;
    app.wait_for("The interface language")?;
    assert!(app.shows("STEP 1 OF 8") && has(&app, "When you dictate, Tiro recognises 33"));
    assert_eq!(settings(&home).lang, tiro::lang::Lang::En);
    app.press("See the languages it recognises")?;
    app.wait_for("PARAKEET ULTRA WRITES THE FINAL TEXT · 25")?;
    assert!(app.shows("NEMOTRON 3.5 HEARS AND WRITES THEM ALONE · 8"));
    assert!(has(&app, "Spanish") && has(&app, "Maltese") && has(&app, "Vietnamese"));
    app.press("Continue")?;
    app.wait_for("Write with your voice, in any app")?;
    assert!(app.shows("English, Spanish and 31 more") && app.shows("Welcome"));
    app.press("Start")?;
    app.wait_for("Which microphone?")?;
    // And back to Spanish, from the first step.
    app.press("Back")?;
    app.press("Back")?;
    app.press("label:Español")?;
    app.wait_for("El idioma de la interfaz")?;
    assert_eq!(settings(&home).lang, tiro::lang::Lang::Es);
    Ok(())
}

#[component]
fn Window() -> impl IntoElement {
    tiro::ui::dashboard::dashboard(tiro::app::start())
}

#[test]
fn the_window_never_offers_the_quality_level_without_a_dedicated_gpu() -> Result<(), String> {
    let (_one, home) = home();
    install(&home, VoicePart::Speech);
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Modelos")?;
    app.press("Modelos")?;
    app.wait_for("En el equipo · 1,3 GB")?;
    assert!(app.shows("Descargar · 4,7 GB"));
    assert!(!app.shows("Nivel de calidad") && !has(&app, "Máxima calidad") && !has(&app, "8,5 GB"));
    Ok(())
}

#[test]
fn the_settings_say_the_version_and_a_look_that_fails_when_asked_is_told() -> Result<(), String> {
    let (_one, home) = home();
    install(&home, VoicePart::Speech);
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Ajustes")?;
    app.press("Ajustes")?;
    app.wait_for("Actualizaciones")?;
    assert!(app.shows(&format!("Tienes Tiro {}.", env!("CARGO_PKG_VERSION"))));
    assert!(!app.shows("NUEVA VERSIÓN"), "nothing is on offer yet");
    // No engine is beside this test: the look cannot start, and the owner asked for it.
    app.press("Buscar ahora")?;
    app.wait_for("No se pudo actualizar: tiro-engine did not start")?;
    Ok(())
}

/// The dashboard with a newer version downloaded, whose installer is not on disk.
#[component]
fn Waiting() -> impl IntoElement {
    let app = tiro::app::start();
    app.store.update.set(tiro::update::Update::Ready {
        version: "9.9.9".into(),
        path: "no-installer-here".into(),
        page: String::new(),
    });
    tiro::ui::dashboard::dashboard(app)
}

#[test]
fn a_version_that_waits_is_offered_beside_every_section_and_a_restart_that_cannot_start_keeps_tiro_open(
) -> Result<(), String> {
    let (_one, home) = home();
    install(&home, VoicePart::Speech);
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Waiting>())
    })
    .unwrap();
    app.wait_for("NUEVA VERSIÓN")?;
    assert!(app.shows("Tiro 9.9.9 está lista."));
    app.press("Historial")?;
    app.wait_for("NUEVA VERSIÓN")?;
    // The installer is gone: Tiro stays, says why, and leaves no word of a restart behind.
    app.press("Reiniciar y actualizar")?;
    app.press("Ajustes")?;
    app.wait_for("Buscar ahora")?;
    assert!(has(&app, "No se pudo actualizar: "));
    assert!(!app.shows("NUEVA VERSIÓN"));
    assert!(!home.join("update-restart").exists());
    Ok(())
}

#[test]
fn the_vocabulary_adds_a_word_tries_it_and_saves_a_text() -> Result<(), String> {
    let (_one, home) = home();
    install(&home, VoicePart::Speech);
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(900.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Modelos")?;
    app.press("text:Vocabulario >> nth=0")?;
    app.wait_for("Aún no hay palabras. Añade la primera.")?;
    app.press("Añadir palabra")?;
    app.type_text("text:Kubernetes", "Claude")?;
    app.type_text("text:cuber netis, cube netes", "clawed, cloud")?;
    app.press("Guardar")?;
    app.wait_for("«clawed»")?;
    assert!(app.shows("Se corrige siempre") && app.shows("«cloud»"));
    assert_eq!(settings(&home).dictionary, "Claude=clawed|cloud");
    app.type_text("text:le pedí a clawed que lo revise", "le pedí a clawed que lo revise")?;
    app.wait_for("le pedí a Claude que lo revise")?;

    app.press("Nuevo")?;
    app.type_text("text:mi correo", "firma")?;
    app.type_text("text:ana@ejemplo.com", "Un saludo,\nAna")?;
    app.wait_for("«firma»")?;
    assert_eq!(settings(&home).snippets, "firma => Un saludo,\\nAna");
    Ok(())
}

#[test]
fn without_the_voice_the_window_asks_for_it_before_anything_else() -> Result<(), String> {
    let (_one, home) = home();
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Tiro ya no encuentra su voz en este equipo")?;
    assert!(!app.shows("LO QUE HACE TU VOZ") && !app.shows("Historial"));
    // No engine is beside this test: the download cannot start, and says so.
    app.press("text:/^Descargar · /")?;
    app.wait_for("No se pudo iniciar la descarga (tiro-engine).")?;
    assert!(app.shows("Recuperando la voz de Tiro") && app.shows("Reintentar"));
    // The voice is there by the next look: the dashboard takes the window's place.
    install(&home, VoicePart::Speech);
    app.press("Reintentar")?;
    app.wait_for("LO QUE HACE TU VOZ")?;
    Ok(())
}

/// What the keys that dictate do with no voice models: the widget, and whether the dashboard
/// is open.
#[component]
fn Keys() -> impl IntoElement {
    let app = tiro::app::start();
    let store = app.store;
    let (a, b) = (app.clone(), app);
    view()
        .child(nsh_base::button().on_press(move || tiro::app::toggle(&a, false)).child(text("Las teclas")))
        .child(text(move || if store.dashboard.get() { "Panel abierto" } else { "Panel cerrado" }))
        .child(when(move || store.missing.get(), move || tiro::ui::overlay::overlay(b.clone())))
}

#[test]
fn the_keys_without_the_voice_offer_it_and_taking_the_offer_opens_its_download() -> Result<(), String> {
    let (_one, _home) = home();
    let mut app = Headless::start(EngineConfig::new(Root::of::<Keys>())).unwrap();
    app.wait_for("Panel cerrado")?;
    app.press("Las teclas")?;
    app.wait_for("No se encontraron los modelos")?;
    assert!(app.shows("Panel cerrado"));
    app.press("Ahora no")?;
    app.wait_until("the offer goes", Duration::from_secs(2), |a| !a.shows("No se encontraron los modelos"))?;
    // The keys again while it is offered take the offer, as its button does.
    app.press("Las teclas")?;
    app.wait_for("No se encontraron los modelos")?;
    app.press("Las teclas")?;
    app.wait_for("Panel abierto")?;
    assert!(!app.shows("No se encontraron los modelos"));
    Ok(())
}

#[test]
fn the_offer_of_the_voice_opens_the_dashboard_with_it_coming_down() -> Result<(), String> {
    let (_one, _home) = home();
    let mut app = Headless::start(EngineConfig::new(Root::of::<Keys>())).unwrap();
    app.wait_for("Panel cerrado")?;
    app.press("Las teclas")?;
    app.wait_for("No se encontraron los modelos")?;
    app.press("Descargar")?;
    app.wait_for("Panel abierto")?;
    Ok(())
}