//! What the runtimes found of this computer's GPU, kept in `<home>/voice/devices` so that a
//! start does not ask again: asking the polish server (`llama-server --list-devices`) costs a
//! process and a Vulkan start, about 150 ms on a desktop card and more on a laptop, and
//! registering Vulkan for the speech on a computer whose only GPU is integrated buys nothing.
//!
//! The file names the runtimes it was found with (the sizes of their files) and is asked
//! again when they change, after [`DeviceCache::MAX_AGE`] (a card added, a driver
//! installed), and when a start on what it says fails.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What the file says, line by line: `stamp`, `llama=Vulkan0` or `llama=none`, `speech=gpu`
/// or `speech=cpu`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The device the polish server runs on, `None` for the CPU; absent when not asked yet.
    pub llama: Option<Option<String>>,
    /// Whether the speech runtime found a discrete GPU; absent when not asked yet.
    pub speech: Option<bool>,
}

pub struct DeviceCache {
    path: PathBuf,
    stamp: String,
}

impl DeviceCache {
    /// How long what was found is trusted.
    pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

    /// The cache of `home` for the runtimes in `runtime` (its `llama` and `transcribe`).
    pub fn new(home: &Path, runtime: &Path) -> Self {
        DeviceCache {
            path: home.join("voice").join("devices"),
            stamp: stamp(runtime),
        }
    }

    /// What is known, when the file is of these runtimes and young enough.
    pub fn known(&self) -> Known {
        let young = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age < Self::MAX_AGE);
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let mut lines = text.lines();
        if !young || lines.next() != Some(self.stamp.as_str()) {
            return Known::default();
        }
        let mut known = Known::default();
        for line in lines {
            match line.split_once('=') {
                Some(("llama", "none")) => known.llama = Some(None),
                Some(("llama", device)) if !device.is_empty() => known.llama = Some(Some(device.to_string())),
                Some(("speech", "gpu")) => known.speech = Some(true),
                Some(("speech", "cpu")) => known.speech = Some(false),
                _ => {}
            }
        }
        known
    }

    /// Records the polish server's device (`None`: the CPU).
    pub fn set_llama(&self, device: Option<&str>) {
        let mut known = self.known();
        known.llama = Some(device.map(str::to_string));
        self.write(&known);
    }

    /// Records whether the speech runtime found a discrete GPU.
    pub fn set_speech(&self, gpu: bool) {
        let mut known = self.known();
        known.speech = Some(gpu);
        self.write(&known);
    }

    /// Forgets the polish server's device: the next start asks again.
    pub fn forget_llama(&self) {
        let mut known = self.known();
        known.llama = None;
        self.write(&known);
    }

    fn write(&self, known: &Known) {
        let mut text = format!("{}\n", self.stamp);
        match &known.llama {
            Some(Some(device)) => text.push_str(&format!("llama={device}\n")),
            Some(None) => text.push_str("llama=none\n"),
            None => {}
        }
        if let Some(gpu) = known.speech {
            text.push_str(if gpu { "speech=gpu\n" } else { "speech=cpu\n" });
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.path, text);
    }
}

/// The runtimes' files, by name and size: another build of either changes it.
fn stamp(runtime: &Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for dir in ["llama", "transcribe"] {
        let mut entries: Vec<(String, u64)> = std::fs::read_dir(runtime.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                (e.file_name().to_string_lossy().into_owned(), len)
            })
            .collect();
        entries.sort();
        for (name, len) in entries {
            for byte in name.bytes().chain(len.to_le_bytes()).chain([0xff]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    format!("runtimes {hash:016x}")
}
