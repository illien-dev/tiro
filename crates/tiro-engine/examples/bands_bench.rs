//! The cost of the bars' bands per second of audio, and their values for a fixed
//! signal (to compare two implementations).
use std::time::Instant;
use tiro_engine::bands::{Bands, HOP};

fn main() {
    // A deterministic voice-like signal: three tones and noise from a small generator.
    let mut seed = 0x2545_F491_u32;
    let pcm: Vec<f32> = (0..16_000 * 60)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let t = i as f32 / 16_000.0;
            let noise = (seed as f32 / u32::MAX as f32 - 0.5) * 0.05;
            0.2 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.1 * (std::f32::consts::TAU * 1_300.0 * t).sin()
                + 0.05 * (std::f32::consts::TAU * 3_100.0 * t).sin()
                + noise
        })
        .collect();
    let mut sum = [0.0_f64; tiro_engine::bands::COUNT];
    let mut best = f64::MAX;
    for _ in 0..20 {
        let mut b = Bands::new();
        let start = Instant::now();
        let mut local = [0.0_f64; tiro_engine::bands::COUNT];
        for chunk in pcm.chunks(HOP) {
            if let Some(out) = b.push(chunk) {
                for (s, o) in local.iter_mut().zip(out) {
                    *s += o as f64;
                }
            }
        }
        best = best.min(start.elapsed().as_secs_f64());
        sum = local;
    }
    println!("ms per minute of audio (best of 20): {:.3}", best * 1000.0);
    println!("us per hop: {:.3}", best * 1e6 / (pcm.len() / HOP) as f64);
    println!("sum of bands: {sum:.3?}");
}
