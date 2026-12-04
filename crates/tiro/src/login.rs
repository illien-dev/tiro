//! The start at login. On Windows the system starts Tiro with [`ARG`], so that start alone
//! stays in the tray: any other (the Start menu, the installer) opens the dashboard, and the
//! owner sees Tiro is running. NSH writes the login item as the bare path, so [`mark`] adds
//! the argument after it; NSH still reads the item as on, since it compares the path only.

/// The argument the start at login carries (`tools/tiro.iss` writes it too).
pub const ARG: &str = "--login";

/// Whether this start is the one at login. On macOS a start after the first run is taken as
/// one, as before: the Dock opens the dashboard.
pub fn started_at_login() -> bool {
    !cfg!(windows) || at_login(std::env::args().skip(1))
}

/// Whether the arguments `args` (the program's name aside) are those of the start at login.
fn at_login(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|a| a == ARG)
}

/// The login item `command` with [`ARG`] added, when it is only a quoted path: one with
/// arguments is already marked, or not NSH's.
fn marked(command: &str) -> Option<String> {
    let command = command.trim();
    let bare = command.len() > 2 && command.starts_with('"') && command.ends_with('"') && command.matches('"').count() == 2;
    bare.then(|| format!("{command} {ARG}"))
}

/// Adds [`ARG`] to the login item when it holds the bare path: after NSH turns it on, and
/// once for an installation made before the argument.
#[cfg(windows)]
pub fn mark() {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Run"), wide("dev.tiro.app"));
    let mut buf = [0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: valid strings; `buf` holds `len` bytes.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    if status != 0 {
        return;
    }
    let command = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
    let Some(command) = marked(&command) else { return };
    let value = wide(&command);
    // SAFETY: valid strings; `value` is the NUL-terminated text it names.
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
    }
}

#[cfg(not(windows))]
pub fn mark() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_start_at_login_stays_in_the_tray() {
        assert!(at_login(["--login".to_owned()].into_iter()));
        assert!(!at_login(std::iter::empty()));
        assert!(!at_login(["--toggle".to_owned()].into_iter()));
    }

    #[test]
    fn the_bare_login_item_gets_the_argument_once() {
        let path = r#""C:\Users\a b\Programs\Tiro\Tiro.exe""#;
        assert_eq!(marked(path), Some(format!("{path} --login")));
        assert_eq!(marked(&format!("{path} --login")), None);
        assert_eq!(marked(r"C:\Tiro\Tiro.exe"), None);
        assert_eq!(marked(""), None);
    }
}
