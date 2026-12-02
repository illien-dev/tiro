//! What the owner hears of a dictation: a short tone when it starts and when it stops, and
//! the speakers muted while it lasts, so what plays does not reach the microphone. Both are
//! off unless the owner turns them on.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
}

/// Tiro muted the speakers and has not given them back.
static MUTED: AtomicBool = AtomicBool::new(false);

/// Plays `cue` without waiting for it.
pub fn play(cue: Cue) {
    sys::play(cue)
}

/// Whether the speakers are muted; `None` when the sound system does not say.
pub fn muted() -> Option<bool> {
    sys::muted()
}

/// Mutes the speakers unless they are muted already; off the UI thread, it asks the sound
/// system.
pub fn mute() {
    std::thread::spawn(|| {
        if sys::muted() == Some(false) && sys::set_muted(true) {
            MUTED.store(true, Ordering::SeqCst);
        }
    });
}

/// Gives the speakers back if Tiro muted them: what the owner had muted stays muted.
pub fn unmute() {
    if MUTED.swap(false, Ordering::SeqCst) {
        std::thread::spawn(|| sys::set_muted(false));
    }
}

/// A tone that glides from `from` to `to` hertz in `ms` milliseconds, as a WAV file in
/// memory: quiet, with soft edges, so it is a tick and not a beep.
#[cfg(windows)]
fn tone(from: f32, to: f32, ms: u32) -> Vec<u8> {
    const RATE: u32 = 22_050;
    let n = RATE * ms / 1000;
    let data = n * 2;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        phase += std::f32::consts::TAU * (from + (to - from) * t) / RATE as f32;
        let edge = (t * 8.0).min((1.0 - t) * 4.0).min(1.0);
        b.extend(((phase.sin() * edge * 0.18 * 32_767.0) as i16).to_le_bytes());
    }
    b
}

#[cfg(windows)]
mod sys {
    use super::{tone, Cue};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use windows_sys::core::GUID;
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

    pub fn play(cue: Cue) {
        static TONES: OnceLock<[Vec<u8>; 2]> = OnceLock::new();
        let tones = TONES.get_or_init(|| [tone(660.0, 880.0, 90), tone(880.0, 620.0, 110)]);
        let wav = &tones[cue as usize];
        // SAFETY: the sound is a whole WAV file that lives as long as the process, as a sound
        // played from memory without waiting must.
        unsafe {
            PlaySoundW(wav.as_ptr().cast(), null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }

    const MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
    const IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
    const IAUDIO_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);

    /// The method at `index` of the COM object `this`.
    unsafe fn method<F: Copy>(this: *mut c_void, index: usize) -> F {
        // SAFETY: a COM object starts with a pointer to its table of methods; the caller
        // names the method's own index and type.
        unsafe { std::mem::transmute_copy(&*(*(this as *const *const *const c_void)).add(index)) }
    }

    unsafe fn release(this: *mut c_void) {
        if !this.is_null() {
            // SAFETY: `Release` is every COM object's third method.
            unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(this, 2)(this) };
        }
    }

    /// Runs `f` on the volume control of the speakers in use (`IAudioEndpointVolume`).
    /// `windows-sys` carries no COM interface, so the three it takes are called by their
    /// place in each object's table, as the headers declare them.
    fn with_volume<T>(f: impl FnOnce(*mut c_void) -> Option<T>) -> Option<T> {
        type GetDefault = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
        type Activate =
            unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32;
        // SAFETY: COM is started for this thread and ended on it; every object got is
        // released; each call follows its declared signature.
        unsafe {
            let started = CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0;
            let (mut all, mut device, mut volume) = (null_mut(), null_mut(), null_mut());
            let mut out = None;
            if CoCreateInstance(&MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IMM_DEVICE_ENUMERATOR, &mut all) >= 0
                // eRender, eMultimedia.
                && method::<GetDefault>(all, 4)(all, 0, 1, &mut device) >= 0
                && method::<Activate>(device, 3)(device, &IAUDIO_ENDPOINT_VOLUME, CLSCTX_ALL, null(), &mut volume) >= 0
            {
                out = f(volume);
            }
            release(volume);
            release(device);
            release(all);
            if started {
                CoUninitialize();
            }
            out
        }
    }

    pub fn muted() -> Option<bool> {
        type GetMute = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
        with_volume(|v| {
            let mut muted = 0;
            // SAFETY: `GetMute` is the interface's sixteenth method.
            (unsafe { method::<GetMute>(v, 15)(v, &mut muted) } >= 0).then_some(muted != 0)
        })
    }

    pub fn set_muted(on: bool) -> bool {
        type SetMute = unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32;
        // SAFETY: `SetMute` is the interface's fifteenth method.
        with_volume(|v| (unsafe { method::<SetMute>(v, 14)(v, on as i32, null()) } >= 0).then_some(())).is_some()
    }
}

#[cfg(target_os = "macos")]
mod sys {
    //! Written for the macOS build; not yet compiled or run on a Mac.
    use super::Cue;
    use std::process::Command;

    /// No tone here yet.
    pub fn play(_cue: Cue) {}

    fn script(source: &str) -> Option<String> {
        let out = Command::new("osascript").arg("-e").arg(source).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    pub fn muted() -> Option<bool> {
        script("output muted of (get volume settings)").map(|s| s == "true")
    }

    pub fn set_muted(on: bool) -> bool {
        script(&format!("set volume output muted {on}")).is_some()
    }
}
