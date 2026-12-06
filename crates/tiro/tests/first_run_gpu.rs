//! The first run on a computer whose engine answers: a dedicated GPU, a microphone that
//! hears. The engine is the scripted one (`cargo build -p tiro-engine --features testing`).

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

#[component]
fn FirstRun() -> impl IntoElement {
    tiro::ui::setup::setup(tiro::app::start())
}

/// Three seconds of a 300 Hz tone, loud as a voice near the microphone.
fn tone(path: &Path) {
    let pcm: Vec<i16> = (0..48_000)
        .map(|i| ((i as f32 * 300.0 * std::f32::consts::TAU / 16_000.0).sin() * 12_000.0) as i16)
        .collect();
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + pcm.len() as u32 * 2).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&16_000u32.to_le_bytes());
    b.extend_from_slice(&32_000u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(pcm.len() as u32 * 2).to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Tiro's home for these tests, empty again for each one, and an engine that answers as
/// `script` says (the microphone it plays is added); they run one at a time.
fn home(mut script: serde_json::Value) -> (MutexGuard<'static, ()>, PathBuf) {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = HOME.get_or_init(|| tempfile::tempdir().unwrap()).path().to_path_buf();
    let engine = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) { "tiro-engine.exe" } else { "tiro-engine" });
    assert!(engine.is_file(), "build the scripted engine first: cargo build -p tiro-engine --features testing");
    tone(&dir.join("tone.wav"));
    script["wav"] = serde_json::json!(dir.join("tone.wav"));
    std::fs::write(dir.join("script.json"), script.to_string()).unwrap();
    // SAFETY: set before any thread of this test reads them, and to the same values each time.
    unsafe {
        std::env::set_var("TIRO_HOME", &dir);
        std::env::set_var("TIRO_ENGINE", &engine);
        std::env::set_var("TIRO_TEST_VOICE_SCRIPT", dir.join("script.json"));
        // Nothing here downloads; were it asked to, it would reach nobody.
        std::env::set_var("TIRO_TEST_VOICE_BASE_URL", "http://127.0.0.1:9/");
    }
    // Spanish whatever the system's language: the texts these tests read.
    spanish().save(&dir.join("settings.json")).unwrap();
    let _ = std::fs::remove_dir_all(dir.join("models"));
    (one, dir)
}

/// The first run, taken by its buttons to the step that shows `title`.
fn start_at(title: &str) -> Headless {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<FirstRun>())
    })
    .unwrap();
    app.wait_for("El idioma de la interfaz").unwrap();
    app.press("Continuar").unwrap();
    app.wait_for("Escribe con la voz, en cualquier aplicación").unwrap();
    app.press("Empezar").unwrap();
    while !app.shows(title) {
        app.wait_for("¿Con qué micrófono?").ok();
        app.press("Continuar").unwrap();
    }
    app
}

fn has(app: &Headless, part: &str) -> bool {
    app.screen().texts().iter().any(|t| t.contains(part))
}

fn spanish() -> tiro::settings::Settings {
    tiro::settings::Settings { lang: tiro::lang::Lang::Es, ..Default::default() }
}

fn settings(home: &Path) -> tiro::settings::Settings {
    tiro::settings::Settings::load(&home.join("settings.json"))
}

#[test]
fn a_dedicated_gpu_that_holds_it_is_offered_the_quality_level() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 24560 }));
    let mut app = start_at("PASO 6 DE 8");
    app.wait_for("GPU dedicada detectada · Radeon de prueba · 24 GB")?;
    assert!(app.shows("Tu equipo puede con más"));
    assert!(app.shows("Recomendado") && app.shows("Usa la GPU") && !app.shows("Necesita GPU"));
    // What each mode weighs, whole: the quality one does not bring the fast polish.
    assert!(app.shows("6,4 GB") && app.shows("9,8 GB"));
    // The fast level stays the choice until the owner makes another.
    app.wait_for("text:/^Descarga: 6,4 GB/")?;
    app.press("label:Máxima calidad")?;
    app.wait_for("text:/^Descarga: 9,8 GB/")?;
    assert!(settings(&home).best_quality);
    app.press("label:Rápido")?;
    app.wait_for("text:/^Descarga: 6,4 GB/")?;
    assert!(!settings(&home).best_quality);
    Ok(())
}

/// A Mac has no card: its chip runs the models on the memory of the computer.
#[test]
fn a_mac_with_24_gb_is_offered_the_quality_level_on_its_chip() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "gpu": "Apple M2 Pro", "gpu_mib": 24576, "gpu_shared": true }));
    let mut app = start_at("PASO 6 DE 8");
    app.wait_for("Apple M2 Pro detectado · 24 GB de memoria")?;
    assert!(app.shows("Tu Mac puede con más"));
    assert!(app.shows("Recomendado") && app.shows("Usa tu chip M") && !app.shows("Usa la GPU"));
    // The times were measured on a card: a Mac is told its own, as the estimate they are.
    assert!(has(&app, "(estimado)") && !has(&app, "Radeon") && !has(&app, "GPU"));
    app.press("label:Máxima calidad")?;
    app.wait_for("text:/^Descarga: 9,8 GB/")?;
    assert!(settings(&home).best_quality);
    Ok(())
}

#[test]
fn a_mac_with_16_gb_is_told_the_quality_level_needs_24() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "gpu": "Apple M1", "gpu_mib": 16384, "gpu_shared": true }));
    tiro::settings::Settings { best_quality: true, ..spanish() }.save(&home.join("settings.json")).unwrap();
    let mut app = start_at("PASO 6 DE 8");
    app.wait_for("Apple M1 detectado · 16 GB de memoria")?;
    assert!(app.shows("Los modelos para tu Mac"));
    assert!(app.shows("Necesita 24 GB") && !app.shows("Usa tu chip M") && !app.shows("Necesita 12 GB"));
    assert!(has(&app, "(estimado)") && !has(&app, "tarjeta") && !has(&app, "GPU"));
    app.wait_for("text:/^Descarga: 6,4 GB/")?;
    Ok(())
}

#[test]
fn the_window_names_the_chip_of_a_mac_and_not_a_gpu() -> Result<(), String> {
    use tiro_engine::types::VoicePart::{Polish, Speech};
    let (_one, home) = home(serde_json::json!({ "gpu": "Apple M2 Pro", "gpu_mib": 24576, "gpu_shared": true }));
    install(&home, Speech);
    install(&home, Polish);
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Modelos")?;
    app.press("Modelos")?;
    app.wait_for("Apple M2 Pro · 24 GB de memoria")?;
    assert!(app.shows("Cambiar a Máxima calidad"));
    assert!(has(&app, "en tu chip. Oye y pule mejor."));
    assert!(!has(&app, "GPU"));
    Ok(())
}

#[test]
fn a_dedicated_gpu_too_small_for_it_is_not() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 8176 }));
    tiro::settings::Settings { best_quality: true, ..spanish() }.save(&home.join("settings.json")).unwrap();
    let mut app = start_at("PASO 6 DE 8");
    app.wait_for("GPU dedicada con poca memoria · Radeon de prueba · 8 GB")?;
    assert!(app.shows("Los modelos para tu equipo"));
    assert!(app.shows("Necesita 12 GB") && !app.shows("Usa la GPU"));
    app.wait_for("text:/^Descarga: 6,4 GB/")?;
    Ok(())
}

#[test]
fn the_microphone_is_chosen_and_heard_before_anything_is_downloaded() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "devices": ["Micro de prueba"] }));
    let mut app = start_at("¿Con qué micrófono?");
    assert!(app.shows("Predeterminado del sistema"));
    app.wait_for_within("Te oigo bien", Duration::from_secs(10))?;
    assert!(has(&app, "Así se ve el indicador flotante"));
    app.press("label:Micrófono")?;
    app.press("Micro de prueba")?;
    app.wait_until("the microphone is kept", Duration::from_secs(2), |_| {
        settings(&home).device.as_deref() == Some("Micro de prueba")
    })?;
    // It listens again, to the one chosen.
    app.wait_for_within("Te oigo bien", Duration::from_secs(10))?;
    Ok(())
}

#[component]
fn Window() -> impl IntoElement {
    tiro::ui::dashboard::dashboard(tiro::app::start())
}

fn models_of_the_window() -> Headless {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    app.wait_for("Modelos").unwrap();
    app.press("Modelos").unwrap();
    app.wait_for("GPU dedicada · Radeon de prueba").unwrap();
    app
}

/// Puts a part's files on disk, as a download leaves them.
fn install(home: &Path, part: tiro_engine::types::VoicePart) {
    let models = tiro_engine::manifest::models_dir(home);
    std::fs::create_dir_all(&models).unwrap();
    for file in tiro_engine::manifest::files(part) {
        std::fs::write(models.join(file.name), b"").unwrap();
    }
}

#[test]
fn the_window_asks_whether_to_keep_the_fast_polish_when_moving_to_quality() -> Result<(), String> {
    use tiro_engine::types::VoicePart::{Polish, Speech};
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 24560 }));
    install(&home, Speech);
    install(&home, Polish);
    let mut app = models_of_the_window();
    assert!(app.shows("Modo · Rápido") && app.shows("Cambiar a Máxima calidad"));
    // Turned down first: nothing changes.
    app.on_dialog(|_| nsh_testing::DialogAnswer::Press("Cancelar".to_owned()));
    app.press("Cambiar a Máxima calidad")?;
    std::thread::sleep(Duration::from_millis(300));
    assert!(!settings(&home).best_quality);
    app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("¿Cambiar a Máxima calidad?"));
        assert!(dialog.message.as_deref().is_some_and(|d| d.contains("Se descargan 8,5 GB") && d.contains("(5,1 GB)")));
        nsh_testing::DialogAnswer::Press("Cambiar y conservar".to_owned())
    });
    app.press("Cambiar a Máxima calidad")?;
    app.wait_until("the mode is kept", Duration::from_secs(2), |_| settings(&home).best_quality)?;
    app.wait_for("Modo · Máxima calidad")?;
    // The switch brings the quality models down by itself; the fast polish stays.
    assert!(app.shows("Cambiar a Rápido") && !app.shows("Descargar · 8,5 GB"));
    assert!(tiro_engine::manifest::model_path(&home, Polish, "gemma").is_file());
    Ok(())
}

/// With nothing on disk there is nothing of the other mode to keep: the switch asks nothing
/// and brings the quality mode down whole, without the fast polish.
#[test]
fn the_window_offers_the_quality_mode_before_anything_is_there() -> Result<(), String> {
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 24560 }));
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<Window>())
    })
    .unwrap();
    // Without the voice the window asks for the models first; the owner may choose them.
    app.wait_for("Elegir qué modelos descargar")?;
    app.press("Elegir qué modelos descargar")?;
    app.wait_for("GPU dedicada · Radeon de prueba")?;
    app.press("Cambiar a Máxima calidad")?;
    app.wait_until("the mode is kept", Duration::from_secs(2), |_| settings(&home).best_quality)?;
    app.wait_for("Modo · Máxima calidad")?;
    assert!(app.screen().dialogs().is_empty());
    assert!(!has(&app, "Gemma 4 E4B quita"));
    Ok(())
}

#[test]
fn the_window_keeps_the_quality_models_until_the_fast_polish_is_there() -> Result<(), String> {
    use tiro_engine::types::VoicePart::{Quality, Speech};
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 24560 }));
    tiro::settings::Settings { best_quality: true, ..spanish() }.save(&home.join("settings.json")).unwrap();
    install(&home, Speech);
    install(&home, Quality);
    let mut app = models_of_the_window();
    app.wait_for("Modo · Máxima calidad")?;
    app.wait_for("En el equipo · 8,5 GB")?;
    app.on_dialog(|_| nsh_testing::DialogAnswer::Press("Cambiar y borrar 8,5 GB".to_owned()));
    app.press("Cambiar a Rápido")?;
    app.wait_until("the mode is kept", Duration::from_secs(2), |_| !settings(&home).best_quality)?;
    // The fast polish is not there yet: without the quality models there would be none.
    std::thread::sleep(Duration::from_millis(300));
    assert!(tiro_engine::manifest::model_path(&home, Quality, "cohere").is_file());
    Ok(())
}

#[test]
fn the_window_removes_the_models_of_the_mode_left_when_asked() -> Result<(), String> {
    use tiro_engine::types::VoicePart::{Polish, Quality, Speech};
    let (_one, home) = home(serde_json::json!({ "gpu": "Radeon de prueba", "gpu_mib": 24560 }));
    tiro::settings::Settings { best_quality: true, ..spanish() }.save(&home.join("settings.json")).unwrap();
    for part in [Speech, Polish, Quality] {
        install(&home, part);
    }
    let mut app = models_of_the_window();
    app.wait_for("Modo · Máxima calidad")?;
    app.on_dialog(|dialog| {
        assert!(dialog.message.as_deref().is_some_and(|d| d.contains("el cambio es inmediato")));
        nsh_testing::DialogAnswer::Press("Cambiar y borrar 8,5 GB".to_owned())
    });
    app.press("Cambiar a Rápido")?;
    let cohere = tiro_engine::manifest::model_path(&home, Quality, "cohere");
    app.wait_until("the quality models are gone", Duration::from_secs(5), |_| !cohere.is_file())?;
    assert!(tiro_engine::manifest::model_path(&home, Speech, "parakeet").is_file());
    app.wait_for("Modo · Rápido")?;
    Ok(())
}
