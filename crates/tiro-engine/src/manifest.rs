//! The model files each part needs, where they come from and what they must hash to.

use crate::types::VoicePart;
use std::path::{Path, PathBuf};

/// One file of a part. `name` is the file's name in the models directory and is unique
/// across parts, so two repositories' `LICENSE` files do not collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

const SPEECH: &[ModelFile] = &[
    ModelFile {
        name: "nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf",
        url: "https://huggingface.co/handy-computer/nemotron-3.5-asr-streaming-0.6b-gguf/resolve/main/nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf",
        sha256: "b94545b313b3223fda7b2857a52681da813935c2127643d1e9ff0c23d988089c",
        size: 751_094_240,
    },
    ModelFile {
        name: "nemotron-3.5-asr-streaming-0.6b.LICENSE",
        url: "https://huggingface.co/handy-computer/nemotron-3.5-asr-streaming-0.6b-gguf/resolve/main/LICENSE",
        sha256: "2ab44b68365473c112f5092211a38f231cb23e50de68b75a13369adbd76a74df",
        size: 2_619,
    },
    ModelFile {
        name: "nemotron-3.5-asr-streaming-0.6b.NOTICE",
        url: "https://huggingface.co/handy-computer/nemotron-3.5-asr-streaming-0.6b-gguf/resolve/main/NOTICE",
        sha256: "e6ffd58bf2373a13db1f59ed9d96399e49b6c97a3e88aca340c054ed55fa4bac",
        size: 411,
    },
    ModelFile {
        name: "parakeet-ultra-Q5_K_M.gguf",
        url: "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/main/parakeet-ultra-Q5_K_M.gguf",
        sha256: "f6e3d8172547a3bb468e92ff395696e6d2e0371a9e52690a27741b4e8561c997",
        size: 549_800_864,
    },
    ModelFile {
        name: "parakeet-ultra.LICENSE",
        url: "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/main/LICENSE",
        sha256: "9ba9550ad48438d0836ddab3da480b3b69ffa0aac7b7878b5a0039e7ab429411",
        size: 18_657,
    },
    ModelFile {
        name: "parakeet-ultra.NOTICE",
        url: "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/main/NOTICE",
        sha256: "8999f96f7a130b258418abd74c119b470efd906d25027759cddaea074831f1e1",
        size: 397,
    },
];

/// The polish model's weights, in the models directory: every one at Q4_K, where Unsloth's
/// Q4_K_M keeps some at Q6_K. On a CPU the time of a token is the bytes read for it: 198
/// texts on four cores in 294 and 285 s against 315 and 313 s, with 188 cases right against
/// 189; on a GPU the same time and 325 MB less. Made from Unsloth's BF16 file with its
/// importance matrix, as the repository's card tells.
pub const POLISH_MODEL: &str = "gemma-4-E4B-it-Q4_K.gguf";
/// Its multi-token-prediction head, which drafts tokens for the model to check.
pub const POLISH_DRAFT: &str = "mtp-gemma-4-E4B-it.gguf";

// Neither unsloth/gemma-4-E4B-it-GGUF nor google/gemma-4-E4B-it carries a LICENSE file; the
// model card names Apache-2.0, whose text is fetched from the Apache Software Foundation.
const POLISH: &[ModelFile] = &[
    ModelFile {
        name: POLISH_MODEL,
        url: "https://huggingface.co/illien-dev/gemma-4-E4B-it-Q4_K-GGUF/resolve/main/gemma-4-E4B-it-Q4_K.gguf",
        sha256: "e42afa986a9c25afd09156995dfade65824452acfbff5f56fb51777344af4aa3",
        size: 4_638_575_712,
    },
    ModelFile {
        name: POLISH_DRAFT,
        url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/mtp-gemma-4-E4B-it.gguf",
        sha256: "b6a723115efa510d3b3215db1e26790dae84cd08c2134a764f3d194f1f0c3376",
        size: 98_653_248,
    },
    ModelFile {
        name: "gemma-4-E4B-it.LICENSE",
        url: "https://www.apache.org/licenses/LICENSE-2.0.txt",
        sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
        size: 11_358,
    },
];

/// The memory, in MiB, a Mac needs for the quality level. Its memory is one for the system,
/// the apps and the models, and macOS lends the chip's GPU about three quarters of it: with
/// 24 GB the 8.5 GB of the level's files and the fast models beside them leave the rest of
/// the computer room, with 16 GB or 18 GB they do not. Taken from the files' sizes, not
/// measured on one.
pub const QUALITY_SHARED_MIB: u64 = 24_000;

/// The polish model of the quality level, and its multi-token-prediction head.
pub const QUALITY_MODEL: &str = "gemma-4-12B-it-qat-UD-Q4_K_XL.gguf";
pub const QUALITY_DRAFT: &str = "mtp-gemma-4-12B-it-qat.gguf";

/// The quality level, for a discrete GPU (`docs/reports/2026-12-cpu-speed.md`): Cohere
/// Transcribe writes about a point fewer words wrong than Parakeet, at a third of its speed
/// on a CPU; Gemma 4 12B passes 180 of the 186 polish cases where E4B passes 175, in twice
/// the time. Both are Apache-2.0.
const QUALITY: &[ModelFile] = &[
    ModelFile {
        name: "cohere-transcribe-03-2026-Q4_K_M.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-03-2026-gguf/resolve/main/cohere-transcribe-03-2026-Q4_K_M.gguf",
        sha256: "0ea56826d8bd5d74b7143a4a04e022dc1bb75452cfae49d98b6acb0c1d16a1fb",
        size: 1_558_162_944,
    },
    ModelFile {
        name: "cohere-transcribe-03-2026.LICENSE",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-03-2026-gguf/resolve/main/LICENSE",
        sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
        size: 11_358,
    },
    ModelFile {
        name: "cohere-transcribe-03-2026.NOTICE",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-03-2026-gguf/resolve/main/NOTICE",
        sha256: "f271ef53db5284f96d1b6d8758579baf27cb563a3794dd832af4998f128dca1d",
        size: 409,
    },
    ModelFile {
        name: QUALITY_MODEL,
        url: "https://huggingface.co/unsloth/gemma-4-12B-it-qat-GGUF/resolve/main/gemma-4-12B-it-qat-UD-Q4_K_XL.gguf",
        sha256: "90fd44e29e0d7cffeb0fd00dc73cfdab9ed0b0e95306ecf7821ea634c940c370",
        size: 6_716_356_800,
    },
    ModelFile {
        name: QUALITY_DRAFT,
        url: "https://huggingface.co/unsloth/gemma-4-12B-it-qat-GGUF/resolve/main/mtp-gemma-4-12B-it.gguf",
        sha256: "fcb35dea42c71333db904cee11baac525c9ef872818ee3753f6cb156f3c6f4f6",
        size: 253_708_800,
    },
    ModelFile {
        name: "gemma-4-12B-it.LICENSE",
        url: "https://www.apache.org/licenses/LICENSE-2.0.txt",
        sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
        size: 11_358,
    },
];

/// Files of models this version no longer uses, which an earlier one downloaded: LFM2.5-1.2B,
/// which wrote the sessions' titles before the polish model took them over, Qwen3.5-2B,
/// the polish model before Gemma 4 E4B, Parakeet v3, the final pass before Parakeet Ultra,
/// and Gemma 4 E4B with some weights at Q6_K.
pub const OBSOLETE: &[&str] = &[
    "gemma-4-E4B-it-Q4_K_M.gguf",
    "parakeet-tdt-0.6b-v3-Q8_0.gguf",
    "parakeet-tdt-0.6b-v3.LICENSE",
    "parakeet-tdt-0.6b-v3.NOTICE",
    "LFM2.5-1.2B-Instruct-Q4_K_M.gguf",
    "LFM2.5-1.2B-Instruct.LICENSE",
    "Qwen3.5-2B-Q4_K_M.gguf",
    "Qwen3.5-2B.LICENSE",
];

/// The files of a part.
pub fn files(part: VoicePart) -> &'static [ModelFile] {
    match part {
        VoicePart::Speech => SPEECH,
        VoicePart::Polish => POLISH,
        VoicePart::Quality => QUALITY,
    }
}

/// The model file (`.gguf`) of a part whose files name one per prefix: the file whose name
/// starts with `prefix`, in the models directory.
pub fn model_path(home: &Path, part: VoicePart, prefix: &str) -> PathBuf {
    let name = files(part)
        .iter()
        .find(|f| f.name.starts_with(prefix) && f.name.ends_with(".gguf"))
        .map(|f| f.name)
        .unwrap_or(prefix);
    models_dir(home).join(name)
}

/// Where the models live: `<home>\voice\models`.
pub fn models_dir(home: &Path) -> PathBuf {
    home.join("models")
}

/// The files of a part, honouring the test override of the download address.
pub fn resolve(part: VoicePart) -> Vec<ModelFile> {
    #[cfg(feature = "testing")]
    if let Ok(base) = std::env::var("TIRO_TEST_VOICE_BASE_URL") {
        return files_for_test(&base);
    }
    files(part).to_vec()
}

/// Every file of the part is present with the right size. Hashes are checked at install only.
pub fn installed(home: &Path, part: VoicePart) -> bool {
    installed_files(home, &resolve(part))
}

/// [`installed`] for an explicit list of files.
pub fn installed_files(home: &Path, files: &[ModelFile]) -> bool {
    let dir = models_dir(home);
    files.iter().all(|file| {
        std::fs::metadata(dir.join(file.name))
            .is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
    })
}

/// The bytes the test server serves for a file of [`files_for_test`].
#[cfg(feature = "testing")]
pub fn test_body(name: &str) -> Vec<u8> {
    let (len, step) = match name {
        "alpha.bin" => (700_000usize, 7usize),
        _ => (300_000, 13),
    };
    (0..len)
        .map(|i| ((i * step + i / 251) % 256) as u8)
        .collect()
}

/// Two small files under `base`, with the hashes of [`test_body`].
#[cfg(feature = "testing")]
pub fn files_for_test(base: &str) -> Vec<ModelFile> {
    use sha2::{Digest, Sha256};
    let base = base.trim_end_matches('/');
    ["alpha.bin", "beta.bin"]
        .into_iter()
        .map(|name| {
            let body = test_body(name);
            let hash: String = Sha256::digest(&body)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            ModelFile {
                name,
                url: Box::leak(format!("{base}/files/{name}").into_boxed_str()),
                sha256: Box::leak(hash.into_boxed_str()),
                size: body.len() as u64,
            }
        })
        .collect()
}
