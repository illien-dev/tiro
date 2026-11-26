//! Puts the text where the owner was typing: the window that had the focus when the shortcut
//! was pressed comes back to the front and gets the text pasted. Where that cannot be done
//! the text stays on the clipboard and the caller says so.

/// The app the text goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target(isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inserted {
    Pasted,
    /// On the clipboard only: no target, the target is gone, or the system refused.
    Copied,
    /// Not even the clipboard took it.
    Failed,
}

/// How long the pasted text stays on the clipboard before what was there comes back.
const RESTORE_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

/// The window (Windows) or app (macOS) that has the focus now, unless it is Tiro's own.
pub fn remember() -> Option<Target> {
    sys::foreground().map(Target)
}

/// What `target` is called: its window's title (Windows) or its app's name (macOS).
pub fn describe(target: Target) -> Option<String> {
    sys::describe(target.0).filter(|s| !s.trim().is_empty())
}

/// Pastes `text` into `target`, restoring the clipboard after; blocks for about half a
/// second, so call it off the UI thread.
pub fn insert(target: Option<Target>, text: &str) -> Inserted {
    let before = sys::clipboard_text();
    if !sys::set_clipboard_text(text) {
        return Inserted::Failed;
    }
    let Some(Target(t)) = target else {
        return Inserted::Copied;
    };
    // The review window closes as this starts, and the system then activates some other
    // window: let it, then bring the target back, and paste only while it is in front, so
    // the text never lands in a third app.
    std::thread::sleep(std::time::Duration::from_millis(150));
    let mut ready = false;
    for _ in 0..3 {
        if sys::bring_to_front(t) {
            std::thread::sleep(std::time::Duration::from_millis(80));
            if sys::is_front(t) {
                ready = true;
                break;
            }
        }
    }
    if !ready || !sys::paste_into(t) {
        return Inserted::Copied;
    }
    std::thread::sleep(RESTORE_AFTER);
    if let Some(before) = before {
        sys::set_clipboard_text(&before);
    }
    Inserted::Pasted
}

/// Puts `text` on the clipboard.
pub fn copy(text: &str) -> bool {
    sys::set_clipboard_text(text)
}

/// Called when the shortcut fires, its keys still held. Releasing Alt after Ctrl+Alt sends
/// the app in front (Notepad, browsers) to its menu bar, where the paste is lost; a Ctrl
/// released and pressed again while Alt is down cancels that (measured on Notepad: a
/// neutral key such as vkE8, Shift or F24 does not). Nothing is sent when Alt is not down.
pub fn mask_menu_key() {
    sys::mask_menu_key()
}

/// Whether the system lets Tiro send keys to other apps (macOS Accessibility; always on
/// Windows).
pub fn can_paste() -> bool {
    sys::can_paste()
}

#[cfg(windows)]
mod sys {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{GlobalFree, HWND};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow,
        ShowWindow, SW_RESTORE,
    };

    const CF_UNICODETEXT: u32 = 13;

    pub fn foreground() -> Option<isize> {
        // SAFETY: plain Win32 queries on window handles.
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            (pid != GetCurrentProcessId()).then_some(h as isize)
        }
    }

    pub fn describe(t: isize) -> Option<String> {
        let mut buf = [0u16; 256];
        // SAFETY: a buffer of the length given.
        let n = unsafe { GetWindowTextW(t as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }

    pub fn bring_to_front(t: isize) -> bool {
        let h = t as HWND;
        // SAFETY: `h` is checked to be a window first; the calls fail harmlessly otherwise.
        unsafe {
            if IsWindow(h) == 0 {
                return false;
            }
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
            for _ in 0..20 {
                if GetForegroundWindow() == h {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            GetForegroundWindow() == h
        }
    }

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    pub fn mask_menu_key() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
        // SAFETY: key state queries and a valid array of keyboard inputs.
        unsafe {
            if GetAsyncKeyState(VK_MENU as i32) >= 0 {
                return;
            }
            let ctrl_down = GetAsyncKeyState(VK_CONTROL as i32) < 0;
            let inputs = if ctrl_down {
                [key(VK_CONTROL, true), key(VK_CONTROL, false)]
            } else {
                [key(VK_CONTROL, false), key(VK_CONTROL, true)]
            };
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }

    pub fn is_front(t: isize) -> bool {
        // SAFETY: a query.
        unsafe { GetForegroundWindow() == t as HWND }
    }

    /// Pastes, checking once more right before that `t` is still in front.
    pub fn paste_into(t: isize) -> bool {
        is_front(t) && paste()
    }

    pub fn paste() -> bool {
        const V: u16 = 0x56;
        let inputs = [
            key(VK_CONTROL, false),
            key(V, false),
            key(V, true),
            key(VK_CONTROL, true),
        ];
        // SAFETY: a valid array of keyboard inputs and its length.
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        sent as usize == inputs.len()
    }

    /// Opens the clipboard, trying for a moment while another app holds it.
    fn open() -> bool {
        for _ in 0..10 {
            // SAFETY: no owner window; closed by the caller.
            if unsafe { OpenClipboard(null_mut()) } != 0 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        false
    }

    pub fn clipboard_text() -> Option<String> {
        // SAFETY: the clipboard is opened and closed here; the handle is locked while read
        // and its text ends at a NUL, as CF_UNICODETEXT does.
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 || !open() {
                return None;
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            let mut out = None;
            if !h.is_null() {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let mut n = 0;
                    while *p.add(n) != 0 {
                        n += 1;
                    }
                    out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                    GlobalUnlock(h);
                }
            }
            CloseClipboard();
            out
        }
    }

    pub fn set_clipboard_text(text: &str) -> bool {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the memory is allocated, filled and handed to the clipboard, which owns it
        // once SetClipboardData succeeds; freed here otherwise.
        unsafe {
            if !open() {
                return false;
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            let mut ok = false;
            if !mem.is_null() {
                let p = GlobalLock(mem) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
                }
                if !ok {
                    GlobalFree(mem);
                }
            }
            CloseClipboard();
            ok
        }
    }

    pub fn can_paste() -> bool {
        true
    }
}

#[cfg(target_os = "macos")]
mod sys {
    //! Written for the macOS build; not yet compiled or run on a Mac.
    use objc2_app_kit::{
        NSApplicationActivationOptions, NSPasteboard, NSPasteboardTypeString,
        NSRunningApplication, NSWorkspace,
    };
    use objc2_foundation::NSString;
    use std::ffi::c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn CGEventSourceCreate(state: i32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, down: bool) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    pub fn foreground() -> Option<isize> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = app.processIdentifier();
        (pid as u32 != std::process::id()).then_some(pid as isize)
    }

    pub fn describe(t: isize) -> Option<String> {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(t as i32)?;
        app.localizedName().map(|n| n.to_string())
    }

    pub fn bring_to_front(t: isize) -> bool {
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(t as i32)
        else {
            return false;
        };
        #[allow(deprecated)]
        app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps)
    }

    pub fn is_front(t: isize) -> bool {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|a| a.processIdentifier() as isize == t)
    }

    pub fn paste_into(t: isize) -> bool {
        is_front(t) && paste()
    }

    pub fn paste() -> bool {
        if !can_paste() {
            return false;
        }
        const KEY_V: u16 = 9;
        const COMMAND: u64 = 1 << 20;
        // SAFETY: Core Graphics events made, posted and released here.
        unsafe {
            let source = CGEventSourceCreate(1);
            for down in [true, false] {
                let e = CGEventCreateKeyboardEvent(source, KEY_V, down);
                if e.is_null() {
                    return false;
                }
                CGEventSetFlags(e, COMMAND);
                CGEventPost(0, e);
                CFRelease(e);
            }
            if !source.is_null() {
                CFRelease(source);
            }
        }
        true
    }

    pub fn clipboard_text() -> Option<String> {
        // SAFETY: reading the general pasteboard's string.
        unsafe {
            NSPasteboard::generalPasteboard()
                .stringForType(NSPasteboardTypeString)
                .map(|s| s.to_string())
        }
    }

    pub fn set_clipboard_text(text: &str) -> bool {
        // SAFETY: writing a string to the general pasteboard.
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            pb.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
        }
    }

    pub fn mask_menu_key() {}

    pub fn can_paste() -> bool {
        // SAFETY: a query without arguments.
        unsafe { AXIsProcessTrusted() }
    }
}
