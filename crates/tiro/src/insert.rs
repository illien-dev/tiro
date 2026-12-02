//! Puts the text where the owner was typing: the window that had the focus when the shortcut
//! was pressed comes back to the front and gets the text pasted. Where that cannot be done
//! the text stays on the clipboard and the caller says so.

use crate::lang::tr;
use crate::settings::PasteKeys;

/// The app the text goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target(isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inserted {
    Pasted,
    /// On the clipboard only: no target, the target is gone, or the system refused.
    Copied,
    /// On the clipboard only: the target was opened as administrator and Tiro was not, so
    /// Windows gives it none of Tiro's keys.
    Blocked,
    /// Not even the clipboard took it.
    Failed,
}

/// A key Tiro presses for the owner: said ("pulsa enter") or set to follow every insertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Enter,
    Tab,
    Escape,
    Backspace,
    Undo,
    Redo,
    SelectAll,
}

impl Key {
    /// Its name, for the review to say what will be pressed.
    pub fn name(self) -> &'static str {
        match self {
            Key::Enter => "Enter",
            Key::Tab => "Tab",
            Key::Escape => "Esc",
            // "Borrar" is also what deletes a dictation of the history: another word in English.
            Key::Backspace if crate::lang::current() == crate::lang::Lang::En => "Backspace",
            Key::Backspace => "Borrar",
            Key::Undo => tr("Deshacer"),
            Key::Redo => tr("Rehacer"),
            Key::SelectAll => tr("Seleccionar todo"),
        }
    }
}

/// How long the pasted text stays on the clipboard before what was there comes back.
const RESTORE_AFTER: std::time::Duration = std::time::Duration::from_millis(400);
/// How long the app gets to take the paste before the key that follows it.
const AFTER_PASTE: std::time::Duration = std::time::Duration::from_millis(120);

/// The most a piece of a long text holds: UTF-16 units and line breaks with text at both
/// sides, neither counting the line breaks it ends with, and line breaks in all. opencode
/// folds a paste of more than 150 characters, or of three lines, into `[Pasted ~3 lines]`,
/// and counts neither from the line breaks a paste ends with; Claude Code folds one of more
/// than two line breaks, wherever they are, or of more than 800 characters; Codex one of more
/// than 1000 characters (measured: the design, 2026-12-02).
pub const PIECE_UNITS: usize = 150;
pub const PIECE_BREAKS: usize = 1;
pub const PIECE_BREAKS_IN_ALL: usize = 2;

/// `text` in the pieces a terminal gets it in, so the program inside shows it whole: joined
/// they are `text`. A piece too long ends after its last space, unless that leaves less than
/// half of it; one with too many lines ends where a line does, its line breaks with it. No
/// piece starts at a line break where the text allows it: Codex drops the line break a paste
/// starts with, and the three programs keep those it ends with (measured).
pub fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (piece, tail) = rest.split_at(cut(rest));
        out.push(piece);
        rest = tail;
    }
    out
}

/// A line break's characters, as the owner's program may write it too (`\r\n`).
const EDGE: [char; 2] = ['\n', '\r'];

/// Where the first piece of `rest` ends.
fn cut(rest: &str) -> usize {
    // The line breaks with text at both sides and those since the last text, where the line
    // after the first kind starts, where the last space ends, and whether text was seen: the
    // line breaks `rest` starts with are nobody's to count.
    let (mut units, mut inside, mut run, mut line, mut space, mut text) = (0, 0, 0, 0, 0, false);
    let mut end = None;
    for (i, c) in rest.char_indices() {
        units += c.len_utf16();
        if c == '\n' && text {
            if inside + run == PIECE_BREAKS_IN_ALL {
                // One line break too many in all: the piece ends with its first line when it
                // has two, and inside the line breaks (three in a row) when it has one.
                return if inside > 0 { line } else { i - usize::from(rest[..i].ends_with('\r')) };
            }
            run += 1;
        }
        if EDGE.contains(&c) {
            continue;
        }
        if run > 0 {
            // Text after line breaks: they would be inside the piece.
            if inside + run > PIECE_BREAKS {
                return i;
            }
            (inside, run, line) = (inside + run, 0, i);
        }
        text = true;
        if units > PIECE_UNITS {
            end = Some(i);
            break;
        }
        if c.is_whitespace() {
            space = i + c.len_utf8();
        }
    }
    let Some(end) = end else { return rest.len() };
    if space <= end / 2 {
        return end;
    }
    // The line breaks after that space end the piece too: the next one starts at none.
    rest.len() - rest[space..].trim_start_matches(EDGE).len()
}

fn units(text: &str) -> u64 {
    text.encode_utf16().count() as u64
}

/// How long the terminal gets to take `piece` before the next one. Codex on Windows gets a
/// paste as keys and joins what comes too soon after it into one paste, which it then folds:
/// 300 ms after 700 characters joined and 400 ms did not; 10 ms after 150 joined and 50 ms
/// did not.
pub fn piece_wait(piece: &str) -> std::time::Duration {
    std::time::Duration::from_micros(80_000 + 700 * units(piece))
}

/// How long the app gets to take the paste, whose last piece was `last`, before the key that
/// follows it. Codex took an Enter 300 ms after 650 characters as a line break, and ran it
/// at 500 ms.
pub fn enter_wait(last: &str, terminal: bool) -> std::time::Duration {
    if terminal {
        std::time::Duration::from_micros(200_000 + 700 * units(last))
    } else {
        AFTER_PASTE
    }
}

/// The window (Windows) or app (macOS) that has the focus now, unless it is Tiro's own.
pub fn remember() -> Option<Target> {
    sys::foreground().map(Target)
}

/// What `target` is called: its window's title (Windows) or its app's name (macOS).
pub fn describe(target: Target) -> Option<String> {
    sys::describe(target.0).filter(|s| !s.trim().is_empty())
}

/// The name of the program `target` belongs to, without its folder or `.exe` (`Code`,
/// `chrome`): what a line of the settings' `apps` names.
pub fn exe_name(target: Target) -> Option<String> {
    sys::exe_name(target.0)
}

/// The class of `target`'s window, which names the classic console of Windows whatever
/// shell runs in it; `None` on macOS.
pub fn class_name(target: Target) -> Option<String> {
    sys::class_name(target.0)
}

/// The text selected in `target`, taken by copying it; the clipboard is put back as it
/// was. `None` when nothing is selected or the app is no longer in front. Blocks for up to
/// a second and a half.
pub fn selection(target: Option<Target>) -> Option<String> {
    let Target(t) = target?;
    sys::wait_modifiers_up();
    if !sys::is_front(t) {
        return None;
    }
    let before = sys::clipboard_text();
    let seq = sys::clipboard_seq();
    if !sys::copy_keys() {
        return None;
    }
    let copied = (0..25).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        sys::clipboard_seq() != seq
    });
    let text = if copied { sys::clipboard_text() } else { None };
    if let (true, Some(before)) = (copied, before) {
        sys::set_clipboard_text(&before, false);
    }
    text.filter(|t| !t.trim().is_empty())
}

/// Pastes `text` into `target` with `keys`, presses `then` after it, and restores the
/// clipboard; blocks for about half a second, so call it off the UI thread. The text is kept
/// out of the clipboard's history, and what was on the clipboard comes back only if nobody
/// copied something else meanwhile. A `terminal` gets a long text in [`pieces`], each after
/// its [`piece_wait`]: about a fifth of a second more for each piece after the first.
pub fn insert(target: Option<Target>, text: &str, keys: PasteKeys, then: Option<Key>, terminal: bool) -> Inserted {
    let before = sys::clipboard_text();
    if !sys::set_clipboard_text(text, true) {
        return Inserted::Failed;
    }
    // The clipboard as Tiro last left it: what someone copies after that is theirs to keep.
    let mut mine = sys::clipboard_seq();
    let Some(Target(t)) = target else {
        return Inserted::Copied;
    };
    if sys::blocked(t) {
        return Inserted::Blocked;
    }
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
    // The shortcut that asked for this may still be held: its Alt or Shift would turn the
    // paste into another chord.
    sys::wait_modifiers_up();
    if !ready {
        return Inserted::Copied;
    }
    let parts = if terminal { pieces(text) } else { vec![text] };
    let whole = parts.len() < 2;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            std::thread::sleep(piece_wait(parts[i - 1]));
        }
        let set = whole || sys::set_clipboard_text(part, true);
        if !whole {
            mine = sys::clipboard_seq();
        }
        if !(set && sys::paste_into(t, keys)) {
            // The target left the front between two pieces: the whole text, not a piece of
            // it, is what the owner finds on the clipboard.
            if !whole {
                sys::set_clipboard_text(text, true);
            }
            return Inserted::Copied;
        }
    }
    if let Some(key) = then {
        std::thread::sleep(enter_wait(parts.last().copied().unwrap_or_default(), terminal));
        if sys::is_front(t) {
            sys::press(key);
        }
    }
    std::thread::sleep(RESTORE_AFTER);
    if sys::clipboard_seq() == mine {
        match before {
            Some(before) => drop(sys::set_clipboard_text(&before, false)),
            // Nothing to bring back: the text whole rather than its last piece.
            None if !whole => drop(sys::set_clipboard_text(text, true)),
            None => {}
        }
    }
    Inserted::Pasted
}

/// Presses `key` in `target` while it is still in front (an order said: "pulsa enter").
pub fn press(target: Option<Target>, key: Key) -> bool {
    let Some(Target(t)) = target else { return false };
    sys::wait_modifiers_up();
    sys::is_front(t) && sys::press(key)
}

/// Whether every key of `shortcut` (`ctrl+alt+space`) is held now; `false` where that cannot
/// be asked.
pub fn keys_down(shortcut: &str) -> bool {
    sys::keys_down(shortcut)
}

/// Puts `text` on the clipboard.
pub fn copy(text: &str) -> bool {
    sys::set_clipboard_text(text, false)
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
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use super::{Key, PasteKeys};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, PostMessageW,
        SetForegroundWindow, ShowWindow, SW_RESTORE, WM_COMMAND,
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
            // The desktop and the taskbar swallow a paste without a word: no target, so the
            // text is copied and the owner told.
            let class = class_name(h as isize).unwrap_or_default();
            let shell = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
            (pid != GetCurrentProcessId() && !shell).then_some(h as isize)
        }
    }

    pub fn class_name(t: isize) -> Option<String> {
        let mut class = [0u16; 64];
        // SAFETY: a buffer of the length given.
        let n = unsafe { GetClassNameW(t as HWND, class.as_mut_ptr(), class.len() as i32) };
        (n > 0).then(|| String::from_utf16_lossy(&class[..n as usize]))
    }

    /// Whether Windows keeps Tiro's keys from `t`: its process runs as administrator and
    /// Tiro's does not. `SendInput` reports nothing of it.
    pub fn blocked(t: isize) -> bool {
        let mut pid = 0;
        // SAFETY: a query on a window handle.
        unsafe { GetWindowThreadProcessId(t as HWND, &mut pid) };
        // A process Windows does not let Tiro ask about (another account's) is above it too.
        pid != 0 && crate::elevate::elevated(None) != Some(true) && crate::elevate::elevated(Some(pid)) != Some(false)
    }

    pub fn describe(t: isize) -> Option<String> {
        let mut buf = [0u16; 256];
        // SAFETY: a buffer of the length given.
        let n = unsafe { GetWindowTextW(t as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }

    pub fn exe_name(t: isize) -> Option<String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        // SAFETY: the process is opened to ask its name only and closed here; the buffer is
        // of the length given.
        let ok = unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(t as HWND, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            ok
        };
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = std::path::Path::new(&path).file_stem()?.to_str()?.to_string();
        ok.then_some(stem)
    }

    pub fn copy_keys() -> bool {
        chord(&[VK_CONTROL], 0x43)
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

    fn send(inputs: &[INPUT]) -> bool {
        // SAFETY: a valid array of keyboard inputs and its length.
        let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        sent as usize == inputs.len()
    }

    /// Presses `key_code` with `mods` held around it.
    fn chord(mods: &[u16], key_code: u16) -> bool {
        let mut inputs: Vec<INPUT> = mods.iter().map(|&m| key(m, false)).collect();
        inputs.push(key(key_code, false));
        inputs.push(key(key_code, true));
        inputs.extend(mods.iter().rev().map(|&m| key(m, true)));
        send(&inputs)
    }

    fn down(vk: u16) -> bool {
        // SAFETY: a key state query.
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Waits, for a second at most, until no modifier is held.
    pub fn wait_modifiers_up() {
        for _ in 0..50 {
            if ![VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(down) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn press(k: Key) -> bool {
        match k {
            Key::Enter => chord(&[], 0x0D),
            Key::Tab => chord(&[], 0x09),
            Key::Escape => chord(&[], 0x1B),
            Key::Backspace => chord(&[], 0x08),
            Key::Undo => chord(&[VK_CONTROL], 0x5A),
            Key::Redo => chord(&[VK_CONTROL], 0x59),
            Key::SelectAll => chord(&[VK_CONTROL], 0x41),
        }
    }

    pub fn keys_down(shortcut: &str) -> bool {
        shortcut.split('+').all(|k| match k {
            "ctrl" | "mod" => down(VK_CONTROL),
            "alt" => down(VK_MENU),
            "shift" => down(VK_SHIFT),
            "cmd" => down(VK_LWIN) || down(VK_RWIN),
            "space" => down(0x20),
            f if f.len() > 1 && f.starts_with('f') => {
                f[1..].parse::<u16>().is_ok_and(|n| (1..=24).contains(&n) && down(0x6F + n))
            }
            c if c.len() == 1 && c.as_bytes()[0].is_ascii_alphanumeric() => {
                down(c.as_bytes()[0].to_ascii_uppercase() as u16)
            }
            _ => false,
        })
    }

    pub fn mask_menu_key() {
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
            send(&inputs);
        }
    }

    pub fn is_front(t: isize) -> bool {
        // SAFETY: a query.
        unsafe { GetForegroundWindow() == t as HWND }
    }

    /// The class of the classic console's window, whatever shell runs in it.
    const CONSOLE: &str = "ConsoleWindowClass";
    /// "Paste" in the classic console's own menu.
    const CONSOLE_PASTE: usize = 0xFFF1;

    /// Pastes, checking once more right before that `t` is still in front. The classic
    /// console is asked through its own menu: with a program such as Claude Code inside it
    /// takes no paste keys at all (measured: the design, 2026-12-02).
    pub fn paste_into(t: isize, keys: PasteKeys) -> bool {
        const V: u16 = 0x56;
        const INSERT: u16 = 0x2D;
        if !is_front(t) {
            return false;
        }
        if class_name(t).as_deref() == Some(CONSOLE) {
            // SAFETY: a message posted to a window handle; it fails harmlessly on a dead one.
            return unsafe { PostMessageW(t as HWND, WM_COMMAND, CONSOLE_PASTE, 0) } != 0;
        }
        match keys {
            PasteKeys::CtrlV => chord(&[VK_CONTROL], V),
            PasteKeys::CtrlShiftV => chord(&[VK_CONTROL, VK_SHIFT], V),
            PasteKeys::ShiftInsert => chord(&[VK_SHIFT], INSERT),
        }
    }

    pub fn clipboard_seq() -> u32 {
        // SAFETY: a query without arguments.
        unsafe { GetClipboardSequenceNumber() }
    }

    /// Adds a four-byte value in the format `name` to the open clipboard.
    unsafe fn put_flag(name: &str, value: u32) {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the caller holds the clipboard open; the memory is the clipboard's once
        // SetClipboardData takes it, and freed here otherwise.
        unsafe {
            let format = RegisterClipboardFormatW(wide.as_ptr());
            let mem = GlobalAlloc(GMEM_MOVEABLE, 4);
            if format == 0 || mem.is_null() {
                return;
            }
            let p = GlobalLock(mem) as *mut u32;
            if !p.is_null() {
                p.write_unaligned(value);
                GlobalUnlock(mem);
                if !SetClipboardData(format, mem).is_null() {
                    return;
                }
            }
            GlobalFree(mem);
        }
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

    /// `private` keeps the text out of the clipboard's history (Win+V), the cloud clipboard
    /// and the clipboard managers, with the formats browsers use for a private window.
    pub fn set_clipboard_text(text: &str, private: bool) -> bool {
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
            if ok && private {
                put_flag("ExcludeClipboardContentFromMonitorProcessing", 0);
                put_flag("CanIncludeInClipboardHistory", 0);
                put_flag("CanUploadToCloudClipboard", 0);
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
    use super::{Key, PasteKeys};
    use objc2_foundation::NSString;
    use std::ffi::c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn CGEventSourceCreate(state: i32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, down: bool) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }

    const SHIFT: u64 = 1 << 17;
    const CONTROL: u64 = 1 << 18;
    const OPTION: u64 = 1 << 19;
    const COMMAND: u64 = 1 << 20;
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

    pub fn exe_name(t: isize) -> Option<String> {
        describe(t)
    }

    pub fn class_name(_t: isize) -> Option<String> {
        None
    }

    pub fn blocked(_t: isize) -> bool {
        false
    }

    pub fn copy_keys() -> bool {
        chord(8, COMMAND)
    }

    /// Every app pastes with Cmd+V here; the choice of keys is for Windows terminals.
    pub fn paste_into(t: isize, _keys: PasteKeys) -> bool {
        is_front(t) && chord(9, COMMAND)
    }

    pub fn press(k: Key) -> bool {
        match k {
            Key::Enter => chord(36, 0),
            Key::Tab => chord(48, 0),
            Key::Escape => chord(53, 0),
            Key::Backspace => chord(51, 0),
            Key::Undo => chord(6, COMMAND),
            Key::Redo => chord(6, COMMAND | SHIFT),
            Key::SelectAll => chord(0, COMMAND),
        }
    }

    /// Presses the key of virtual code `code` with the modifier `flags`.
    fn chord(code: u16, flags: u64) -> bool {
        if !can_paste() {
            return false;
        }
        // SAFETY: Core Graphics events made, posted and released here.
        unsafe {
            let source = CGEventSourceCreate(1);
            for down in [true, false] {
                let e = CGEventCreateKeyboardEvent(source, code, down);
                if e.is_null() {
                    return false;
                }
                CGEventSetFlags(e, flags);
                CGEventPost(0, e);
                CFRelease(e);
            }
            if !source.is_null() {
                CFRelease(source);
            }
        }
        true
    }

    /// Waits, for a second at most, until no modifier is held.
    pub fn wait_modifiers_up() {
        for _ in 0..50 {
            // SAFETY: a query of the keyboard's combined state.
            if unsafe { CGEventSourceFlagsState(0) } & (SHIFT | CONTROL | OPTION | COMMAND) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Not asked here yet: the shortcut toggles.
    pub fn keys_down(_shortcut: &str) -> bool {
        false
    }

    pub fn clipboard_seq() -> u32 {
        NSPasteboard::generalPasteboard().changeCount() as u32
    }

    pub fn clipboard_text() -> Option<String> {
        // SAFETY: reading the general pasteboard's string.
        unsafe {
            NSPasteboard::generalPasteboard()
                .stringForType(NSPasteboardTypeString)
                .map(|s| s.to_string())
        }
    }

    /// `private` marks the text as the clipboard managers agreed to skip (nspasteboard.org).
    pub fn set_clipboard_text(text: &str, private: bool) -> bool {
        // SAFETY: writing strings to the general pasteboard.
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let ok = pb.setString_forType(&NSString::from_str(text), NSPasteboardTypeString);
            if ok && private {
                pb.setString_forType(&NSString::from_str(""), &NSString::from_str("org.nspasteboard.ConcealedType"));
            }
            ok
        }
    }

    pub fn mask_menu_key() {}

    pub fn can_paste() -> bool {
        // SAFETY: a query without arguments.
        unsafe { AXIsProcessTrusted() }
    }
}
