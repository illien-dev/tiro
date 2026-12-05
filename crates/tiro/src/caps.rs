//! Caps Lock dictates, on Windows: two taps start a dictation and one more ends it; held, it
//! dictates until it is let go. Neither touches the capitals: Tiro takes every Caps Lock the
//! keyboard sends, and gives back a lone tap that was not a dictation, a moment late.
//! [`Caps`] decides, pure, so the tests drive it by hand; the hook ([`install`]) only passes
//! the key on, with Shift (a dictation without the polish).

/// A press held this long is a hold: it dictates until it is let go.
pub const HOLD_MS: u64 = 300;
/// The longest gap between the two taps that start a dictation.
pub const DOUBLE_MS: u64 = 300;

/// What the app does after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Nothing,
    /// Start a dictation (`raw`: without the polish); `hold`: it lasts while the key is held.
    Start { raw: bool, hold: bool },
    /// End the dictation going on: its text is made.
    Stop,
    /// Give the system the tap Tiro took: the capitals switch as usual.
    Tap,
    /// Call [`Caps::expire`] with this number after this many milliseconds.
    Wait(u64, u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Rest,
    /// The first press, down: a hold once it lasts [`HOLD_MS`].
    Pressed { seq: u64, raw: bool },
    /// The first tap, over: a second one within [`DOUBLE_MS`] starts the dictation.
    Released { seq: u64, raw: bool },
    /// Down, and already used (the second tap, the press that stopped): its release is nothing.
    Used,
    /// Held, dictating: its release ends the dictation.
    Holding,
}

#[derive(Debug)]
pub struct Caps {
    state: State,
    seq: u64,
}

impl Default for Caps {
    fn default() -> Self {
        Caps { state: State::Rest, seq: 0 }
    }
}

impl Caps {
    /// Caps Lock went down (`shift` held with it); `recording`: a dictation is going on.
    pub fn down(&mut self, shift: bool, recording: bool) -> Out {
        match self.state {
            // The keyboard repeats a key held down.
            State::Pressed { .. } | State::Used | State::Holding => Out::Nothing,
            State::Rest if recording => {
                self.state = State::Used;
                Out::Stop
            }
            State::Rest => {
                self.seq += 1;
                self.state = State::Pressed { seq: self.seq, raw: shift };
                Out::Wait(self.seq, HOLD_MS)
            }
            State::Released { raw, .. } => {
                self.state = State::Used;
                Out::Start { raw, hold: false }
            }
        }
    }

    /// Caps Lock came up.
    pub fn up(&mut self, recording: bool) -> Out {
        match self.state {
            State::Pressed { raw, .. } => {
                self.seq += 1;
                self.state = State::Released { seq: self.seq, raw };
                Out::Wait(self.seq, DOUBLE_MS)
            }
            State::Holding => {
                self.state = State::Rest;
                if recording { Out::Stop } else { Out::Nothing }
            }
            State::Used => {
                self.state = State::Rest;
                Out::Nothing
            }
            State::Rest | State::Released { .. } => Out::Nothing,
        }
    }

    /// The wait `seq` asked for is over: a press still down is a hold, a lone tap goes back.
    pub fn expire(&mut self, seq: u64) -> Out {
        match self.state {
            State::Pressed { seq: s, raw } if s == seq => {
                self.state = State::Holding;
                Out::Start { raw, hold: true }
            }
            State::Released { seq: s, .. } if s == seq => {
                self.state = State::Rest;
                Out::Tap
            }
            _ => Out::Nothing,
        }
    }
}

#[cfg(windows)]
mod sys {
    use crate::engine::Msg;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CAPITAL,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, SetWindowsHookExW, WH_KEYBOARD_LL,
        WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
    }

    static TX: OnceLock<Sender<Msg>> = OnceLock::new();
    /// Caps Lock dictates: off, the hook lets every key by.
    pub static ON: AtomicBool = AtomicBool::new(false);
    /// Caps Lock is down: the keyboard's repeats are the same press.
    static HELD: AtomicBool = AtomicBool::new(false);
    /// The press down now went down with Ctrl, Alt or Win: it is the system's, up to its
    /// release, whatever is held while it repeats.
    static PASSING: AtomicBool = AtomicBool::new(false);

    fn down(vk: u16) -> bool {
        // SAFETY: a key state query.
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Runs on the hook's thread for every key: it decides only whether Tiro takes it, and
    /// is quick, or Windows drops the hook.
    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && ON.load(Ordering::Relaxed) {
            // SAFETY: for WH_KEYBOARD_LL, lparam points at a KBDLLHOOKSTRUCT.
            let k = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            if k.vkCode == VK_CAPITAL as u32 && k.flags & LLKHF_INJECTED == 0 {
                let msg = wparam as u32;
                let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let released = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                if pressed && !HELD.swap(true, Ordering::Relaxed) {
                    let chord = [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down);
                    PASSING.store(chord, Ordering::Relaxed);
                }
                if released {
                    HELD.store(false, Ordering::Relaxed);
                }
                if !PASSING.load(Ordering::Relaxed) && (pressed || released) {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(Msg::Caps { down: pressed, shift: down(VK_SHIFT) });
                    }
                    return 1;
                }
            }
        }
        // SAFETY: passes the key on, as every hook must.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    /// Starts the hook on a thread of its own; `false` when Windows refused it.
    pub fn install(tx: Sender<Msg>) -> bool {
        static HOOKED: OnceLock<bool> = OnceLock::new();
        *HOOKED.get_or_init(|| hook_thread(tx))
    }

    fn hook_thread(tx: Sender<Msg>) -> bool {
        let _ = TX.set(tx);
        let (ok_tx, ok_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: a hook procedure of this module, and a message loop on the thread that
            // set it, which a low-level hook needs.
            unsafe {
                let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0);
                let _ = ok_tx.send(!h.is_null());
                if h.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            }
        });
        ok_rx.recv().unwrap_or(false)
    }

    /// One Caps Lock, down and up, marked as sent by a program, so the hook lets it by.
    pub fn tap() {
        let key = |up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VK_CAPITAL, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
            },
        };
        let inputs = [key(false), key(true)];
        // SAFETY: a valid array of keyboard inputs.
        unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    }
}

/// Starts taking Caps Lock (once) and turns it on or off; `false` when the system refused
/// the hook. Elsewhere than Windows Caps Lock is never taken.
pub fn enable(tx: std::sync::mpsc::Sender<crate::engine::Msg>, on: bool) -> bool {
    #[cfg(windows)]
    {
        use std::sync::atomic::Ordering;
        let ok = !on || sys::install(tx);
        sys::ON.store(on && ok, Ordering::Relaxed);
        ok
    }
    #[cfg(not(windows))]
    {
        let _ = (tx, on);
        false
    }
}

/// Gives the system back a Caps Lock tap Tiro took.
pub fn tap() {
    #[cfg(windows)]
    sys::tap();
}
