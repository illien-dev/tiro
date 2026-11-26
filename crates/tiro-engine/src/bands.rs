//! The loudness of a few frequency bands of the microphone, every 20 ms, for the bars of the
//! floating widget: each bar follows its band as it is now, with no history.

use realfft::{num_complex::Complex32, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// How many bands (bars).
pub const COUNT: usize = crate::wire::BANDS;
/// Samples between two results: 20 ms at 16 kHz.
pub const HOP: usize = 320;
const SIZE: usize = 512;
const RATE: f32 = 16_000.0;
const LOW_HZ: f32 = 100.0;
const HIGH_HZ: f32 = 4_000.0;
/// The loudness shown as an empty bar and as a full one, in dBFS of a band's mean power.
const FLOOR_DB: f32 = -60.0;
const CEIL_DB: f32 = -10.0;

pub struct Bands {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// The last SIZE samples, oldest at `pos`.
    ring: Vec<f32>,
    pos: usize,
    since: usize,
    input: Vec<f32>,
    output: Vec<Complex32>,
    edges: [usize; COUNT + 1],
}

impl Default for Bands {
    fn default() -> Self {
        Self::new()
    }
}

impl Bands {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(SIZE);
        let window = (0..SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos())
            .collect();
        let bin = RATE / SIZE as f32;
        let mut edges = [0; COUNT + 1];
        for (i, edge) in edges.iter_mut().enumerate() {
            let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f32 / COUNT as f32);
            *edge = (hz / bin).round() as usize;
        }
        for i in 1..=COUNT {
            edges[i] = edges[i].max(edges[i - 1] + 1);
        }
        let output = fft.make_output_vec();
        Self {
            fft,
            window,
            ring: vec![0.0; SIZE],
            pos: 0,
            since: 0,
            input: vec![0.0; SIZE],
            output,
            edges,
        }
    }

    /// Takes the next samples (16 kHz mono) and gives the bands of the last 20 ms when one
    /// or more hops ended in them (the latest only).
    pub fn push(&mut self, pcm: &[f32]) -> Option<[f32; COUNT]> {
        let mut out = None;
        for &sample in pcm {
            self.ring[self.pos] = sample;
            self.pos = (self.pos + 1) % SIZE;
            self.since += 1;
            if self.since >= HOP {
                self.since = 0;
                out = Some(self.measure());
            }
        }
        out
    }

    fn measure(&mut self) -> [f32; COUNT] {
        let (newer, older) = self.ring.split_at(self.pos);
        for ((x, s), w) in self.input.iter_mut().zip(older.iter().chain(newer)).zip(&self.window) {
            *x = s * w;
        }
        if self.fft.process(&mut self.input, &mut self.output).is_err() {
            return [0.0; COUNT];
        }
        // A full-scale sine under this window has |X| = SIZE / 4 at its bin.
        let full = (SIZE as f32 / 4.0).powi(2);
        let mut bands = [0.0; COUNT];
        for (i, band) in bands.iter_mut().enumerate() {
            let (a, b) = (self.edges[i], self.edges[i + 1]);
            let peak = self.output[a..b.min(self.output.len())]
                .iter()
                .map(|c| c.norm_sqr())
                .fold(0.0_f32, f32::max);
            let db = 10.0 * (peak / full).max(1e-12).log10();
            *band = ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0);
        }
        bands
    }
}
