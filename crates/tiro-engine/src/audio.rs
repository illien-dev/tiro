//! Audio basics: what the recognizer wants (16 kHz mono, 160 ms blocks) and the level meter.

use std::io;
use std::path::Path;
use std::time::Duration;

/// The recognizer's sample rate.
pub const RATE: u32 = 16_000;
/// Samples per block: 160 ms at [`RATE`].
pub const BLOCK: usize = 2_560;

/// Averages the channels of `interleaved`, then resamples to 16 kHz by linear interpolation.
pub fn to_mono_16k(interleaved: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    let mono: Vec<f32> = interleaved
        .chunks_exact(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect();
    if rate == RATE || mono.is_empty() || rate == 0 {
        return mono;
    }
    let out_len = (mono.len() as u64 * RATE as u64 / rate as u64) as usize;
    let step = rate as f64 / RATE as f64;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            let i0 = pos as usize;
            let frac = (pos - i0 as f64) as f32;
            let a = mono[i0.min(mono.len() - 1)];
            let b = mono[(i0 + 1).min(mono.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

/// [`to_mono_16k`] for a stream that arrives in chunks: it carries its position across chunk
/// boundaries, so the chunk sizes do not change the output, and it reuses its buffers. A
/// sample that is not finite becomes silence, so one bad sample cannot fail an utterance.
#[derive(Debug)]
pub struct Resampler {
    channels: usize,
    rate: u64,
    /// Output samples given so far.
    produced: u64,
    /// Input (mono) samples before the current chunk.
    consumed: u64,
    /// The last input sample of the previous chunk.
    prev: f32,
    mono: Vec<f32>,
    out: Vec<f32>,
}

impl Resampler {
    pub fn new(channels: u16, rate: u32) -> Self {
        Self {
            channels: channels.max(1) as usize,
            rate: rate.max(1) as u64,
            produced: 0,
            consumed: 0,
            prev: 0.0,
            mono: Vec::new(),
            out: Vec::new(),
        }
    }

    /// Takes interleaved frames and returns the 16 kHz mono samples they complete. An output
    /// sample between the last input sample and the next chunk waits for that chunk.
    pub fn push(&mut self, interleaved: &[f32]) -> &[f32] {
        let ch = self.channels;
        self.out.clear();
        self.mono.clear();
        self.mono.extend(interleaved.chunks_exact(ch).map(|frame| {
            frame
                .iter()
                .map(|v| if v.is_finite() { *v } else { 0.0 })
                .sum::<f32>()
                / ch as f32
        }));
        let n = self.mono.len() as u64;
        if n == 0 {
            return &self.out;
        }
        let end = self.consumed + n;
        loop {
            // The output's position in input samples, exactly: produced * rate / RATE.
            let num = self.produced * self.rate;
            let i0 = num / RATE as u64;
            if i0 + 1 >= end {
                break;
            }
            let frac = (num % RATE as u64) as f32 / RATE as f32;
            // i0 is at least `consumed - 1`: the previous chunk's last sample.
            let at = |g: u64| {
                if g < self.consumed {
                    self.prev
                } else {
                    self.mono[(g - self.consumed) as usize]
                }
            };
            let (a, b) = (at(i0), at(i0 + 1));
            self.out.push(a + (b - a) * frac);
            self.produced += 1;
        }
        self.prev = self.mono[n as usize - 1];
        self.consumed = end;
        &self.out
    }
}

/// Regroups arbitrary chunks into [`BLOCK`]-sized blocks and keeps the remainder.
#[derive(Debug, Default)]
pub struct Blocks {
    rest: Vec<f32>,
}

impl Blocks {
    pub fn push(&mut self, pcm: &[f32]) -> Vec<Vec<f32>> {
        self.rest.extend_from_slice(pcm);
        let whole = self.rest.len() / BLOCK * BLOCK;
        let out = self.rest[..whole]
            .chunks(BLOCK)
            .map(<[f32]>::to_vec)
            .collect();
        self.rest.drain(..whole);
        out
    }

    /// The remainder as one last block, padded with silence; `None` when there is none.
    pub fn finish(&mut self) -> Option<Vec<f32>> {
        if self.rest.is_empty() {
            return None;
        }
        let mut last = std::mem::take(&mut self.rest);
        last.resize(BLOCK, 0.0);
        Some(last)
    }
}

/// An RMS meter, throttled by the audio's own clock.
#[derive(Debug)]
pub struct Level {
    min_gap: Duration,
    last: Option<Duration>,
}

impl Level {
    pub fn new(max_per_sec: u32) -> Self {
        Level {
            min_gap: Duration::from_secs_f64(1.0 / max_per_sec.max(1) as f64),
            last: None,
        }
    }

    /// The level of `block` in 0..1, or `None` when one was given less than a gap ago.
    /// `at` is the time of the block on the audio's clock.
    pub fn push(&mut self, block: &[f32], at: Duration) -> Option<f32> {
        if let Some(last) = self.last {
            if at < last + self.min_gap {
                return None;
            }
        }
        self.last = Some(at);
        if block.is_empty() {
            return Some(0.0);
        }
        let rms = (block.iter().map(|v| v * v).sum::<f32>() / block.len() as f32).sqrt();
        Some((rms * 8.0).min(1.0))
    }
}

/// Writes 16 kHz mono audio as a 16-bit PCM WAV file.
pub fn write_wav(path: &Path, pcm: &[f32]) -> io::Result<()> {
    let data = (pcm.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + pcm.len() * 2);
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
    for s in pcm {
        b.extend(((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b)
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

/// Reads a 16-bit PCM WAV file of any rate and channel count as 16 kHz mono.
pub fn read_wav(path: &Path) -> io::Result<Vec<f32>> {
    let b = std::fs::read(path)?;
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(bad("not a WAV file"));
    }
    let (mut channels, mut rate, mut bits, mut format) = (0u16, 0u32, 0u16, 0u16);
    let mut pos = 12;
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        let end = body.saturating_add(size).min(b.len());
        if id == b"fmt " && end - body >= 16 {
            format = u16::from_le_bytes([b[body], b[body + 1]]);
            channels = u16::from_le_bytes([b[body + 2], b[body + 3]]);
            rate = u32::from_le_bytes(b[body + 4..body + 8].try_into().unwrap());
            bits = u16::from_le_bytes([b[body + 14], b[body + 15]]);
        } else if id == b"data" {
            if format != 1 || bits != 16 || channels == 0 || rate == 0 {
                return Err(bad("only 16-bit PCM WAV is supported"));
            }
            let pcm: Vec<f32> = b[body..end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes(*s) as f32 / 32_768.0)
                .collect();
            return Ok(to_mono_16k(&pcm, channels, rate));
        }
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    Err(bad("no data chunk"))
}
