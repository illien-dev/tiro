use tiro_engine::types::VoiceFailure;
use tiro_engine::transcribe::{
    backends, discrete_gpu, language_tag, pick_language, speech_threads, speech_threads_of, stream_threads,
    threads, threads_of, usable_cpus,
    Device, DeviceType, Runtime,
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
fn the_threads_are_the_cpus_the_process_may_use_up_to_sixteen() {
    // Measured on eight cores of sixteen threads: the final pass at 32 times real time with
    // 16 threads against 22 with 8, the polish 14 % sooner; on four cores, 8 beat 4 for both.
    // On sixteen cores, 32 threads were slower than 16 for both (the final pass six times).
    assert_eq!(threads_of(4), 4);
    assert_eq!(threads_of(8), 8);
    assert_eq!(threads_of(16), 16);
    assert_eq!(threads_of(32), 16);
    assert_eq!(threads_of(0), 1);
    assert_eq!(threads(), threads_of(usable_cpus()));
}

#[test]
fn the_speech_models_leave_cpus_to_the_other_programs() {
    // Measured beside a program at work on a quarter of the CPUs. Four cores: the final text
    // 6.7 and 17.7 s after the stop with 8 threads, 0.6 s with 6, and the other program got
    // 47 % of its work done against 91 %. Eight cores: 23.2 s with 16 threads, 1.3 s with
    // 14. Two cores: a frame in fifteen of a program in use came late with 4 threads, one
    // in a hundred with 3. Alone, the text came as soon with either count.
    assert_eq!(speech_threads_of(2), 2);
    assert_eq!(speech_threads_of(4), 3);
    assert_eq!(speech_threads_of(8), 6);
    assert_eq!(speech_threads_of(12), 10);
    assert_eq!(speech_threads_of(16), 14);
    assert_eq!(speech_threads_of(32), 16);
    assert_eq!(speech_threads_of(0), 1);
    assert_eq!(speech_threads(), speech_threads_of(usable_cpus()));
}

#[test]
fn the_cpus_counted_are_those_the_process_is_allowed() {
    // More threads than CPUs to run them on is the worst case: 16 threads on 8 CPUs made
    // the final pass ten times slower. A process kept to some CPUs counts those alone.
    let all = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    assert!((1..=all).contains(&usable_cpus()));
}

#[test]
fn the_live_stream_takes_eight_threads_at_most() {
    // Its blocks are 160 ms of audio: with 16 threads its mean time is no better and its
    // worst is (230 ms against 83).
    assert_eq!(stream_threads(16), 8);
    assert_eq!(stream_threads(4), 4);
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

/// A Mac has no card of its own: the chip's GPU, which Metal names, takes the models a
/// dedicated card takes elsewhere, whichever of the two kinds of GPU the backend calls it.
#[test]
fn an_apple_chips_own_gpu_takes_the_final_pass() {
    let devices = [device("cpu", DeviceType::Cpu), device("metal", DeviceType::IntegratedGpu)];
    assert_eq!(discrete_gpu(&devices), Some(1));
    assert_eq!(discrete_gpu(&[device("metal", DeviceType::Gpu)]), Some(0));
}

#[test]
fn the_gpu_backend_asked_for_is_metal_on_a_mac_and_vulkan_elsewhere() {
    assert_eq!(backends(false, false), 0x1);
    assert_eq!(backends(false, true), 0x1);
    assert_eq!(backends(true, false), 0x1 | 0x4);
    assert_eq!(backends(true, true), 0x1 | 0x2);
}
