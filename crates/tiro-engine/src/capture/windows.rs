//! The microphone through `cpal` (WASAPI on Windows, CoreAudio on macOS): the only place
//! that touches the sound system.

use super::{Capture, OnBlock, OnError};
use crate::audio::Resampler;
use crate::engine::EngineError;
use crate::types::VoiceFailure;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

/// `E_ACCESSDENIED` (and the Win32 `ERROR_ACCESS_DENIED` it wraps) as Windows prints it in an
/// I/O error ("... (os error -2147024891)"), the same in every display language.
const ACCESS_DENIED: [&str; 3] = ["os error -2147024891", "0x80070005", "(os error 5)"];

/// What the owner is told when a stream cannot be built: no device is `NoMicrophone`, and a
/// refusal by the system's privacy settings is `MicrophoneDenied`. WASAPI's access-denied
/// reaches cpal 0.18 as an unclassified backend error, so its code is read in the message.
pub fn failure_for(err: &cpal::Error) -> VoiceFailure {
    match err.kind() {
        ErrorKind::DeviceNotAvailable => VoiceFailure::NoMicrophone,
        ErrorKind::PermissionDenied => VoiceFailure::MicrophoneDenied,
        _ => {
            let message = err.message().unwrap_or_default().to_ascii_lowercase();
            if ACCESS_DENIED.iter().any(|code| message.contains(code)) {
                VoiceFailure::MicrophoneDenied
            } else {
                VoiceFailure::Other
            }
        }
    }
}

/// Whether a stream error ends the stream. A glitch (`Xrun`), a reroute to another default
/// device (`DeviceChanged`, the stream keeps running) and a refused real-time promotion do not.
pub fn is_fatal(err: &cpal::Error) -> bool {
    !matches!(
        err.kind(),
        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
    )
}

fn engine_error(err: &cpal::Error) -> EngineError {
    EngineError {
        failure: failure_for(err),
        message: format!("microphone: {err}"),
    }
}

fn no_microphone(message: String) -> EngineError {
    EngineError {
        failure: VoiceFailure::NoMicrophone,
        message,
    }
}

/// The system's microphone. The stream lives on a thread of its own, which sleeps until
/// [`Capture::close`]; WASAPI calls `on_block` from its own thread.
#[derive(Default)]
pub struct Microphone {
    stop: Option<mpsc::Sender<()>>,
    owner: Option<JoinHandle<()>>,
}

impl Microphone {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Capture for Microphone {
    fn open(
        &mut self,
        device: Option<&str>,
        on_block: OnBlock,
        on_error: OnError,
    ) -> Result<(), EngineError> {
        self.close();
        let device = device.map(str::to_string);
        let (opened, result) = mpsc::sync_channel::<Result<(), EngineError>>(1);
        let (stop, stopped) = mpsc::channel::<()>();
        let owner = std::thread::spawn(move || {
            let stream = match build(device.as_deref(), on_block, on_error) {
                Ok(stream) => stream,
                Err(e) => {
                    let _ = opened.send(Err(e));
                    return;
                }
            };
            if let Err(e) = stream.play() {
                let _ = opened.send(Err(engine_error(&e)));
                return;
            }
            let _ = opened.send(Ok(()));
            // Blocks until close() drops the sender; dropping the stream then stops it.
            let _ = stopped.recv();
            drop(stream);
        });
        match result.recv() {
            Ok(Ok(())) => {
                self.stop = Some(stop);
                self.owner = Some(owner);
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = owner.join();
                Err(e)
            }
            Err(_) => {
                let _ = owner.join();
                Err(EngineError {
                    failure: VoiceFailure::Other,
                    message: "the microphone thread ended".into(),
                })
            }
        }
    }

    fn close(&mut self) {
        self.stop = None;
        if let Some(owner) = self.owner.take() {
            let _ = owner.join();
        }
    }

    fn devices() -> Vec<String> {
        let host = cpal::default_host();
        match host.input_devices() {
            Ok(devices) => devices
                .filter_map(|d| d.description().ok().map(|d| d.name().to_string()))
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.close();
    }
}

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_string())
}

/// The microphone to open: the one named, else another that is there now
/// ([`super::pick_device`]). No input device at all is `NoMicrophone`, at once.
fn find_device(name: Option<&str>) -> Result<cpal::Device, EngineError> {
    let host = cpal::default_host();
    let mut devices: Vec<(String, cpal::Device)> = host
        .input_devices()
        .map_err(|e| engine_error(&e))?
        .filter_map(|d| device_name(&d).map(|n| (n, d)))
        .collect();
    let names: Vec<String> = devices.iter().map(|(n, _)| n.clone()).collect();
    let default = host.default_input_device().as_ref().and_then(device_name);
    let Some(i) = super::pick_device(&names, name, default.as_deref()) else {
        return Err(no_microphone("this computer has no microphone".into()));
    };
    let (picked, device) = devices.swap_remove(i);
    // The system's default is opened as cpal's default: that stream follows Windows to
    // another default device (`DeviceChanged`), which a device opened by name does not.
    let device = match (name, &default) {
        (None, _) => host.default_input_device().unwrap_or(device),
        (Some(_), Some(default)) if *default == picked && name != Some(picked.as_str()) => {
            host.default_input_device().unwrap_or(device)
        }
        _ => device,
    };
    match name {
        Some(name) if name != picked => {
            eprintln!("tiro-engine: no microphone named {name:?}; listening to {picked:?}")
        }
        _ => eprintln!("tiro-engine: listening to {picked:?}"),
    }
    Ok(device)
}

fn build(
    device: Option<&str>,
    on_block: OnBlock,
    on_error: OnError,
) -> Result<cpal::Stream, EngineError> {
    let device = find_device(device)?;
    let supported = device
        .default_input_config()
        .map_err(|e| engine_error(&e))?;
    let config = supported.config();
    match supported.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, config, on_block, on_error),
        SampleFormat::I16 => stream::<i16>(&device, config, on_block, on_error),
        SampleFormat::I32 => stream::<i32>(&device, config, on_block, on_error),
        SampleFormat::U16 => stream::<u16>(&device, config, on_block, on_error),
        SampleFormat::I8 => stream::<i8>(&device, config, on_block, on_error),
        SampleFormat::U8 => stream::<u8>(&device, config, on_block, on_error),
        other => Err(EngineError {
            failure: VoiceFailure::Other,
            message: format!("microphone sample format {other} is not supported"),
        }),
    }
}

fn stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut on_block: OnBlock,
    on_error: OnError,
) -> Result<cpal::Stream, EngineError>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    // One resampler for the stream: it carries its position across WASAPI's buffers and turns
    // non-finite samples into silence. Both buffers are reused from one callback to the next.
    let mut resampler = Resampler::new(config.channels, config.sample_rate);
    let mut floats: Vec<f32> = Vec::new();
    // A fatal error is told once, and the audio stops there even if WASAPI calls again.
    let dead = Arc::new(AtomicBool::new(false));
    let dead_data = dead.clone();
    let mut on_error = Some(on_error);
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                if dead_data.load(Ordering::Acquire) {
                    return;
                }
                floats.clear();
                floats.extend(data.iter().map(|s| f32::from_sample_(*s)));
                let block = resampler.push(&floats);
                if !block.is_empty() {
                    on_block(block);
                }
            },
            move |e| {
                eprintln!("tiro-engine: microphone: {e}");
                if is_fatal(&e) && !dead.swap(true, Ordering::AcqRel) {
                    if let Some(mut tell) = on_error.take() {
                        tell(engine_error(&e));
                    }
                }
            },
            None,
        )
        .map_err(|e| engine_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_for_maps_device_not_available() {
        let err = cpal::Error::new(ErrorKind::DeviceNotAvailable);
        assert_eq!(failure_for(&err), VoiceFailure::NoMicrophone);
    }

    #[test]
    fn failure_for_maps_access_denied() {
        let err = cpal::Error::with_message(
            ErrorKind::BackendError,
            "Acceso denegado. (os error -2147024891)",
        );
        assert_eq!(failure_for(&err), VoiceFailure::MicrophoneDenied);
        let err = cpal::Error::new(ErrorKind::PermissionDenied);
        assert_eq!(failure_for(&err), VoiceFailure::MicrophoneDenied);
    }

    #[test]
    fn only_stream_ending_errors_are_fatal() {
        for kind in [
            ErrorKind::DeviceNotAvailable,
            ErrorKind::StreamInvalidated,
            ErrorKind::PermissionDenied,
            ErrorKind::BackendError,
            ErrorKind::Other,
        ] {
            assert!(is_fatal(&cpal::Error::new(kind)), "{kind:?}");
        }
        for kind in [
            ErrorKind::Xrun,
            ErrorKind::DeviceChanged,
            ErrorKind::RealtimeDenied,
        ] {
            assert!(!is_fatal(&cpal::Error::new(kind)), "{kind:?}");
        }
    }

    #[test]
    fn failure_for_maps_anything_else_to_other() {
        let err = cpal::Error::with_message(ErrorKind::BackendError, "boom (os error 87)");
        assert_eq!(failure_for(&err), VoiceFailure::Other);
        assert_eq!(
            failure_for(&cpal::Error::new(ErrorKind::DeviceBusy)),
            VoiceFailure::Other
        );
    }
}
