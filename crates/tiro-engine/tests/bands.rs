use tiro_engine::bands::{Bands, COUNT, HOP};

fn tone(hz: f32, dbfs: f32, n: usize) -> Vec<f32> {
    let amp = 10f32.powf(dbfs / 20.0);
    (0..n)
        .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / 16_000.0).sin())
        .collect()
}

#[test]
fn bands_silence_is_zero() {
    let mut b = Bands::new();
    assert_eq!(b.push(&vec![0.0; HOP]), Some([0.0; COUNT]));
}

#[test]
fn bands_come_once_per_hop() {
    let mut b = Bands::new();
    assert_eq!(b.push(&vec![0.0; HOP - 1]), None);
    assert!(b.push(&[0.0]).is_some());
}

#[test]
fn bands_tone_lights_its_band() {
    let mut b = Bands::new();
    let out = b.push(&tone(1_000.0, -20.0, 1_600)).unwrap();
    let max = (0..COUNT).max_by(|&i, &j| out[i].total_cmp(&out[j])).unwrap();
    // 100 Hz to 4 kHz in 7 log steps: 1 kHz is in the fifth band (index 4).
    assert_eq!(max, 4, "{out:?}");
    assert!(out[4] > 0.6, "{out:?}");
    assert!(out[0] < 0.1 && out[1] < 0.1, "{out:?}");
}
