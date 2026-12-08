//! Runs Tiro on the machine's own backend (`cargo run`); `nsh run` and `nsh package` build
//! their own runner from `nsh.json`.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

/// `nsh.json`'s `capabilities`, which `cargo run` does not read.
const CAPABILITIES: &str = r#"{"application":true,"clipboard":true,"windows":{"overlay":true}}"#;
/// `nsh.json`'s `theme`, which `cargo run` does not read either.
const THEME: &str = include_str!("../theme.json");

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    // The installer, or the uninstaller: Tiro's own windows, without the app.
    #[cfg(target_os = "windows")]
    if let Some(mode) = tiro::installer::start(std::env::args().skip(1).collect()) {
        let root = match mode {
            tiro::installer::Mode::Install => platform::Root::of::<tiro::ui::installer::Installer>(),
            // The look Tiro wears, as its notice did.
            tiro::installer::Mode::Update(_) => platform::Root::of::<tiro::ui::installer::Updater>()
                .appearance(tiro::app::saved_appearance())
                .capabilities_json(tiro::installer::UPDATER_CAPABILITIES),
            _ => platform::Root::of::<tiro::ui::installer::Uninstaller>(),
        };
        return platform::run_app(
            platform::AppSource::Rust(root.app_id("dev.tiro.setup").tokens(nsh_base::tokens_of(Some(THEME)).expect("theme.json"))),
            platform::AppOptions {
                title: "Tiro".to_owned(),
                app_id: "dev.tiro.setup".to_owned(),
                limits: platform::Limits::standalone(),
                ..Default::default()
            },
        );
    }
    // With the start as administrator on, this start may end here and the elevated one go on.
    tiro::elevate::at_start();
    platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<tiro::App>()
                .app_id("dev.tiro.app")
                .tokens(nsh_base::tokens_of(Some(THEME)).expect("theme.json"))
                .appearance(tiro::app::saved_appearance())
                .capabilities_json(CAPABILITIES),
        ),
        platform::AppOptions {
            title: "Tiro".to_owned(),
            #[cfg(target_os = "windows")]
            app_id: "dev.tiro.app".to_owned(),
            #[cfg(target_os = "windows")]
            single_instance: true,
            // An app on its own (not a module embedded in another), which may register itself
            // to start with the system.
            limits: platform::Limits::standalone(),
            #[cfg(target_os = "windows")]
            login_item: true,
            // A menu bar app: no Dock icon.
            #[cfg(target_os = "macos")]
            activation_policy: platform::ActivationPolicy::Accessory,
            icon: std::env::current_exe()
                .ok()
                .and_then(|e| Some(e.parent()?.join("tiro.ico")))
                .filter(|p| p.is_file()),
            size: (960, 640),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
compile_error!("Tiro runs on Windows and macOS.");
