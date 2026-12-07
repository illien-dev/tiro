//! The dictation's states and reasons, shared by the worker and the app.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// A model part voice dictation needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum VoicePart {
    /// The speech-to-text models.
    Speech,
    /// The model that polishes the text. It also writes the sessions' titles and
    /// descriptions, so installing it does not need `voice.enabled`.
    Polish,
    /// The larger models a discrete GPU runs, for the final pass and the polish: more exact,
    /// chosen by the owner (`--quality best`), never needed.
    Quality,
}

/// Where a dictation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum VoiceState {
    /// The models and the microphone are being got ready.
    Preparing,
    /// The microphone is open and speech is being heard.
    Listening,
    /// The microphone is closed and the last speech is being turned into text.
    Transcribing,
    /// The text is being polished.
    Polishing,
    /// Finished; the final text was delivered.
    Done,
    /// Thrown away by `voice_cancel`, or ended with nothing said (`reason` `no_speech`).
    Cancelled,
    /// Ended by a failure; see `reason`.
    Failed,
}

/// Why a dictation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum VoiceFailure {
    /// This computer has no microphone.
    NoMicrophone,
    /// The system does not let Tiro use the microphone.
    MicrophoneDenied,
    /// A model part is not installed.
    ModelsMissing,
    /// The process that listens stopped unexpectedly.
    WorkerCrashed,
    /// The dictation went past the longest one allowed.
    TooLong,
    /// Nothing was said: the dictation stopped with no speech heard. Comes with `cancelled`,
    /// never with `failed`.
    NoSpeech,
    /// Nothing was said and the microphone sent no sound at all: it is muted, or it is the
    /// wrong device. Comes with `cancelled`, as `NoSpeech`.
    SilentMicrophone,
    /// Anything else; `message` says what.
    Other,
}

/// How far the text of an utterance has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum VoicePhase {
    /// Heard while the owner still speaks; may be corrected.
    Live,
    /// The utterance ended and its text is settled.
    Final,
    /// The text after polishing, sent once the polish is accepted.
    Polished,
}

/// Where the install of a model part stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum VoiceInstallState {
    /// Bytes are coming in.
    Downloading,
    /// The download is being checked.
    Verifying,
    /// Installed and ready.
    Installed,
    /// Deleted by `voice_uninstall`.
    Removed,
    /// Stopped by `voice_install_cancel`.
    Cancelled,
    /// Ended by a failure; see `reason`.
    Failed,
}

/// Where the look for a newer version of Tiro stands (`tiro-engine --update`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "snake_case"))]
pub enum UpdateState {
    /// The running version is the latest.
    Current,
    /// There is a newer one; it was only looked for (`--update look`).
    Available,
    /// Its installer is coming in.
    Downloading,
    /// Its installer is on disk, verified.
    Ready,
    /// The look or the download failed; see `message`.
    Failed,
}

/// The languages Parakeet transcribes (ISO 639-1 prefixes of the streamer's locale). Here,
/// not in the pipeline, so that the app can name them.
pub const PARAKEET_LANGUAGES: [&str; 25] = [
    "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt",
    "pl", "pt", "ro", "ru", "sk", "sl", "es", "sv", "uk",
];
