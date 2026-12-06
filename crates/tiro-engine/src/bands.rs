//! The loudness of a few frequency bands of the microphone, every 20 ms, for the bars of the
//! floating widget: each bar follows its band as it is now, with no history.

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
    fft: Fft,
    window: Vec<f32>,
    /// The last SIZE samples, oldest at `pos`.
    ring: Vec<f32>,
    pos: usize,
    since: usize,
    edges: [usize; COUNT + 1],
}

impl Default for Bands {
    fn default() -> Self {
        Self::new()
    }
}

impl Bands {
    pub fn new() -> Self {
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
        Self {
            fft: Fft::new(),
            window,
            ring: vec![0.0; SIZE],
            pos: 0,
            since: 0,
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
        self.fft.run(older.iter().chain(newer).zip(&self.window).map(|(s, w)| s * w));
        // A full-scale sine under this window has |X| = SIZE / 4 at its bin.
        let full = (SIZE as f32 / 4.0).powi(2);
        let mut bands = [0.0; COUNT];
        for (i, band) in bands.iter_mut().enumerate() {
            let (a, b) = (self.edges[i], self.edges[i + 1]);
            let peak = (a..b.min(SIZE / 2 + 1)).map(|k| self.fft.power(k)).fold(0.0_f32, f32::max);
            let db = 10.0 * (peak / full).max(1e-12).log10();
            *band = ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0);
        }
        bands
    }
}

/// The transform of `SIZE` real samples, radix 2, over real and imaginary parts kept apart
/// (the passes run on whole slices, which the compiler turns into vector code).
struct Fft {
    /// Where each sample goes before the passes: its index with the bits reversed.
    rev: Vec<u16>,
    /// The turns of every pass, one pass after another: the pass that joins halves of `h`
    /// values has its `h` at `h - 1`.
    cos: Vec<f32>,
    sin: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Fft {
    fn new() -> Self {
        let bits = SIZE.trailing_zeros();
        let rev = (0..SIZE).map(|i| (i.reverse_bits() >> (usize::BITS - bits)) as u16).collect();
        let (mut cos, mut sin) = (Vec::with_capacity(SIZE - 1), Vec::with_capacity(SIZE - 1));
        let mut half = 1;
        while half < SIZE {
            for k in 0..half {
                let turn = -std::f64::consts::PI * k as f64 / half as f64;
                cos.push(turn.cos() as f32);
                sin.push(turn.sin() as f32);
            }
            half *= 2;
        }
        Self { rev, cos, sin, re: vec![0.0; SIZE], im: vec![0.0; SIZE] }
    }

    /// Transforms `samples` (`SIZE` of them).
    fn run(&mut self, samples: impl Iterator<Item = f32>) {
        for (x, &at) in samples.zip(&self.rev) {
            self.re[at as usize] = x;
        }
        // The first two passes at once: their turns are 1 and -i, and the samples are real.
        for (re, im) in self.re.chunks_exact_mut(4).zip(self.im.chunks_exact_mut(4)) {
            let (a0, a1, b0, b1) = (re[0] + re[1], re[0] - re[1], re[2] + re[3], re[2] - re[3]);
            re.copy_from_slice(&[a0 + b0, a1, a0 - b0, a1]);
            im.copy_from_slice(&[0.0, -b1, 0.0, b1]);
        }
        let mut half = 4;
        while half < SIZE {
            let (cos, sin) = (&self.cos[half - 1..2 * half - 1], &self.sin[half - 1..2 * half - 1]);
            for (re, im) in self.re.chunks_exact_mut(2 * half).zip(self.im.chunks_exact_mut(2 * half)) {
                let ((ar, br), (ai, bi)) = (re.split_at_mut(half), im.split_at_mut(half));
                for (((ar, br), (ai, bi)), (c, s)) in ar.iter_mut().zip(br).zip(ai.iter_mut().zip(bi)).zip(cos.iter().zip(sin)) {
                    let (tr, ti) = (*br * c - *bi * s, *br * s + *bi * c);
                    (*br, *bi) = (*ar - tr, *ai - ti);
                    (*ar, *ai) = (*ar + tr, *ai + ti);
                }
            }
            half *= 2;
        }
    }

    /// The squared size of bin `k` of the last transform.
    fn power(&self, k: usize) -> f32 {
        self.re[k] * self.re[k] + self.im[k] * self.im[k]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_matches_the_sum_it_stands_for() {
        let mut seed = 0x2545_F491_u32;
        let x: Vec<f32> = (0..SIZE)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();
        let mut fft = Fft::new();
        fft.run(x.iter().copied());
        for k in 0..=SIZE / 2 {
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (n, &v) in x.iter().enumerate() {
                let turn = -std::f64::consts::TAU * (k * n % SIZE) as f64 / SIZE as f64;
                re += v as f64 * turn.cos();
                im += v as f64 * turn.sin();
            }
            let want = (re * re + im * im) as f32;
            assert!((fft.power(k) - want).abs() <= 1e-3 * want.max(1.0), "bin {k}: {} != {want}", fft.power(k));
        }
    }
}