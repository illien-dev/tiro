//! The interface's own CPU and memory with its real windows, phase by phase: at rest, dictating,
//! finishing, and the dashboard opening and open. Windows only. It shows Tiro's windows for a
//! minute and a half (`TIRO_BENCH_SHORT` set: half a minute) and prints the cycles of each phase.
//! With `TIRO_BENCH_BEHIND` set the dashboard is as the app's behind another window.
//! With `TIRO_BENCH_AGAIN` set to a number it dictates that many times more and prints the
//! memory after each, in place of the dashboard's phases.
//! Run it with `TIRO_HOME` set to a folder holding a `settings.json` with `first_run_done`, and
//! `TIRO_ENGINE` to a path that is not there, so that no model is loaded:
//! `cargo run --release -p tiro --example ui_bench`.

#[cfg(windows)]
fn main() -> impl std::process::Termination {
    bench::run()
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod bench {
    use nsh_core::desktop::{
        QuitMode, WindowAttributes, WindowKind, WindowPointerEvents, WindowPosition,
    };
    use nsh_core::element::desktop::{quit, set_quit_mode, window};
    use nsh_core::prelude::*;
    use nsh_platform_windows as platform;
    use std::time::Duration;
    use tiro::dictation::Phase;
    use tiro::ui;
    use tiro_engine::wire::BANDS;

    const CAPABILITIES: &str = r#"{"application":true,"clipboard":true,"windows":{"overlay":true}}"#;
    const THEME: &str = include_str!("../theme.json");

    #[repr(C)]
    #[derive(Default)]
    struct MemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn QueryProcessCycleTime(process: *mut core::ffi::c_void, cycles: *mut u64) -> i32;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut MemoryCounters,
            size: u32,
        ) -> i32;
        fn GetProcessHandleCount(process: *mut core::ffi::c_void, count: *mut u32) -> i32;
    }

    fn cycles() -> u64 {
        let mut c = 0;
        // SAFETY: the pseudo handle of this process and an out-pointer to a local.
        unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut c) };
        c
    }

    /// Private bytes, working set and handles of this process.
    fn memory() -> String {
        let mut m = MemoryCounters {
            cb: size_of::<MemoryCounters>() as u32,
            ..Default::default()
        };
        let mut handles = 0;
        // SAFETY: the pseudo handle of this process and out-pointers to locals of the sizes told.
        unsafe {
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb);
            GetProcessHandleCount(GetCurrentProcess(), &mut handles);
        }
        format!(
            "private {:.1} MB, working set {:.1} MB, handles {handles}",
            m.private_usage as f64 / 1048576.0,
            m.working_set_size as f64 / 1048576.0
        )
    }

    struct Meter(u64, std::time::Instant);

    impl Meter {
        fn start() -> Meter {
            Meter(cycles(), std::time::Instant::now())
        }

        /// The cycles spent since the start, in millions, and each second.
        fn say(&self, what: &str) {
            let mc = (cycles() - self.0) as f64 / 1e6;
            let s = self.1.elapsed().as_secs_f64();
            println!(
                "{what}: {mc:.1} Mcycles in {s:.1} s = {:.2} Mcycles/s",
                mc / s
            );
        }
    }

    /// A voice-like motion of the bands at tick `i` (one every 20 ms).
    fn bands_at(i: u32) -> [f32; BANDS] {
        let t = i as f32 * 0.02;
        std::array::from_fn(|b| {
            let syllable = (0.5 + 0.5 * (t * 9.0).sin()) * (0.5 + 0.5 * (t * 1.3).sin());
            (syllable * (0.55 + 0.45 * (t * (3.0 + b as f32) + b as f32).sin())).clamp(0.0, 1.0)
        })
    }

    #[component]
    pub fn Bench() -> impl IntoElement {
        set_quit_mode(QuitMode::Explicit);
        let app = tiro::app::start();
        let store = app.store;
        store.speech_installed.set(true);
        spawn(async move {
            let short = std::env::var_os("TIRO_BENCH_SHORT").is_some();
            timer(Duration::from_secs(3)).await;
            println!("at rest, after the start: {}", memory());
            println!("start-up: {:.1} Mcycles in all", cycles() as f64 / 1e6);
            let m = Meter::start();
            timer(Duration::from_secs(if short { 2 } else { 10 })).await;
            m.say("rest (the bar)");

            store.phase.set(Phase::Recording);
            timer(Duration::from_secs(1)).await;
            let m = Meter::start();
            let words = [
                "esto", "es", "una", "prueba", "de", "dictado", "para", "medir", "la", "interfaz",
            ];
            let mut said = String::new();
            for i in 0..(if short { 300_u32 } else { 500 }) {
                store.bands.set(bands_at(i));
                if i % 15 == 0 {
                    let word = words[(i / 15) as usize % words.len()];
                    store.live.set((said.clone(), word.to_string()));
                    said.push_str(word);
                    said.push(' ');
                }
                timer(Duration::from_millis(20)).await;
            }
            m.say("dictating (bands at 50 Hz, live text)");
            println!("while dictating: {}", memory());
            store.bands.set([0.0; BANDS]);
            store.live.set((String::new(), String::new()));
            store.phase.set(Phase::Finishing);
            let m = Meter::start();
            timer(Duration::from_secs(4)).await;
            m.say("finishing (the pill says so)");
            store.phase.set(Phase::Idle);
            timer(Duration::from_secs(2)).await;
            if let Some(n) = std::env::var("TIRO_BENCH_AGAIN").ok().and_then(|n| n.parse::<u32>().ok()) {
                println!("after dictation 1: {}", memory());
                for d in 2..=n + 1 {
                    store.phase.set(Phase::Recording);
                    let mut said = String::new();
                    // Other words and another length each time, as dictations are.
                    for i in 0..(150 + 7 * (d % 5)) {
                        store.bands.set(bands_at(i + d));
                        if i % 15 == 0 {
                            let word = words[(i / 15 + d * 3) as usize % words.len()];
                            store.live.set((said.clone(), word.to_string()));
                            said.push_str(word);
                            said.push(' ');
                        }
                        timer(Duration::from_millis(20)).await;
                    }
                    store.bands.set([0.0; BANDS]);
                    store.live.set((String::new(), String::new()));
                    store.phase.set(Phase::Finishing);
                    timer(Duration::from_secs(1)).await;
                    store.phase.set(Phase::Idle);
                    timer(Duration::from_secs(2)).await;
                    println!("after dictation {d}: {}", memory());
                }
                return quit();
            }
            if short {
                store.dashboard.set(true);
                timer(Duration::from_secs(3)).await;
                let m = Meter::start();
                timer(Duration::from_secs(5)).await;
                m.say("dashboard open, nothing moving");
                println!("at the end: {}", memory());
                return quit();
            }

            for n in 1..=5 {
                let m = Meter::start();
                store.dashboard.set(true);
                timer(Duration::from_millis(1500)).await;
                m.say(&format!("dashboard opens ({n})"));
                store.dashboard.set(false);
                timer(Duration::from_millis(700)).await;
            }
            println!("after the dashboard closed: {}", memory());
            store.dashboard.set(true);
            timer(Duration::from_secs(3)).await;
            println!("dashboard open: {}", memory());
            let m = Meter::start();
            timer(Duration::from_secs(10)).await;
            m.say("dashboard open, nothing moving");
            store.dashboard.set(false);
            timer(Duration::from_secs(3)).await;
            println!("at rest, at the end: {}", memory());
            let m = Meter::start();
            timer(Duration::from_secs(10)).await;
            m.say("rest again (the bar)");
            quit();
        });

        // Neither window takes the focus: whoever is at the keyboard keeps it.
        let quiet = || {
            let mut attrs = WindowAttributes::default();
            attrs.pointer_events = Some(WindowPointerEvents::Auto);
            attrs.focusable = Some(false);
            attrs.activate = Some(false);
            attrs
        };
        let (d, o) = (app.clone(), app.clone());
        view()
            .child(
                window()
                    .id("dashboard")
                    .title("Tiro (bench)")
                    .default_size(size(px(960.0), px(640.0)))
                    .open(move || store.dashboard.get())
                    .attributes(quiet())
                    .content(move || {
                    // As the app's dashboard: its endless motions rest behind another window.
                    if std::env::var_os("TIRO_BENCH_BEHIND").is_some() {
                        provide_context(ui::widgets::RestsBehind);
                    }
                    view().flex_1().child(ui::dashboard::dashboard(d.clone()))
                }),
            )
            .child(
                window()
                    .id("overlay")
                    .kind(WindowKind::Overlay)
                    .default_size(size(px(ui::overlay::REST_W), px(ui::overlay::REST_H)))
                    .default_position(
                        match ui::overlay::frame(ui::overlay::REST_W, ui::overlay::REST_H) {
                            Some(f) => WindowPosition::At(point(
                                f.x.unwrap_or_default(),
                                f.y.unwrap_or_default(),
                            )),
                            None => WindowPosition::Center,
                        },
                    )
                    .open(|| true)
                    .attributes(quiet())
                    .content(move || {
                        let o = o.clone();
                        ui::in_language(store, move || ui::overlay::overlay(o.clone()))
                    }),
            )
    }

    pub fn run() -> impl std::process::Termination {
        platform::run_app(
            platform::AppSource::Rust(
                platform::Root::of::<Bench>()
                    .app_id("dev.tiro.bench")
                    .tokens(nsh_base::tokens_of(Some(THEME)).expect("theme.json"))
                    .capabilities_json(CAPABILITIES),
            ),
            platform::AppOptions {
                title: "Tiro bench".to_owned(),
                app_id: "dev.tiro.bench".to_owned(),
                limits: platform::Limits::standalone(),
                size: (960, 640),
                ..Default::default()
            },
        )
    }
}
