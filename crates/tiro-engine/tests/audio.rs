use tiro_engine::audio::{to_mono_16k, Blocks, Level, Resampler, BLOCK, RATE};
use std::time::Duration;

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn stereo_48k_becomes_mono_16k() {
    let mut pcm = Vec::new();
    for i in 0..48_000 {
        let v = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin() * 0.5;
        pcm.push(v);
        pcm.push(v);
    }
    let out = to_mono_16k(&pcm, 2, 48_000);
    assert_eq!(out.len(), RATE as usize);
    let (a, b) = (rms(&out), rms(&pcm));
    assert!((a - b).abs() / b < 0.02, "{a} vs {b}");
}

#[test]
fn blocks_regroup_odd_chunks() {
    let mut b = Blocks::default();
    let mut n = 0;
    for len in [1_000, 3_000, 1_200] {
        for blk in b.push(&vec![0.0; len]) {
            assert_eq!(blk.len(), BLOCK);
            n += 1;
        }
    }
    assert_eq!(n, 2);
    // 5 200 - 2 * 2 560 = 80 left; check by pushing the rest of a block.
    assert_eq!(b.push(&vec![0.0; BLOCK - 80]).len(), 1);
}

#[test]
fn level_is_throttled() {
    let mut l = Level::new(30);
    let block = vec![0.05_f32; BLOCK];
    let mut got = Vec::new();
    for i in 0..100 {
        if let Some(v) = l.push(&block, Duration::from_millis(i * 10)) {
            got.push(v);
        }
    }
    assert!(got.len() <= 30 && !got.is_empty(), "{}", got.len());
    assert!(got.iter().all(|v| (0.0..=1.0).contains(v)));
    assert!((got[0] - 0.4).abs() < 1e-3);
}

#[test]
fn wav_is_read_as_mono_16k() {
    let dir = std::env::temp_dir().join(format!("tiro-engine-wav-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.wav");
    let frames = 8_000u32; // 1 s at 8 kHz stereo
    let mut data = Vec::new();
    for _ in 0..frames {
        data.extend_from_slice(&8_000i16.to_le_bytes());
        data.extend_from_slice(&8_000i16.to_le_bytes());
    }
    let mut f = Vec::new();
    f.extend_from_slice(b"RIFF");
    f.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    f.extend_from_slice(b"WAVEfmt ");
    f.extend_from_slice(&16u32.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&2u16.to_le_bytes());
    f.extend_from_slice(&8_000u32.to_le_bytes());
    f.extend_from_slice(&(8_000u32 * 4).to_le_bytes());
    f.extend_from_slice(&4u16.to_le_bytes());
    f.extend_from_slice(&16u16.to_le_bytes());
    f.extend_from_slice(b"data");
    f.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.extend_from_slice(&data);
    std::fs::write(&path, f).unwrap();
    let pcm = tiro_engine::audio::read_wav(&path).unwrap();
    assert_eq!(pcm.len(), 16_000);
    assert!((pcm[100] - 8_000.0 / 32_768.0).abs() < 1e-3);
    std::fs::remove_dir_all(&dir).ok();
}

fn sine_48k_stereo(frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let v = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin() * 0.5;
            [v, v]
        })
        .collect()
}

#[test]
fn resampler_in_uneven_chunks_matches_one_piece() {
    let pcm = sine_48k_stereo(48_000);
    let mut whole = Resampler::new(2, 48_000);
    let one: Vec<f32> = whole.push(&pcm).to_vec();

    let mut parts = Resampler::new(2, 48_000);
    let mut chunked = Vec::new();
    let mut at = 0;
    for (n, size) in [441usize, 7, 1, 1_000, 480, 3, 960]
        .iter()
        .cycle()
        .enumerate()
    {
        if at >= pcm.len() {
            break;
        }
        // Whole frames only, as a sound card hands them over; the sizes vary on purpose.
        let len = (size * 2).min(pcm.len() - at);
        chunked.extend_from_slice(parts.push(&pcm[at..at + len]));
        at += len;
        assert!(n < 100_000);
    }
    assert_eq!(chunked.len(), one.len());
    for (a, b) in chunked.iter().zip(&one) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }
    // One second at 48 kHz is one second at 16 kHz, less the sample that waits for the next.
    assert!(one.len() >= 15_999 && one.len() <= 16_000, "{}", one.len());
}

#[test]
fn resampler_agrees_with_to_mono_16k() {
    let pcm = sine_48k_stereo(4_800);
    let reference = to_mono_16k(&pcm, 2, 48_000);
    let mut r = Resampler::new(2, 48_000);
    let out = r.push(&pcm).to_vec();
    for (a, b) in out.iter().zip(&reference) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }
}

#[test]
fn resampler_turns_non_finite_samples_into_silence() {
    let mut r = Resampler::new(1, RATE);
    let out = r
        .push(&[0.5, f32::NAN, f32::INFINITY, -0.25, f32::NEG_INFINITY])
        .to_vec();
    assert!(out.iter().all(|v| v.is_finite()));
    assert_eq!(out[..2], [0.5, 0.0]);
}

#[test]
fn blocks_finish_pads_the_rest_with_silence() {
    let mut b = Blocks::default();
    assert!(b.push(&vec![0.5; BLOCK + 100]).len() == 1);
    let last = b.finish().unwrap();
    assert_eq!(last.len(), BLOCK);
    assert!(last[..100].iter().all(|v| *v == 0.5));
    assert!(last[100..].iter().all(|v| *v == 0.0));
    assert!(b.finish().is_none());
    assert!(Blocks::default().finish().is_none());
}
