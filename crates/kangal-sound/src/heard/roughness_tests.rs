// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tones that swell, against the model worked out apart from this program.

use super::*;

/// `level` is that of the whole, swelling included.
fn swelling(tone: f64, beats: f64, level: f64, depth: f64) -> Signal {
    let rate = 48_000.0;
    let at = |i: usize| {
        let t = i as f64 / rate;
        (1.0 + depth * (TAU * beats * t).sin()) * (TAU * tone * t).sin()
    };
    let mut values: Vec<f64> = (0..9600).map(at).collect();
    let square = values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64;
    let by = IN_AIR * 10f64.powf(0.05 * level) / square.sqrt();
    values.iter_mut().for_each(|v| *v *= by);
    Signal { rate, values }
}

fn of(sound: &Signal) -> f64 {
    roughness(sound, &|| false).unwrap().mean
}

#[test]
fn tones_that_swell_are_as_rough_as_the_model_says() {
    const BEATS: [f64; 8] = [30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 100.0, 150.0];
    #[rustfmt::skip]
    let known: [(f64, [f64; 8]); 7] = [
        (125.0, [0.315, 0.313, 0.277, 0.224, 0.167, 0.117, 0.044, 0.007]),
        (250.0, [0.334, 0.437, 0.447, 0.382, 0.336, 0.267, 0.152, 0.036]),
        (500.0, [0.483, 0.678, 0.742, 0.708, 0.661, 0.566, 0.373, 0.105]),
        (1000.0, [0.383, 0.606, 0.833, 0.967, 1.006, 0.977, 0.769, 0.376]),
        (2000.0, [0.341, 0.543, 0.760, 0.892, 0.949, 0.928, 0.795, 0.430]),
        (4000.0, [0.227, 0.363, 0.499, 0.587, 0.615, 0.607, 0.534, 0.312]),
        (8000.0, [0.156, 0.244, 0.334, 0.387, 0.399, 0.386, 0.321, 0.190]),
    ];
    for (tone, known) in known {
        for (beats, known) in BEATS.into_iter().zip(known) {
            let got = of(&swelling(tone, beats, 60.0, 1.0));
            assert!((got - known).abs() < 0.005, "{tone} {beats}: {got} {known}");
        }
    }
}

#[test]
fn it_grows_with_depth_and_level() {
    let unit = of(&swelling(1000.0, 70.0, 60.0, 1.0));
    assert!((unit - 1.0063).abs() < 0.005, "{unit}");
    let half = of(&swelling(1000.0, 70.0, 60.0, 0.5));
    assert!((half - 0.3861).abs() < 0.005, "{half}");
    let loud = of(&swelling(1000.0, 70.0, 80.0, 1.0));
    assert!((loud - 1.3777).abs() < 0.007, "{loud}");
    assert!(of(&swelling(1000.0, 70.0, 60.0, 0.0)) < 1e-3);
    // Nobody hears it.
    assert_eq!(of(&swelling(1000.0, 70.0, -20.0, 1.0)), 0.0);
}
