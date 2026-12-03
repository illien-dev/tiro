//! Puts `assets/tiro.ico` in the Windows executable as icon 1, the one every window of the
//! app, the taskbar, Alt+Tab and Explorer show. The `.res` file is written here by hand and
//! given to the linker: no resource compiler and no crate. It also hands the installer's
//! payload to `src/installer.rs` (`payload`).

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/tiro.ico");
    let cfg = |name: &str| env::var(name).unwrap_or_default();
    payload(&cfg("OUT_DIR"));
    if cfg("CARGO_CFG_TARGET_OS") != "windows" || cfg("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let ico = fs::read("assets/tiro.ico").expect("assets/tiro.ico");
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut res = Vec::new();
    entry(&mut res, 0, 0, 0, &[]);
    // The group names each image by its id in place of its offset in the file.
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let e = &ico[6 + 16 * i..22 + 16 * i];
        let size = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
        let at = u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        entry(&mut res, 3, id, 0x1010, &ico[at..at + size]);
        group.extend_from_slice(&e[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut res, 14, 1, 0x1030, &group);
    let out = PathBuf::from(cfg("OUT_DIR")).join("tiro.res");
    fs::write(&out, res).expect("tiro.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// The Inno Setup installer that Tiro's own installer carries (`src/installer.rs`):
/// `TIRO_SETUP_PAYLOAD` names it when `tools/package.ps1` builds the installer, and an
/// empty file stands in for it in every other build, which is then Tiro and nothing else.
fn payload(out: &str) {
    for name in ["TIRO_SETUP_PAYLOAD", "TIRO_SETUP_BYTES", "TIRO_SETUP_FILES"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let path = match env::var("TIRO_SETUP_PAYLOAD") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => {
            let none = PathBuf::from(out).join("no-payload");
            fs::write(&none, b"").expect("no-payload");
            none
        }
    };
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rustc-env=TIRO_SETUP_PAYLOAD_FILE={}", path.display());
}

/// One resource of a `.res` file: `kind` 3 is an icon image, 14 a group of them.
fn entry(res: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    for n in [0xFFFF, kind, 0xFFFF, id] {
        res.extend_from_slice(&n.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&[0; 10]);
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
