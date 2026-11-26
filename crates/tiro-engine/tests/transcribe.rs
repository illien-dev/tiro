use tiro_engine::types::VoiceFailure;
use tiro_engine::transcribe::{
    discrete_gpu, language_tag, pick_language, threads, Device, DeviceType, Runtime,
};
use tiro_engine::worker::GpuTrial;

fn langs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn pick_language_matches_exactly_first() {
    let supported = langs(&["en-US", "es-US", "es-ES"]);
    assert_eq!(
        pick_language(Some("es-ES"), &supported).as_deref(),
        Some("es-ES")
    );
}

#[test]
fn pick_language_maps_a_locale_to_a_short_code() {
    let supported = langs(&["en", "es", "de"]);
    assert_eq!(
        pick_language(Some("es-US"), &supported).as_deref(),
        Some("es")
    );
    assert_eq!(
        pick_language(Some("EN_us"), &supported).as_deref(),
        Some("en")
    );
}

#[test]
fn pick_language_maps_a_short_code_to_a_locale() {
    let supported = langs(&["en-US", "es-US"]);
    assert_eq!(
        pick_language(Some("es"), &supported).as_deref(),
        Some("es-US")
    );
}

#[test]
fn pick_language_falls_back_to_detection() {
    let supported = langs(&["en", "es"]);
    assert_eq!(pick_language(Some("ja"), &supported), None);
    assert_eq!(pick_language(Some(""), &supported), None);
    assert_eq!(pick_language(None, &supported), None);
}

#[test]
fn pick_language_with_no_declared_list_passes_nothing() {
    assert_eq!(pick_language(Some("es-US"), &[]), None);
}

#[test]
fn threads_are_eight_at_most() {
    let n = threads();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    assert_eq!(n, cores.min(8));
    assert!(n >= 1);
}

#[test]
fn a_runtime_without_its_library_is_models_missing() {
    let dir = tempfile::tempdir().unwrap();
    let err = Runtime::load(dir.path(), true).err().unwrap();
    assert_eq!(err.failure, VoiceFailure::ModelsMissing);
}

#[test]
fn language_tag_reads_a_trailing_locale() {
    assert_eq!(
        language_tag(" Crea un worktree nuevo. <es-ES>").as_deref(),
        Some("es-ES")
    );
    assert_eq!(
        language_tag(
            "Hello there <en-US>
"
        )
        .as_deref(),
        Some("en-US")
    );
    assert_eq!(language_tag("<zh-CN>").as_deref(), Some("zh-CN"));
}

#[test]
fn language_tag_ignores_text_without_one() {
    assert_eq!(language_tag("Hello there."), None);
    assert_eq!(language_tag(""), None);
    assert_eq!(language_tag("a <b> c"), None);
    assert_eq!(language_tag("use <Vec<u8>>"), None);
}

#[test]
fn language_tag_takes_the_last_one_anywhere() {
    // Nemotron closes a sentence with the tag; speech after the last full stop has none.
    assert_eq!(
        language_tag(" El hot reload en settings. <es-ES> Json revisa el file watcher").as_deref(),
        Some("es-ES")
    );
    assert_eq!(
        language_tag("Hello. <en-US> Hola. <es-ES> y algo").as_deref(),
        Some("es-ES")
    );
}

fn device(kind: &str, device_type: DeviceType) -> Device {
    Device {
        description: format!("{kind} device"),
        kind: kind.to_string(),
        device_type,
    }
}

#[test]
fn the_final_pass_takes_the_first_discrete_gpu() {
    let devices = [
        device("vulkan", DeviceType::IntegratedGpu),
        device("vulkan", DeviceType::Gpu),
        device("vulkan", DeviceType::Gpu),
        device("cpu", DeviceType::Cpu),
    ];
    assert_eq!(discrete_gpu(&devices), Some(1));
}

#[test]
fn with_no_discrete_gpu_the_final_pass_stays_on_the_cpu() {
    assert_eq!(discrete_gpu(&[]), None);
    let devices = [
        device("cpu", DeviceType::Cpu),
        device("vulkan", DeviceType::IntegratedGpu),
        device("accel", DeviceType::Other),
    ];
    assert_eq!(discrete_gpu(&devices), None);
}

#[test]
fn starts_on_the_gpu_that_never_finish_turn_it_off_and_a_finished_one_clears_them() {
    let home = tempfile::tempdir().unwrap();
    let trial = GpuTrial::new(home.path());
    // A start that finishes leaves nothing behind.
    assert!(trial.begin());
    trial.finished();
    assert!(!home.path().join("voice").join("gpu-trial").exists());
    // Starts that end before the models are loaded, as a driver that brings the worker down.
    for _ in 0..GpuTrial::LIMIT {
        assert!(trial.begin());
    }
    assert!(!trial.begin());
    trial.finished();
    assert!(
        !trial.begin(),
        "the CPU stays chosen until the file is removed"
    );
    std::fs::remove_file(home.path().join("voice").join("gpu-trial")).unwrap();
    assert!(trial.begin());
}
