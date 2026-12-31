// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// The levels of a machine and its loudness, ISO 532-1:2017, annex B.2.
#[test]
fn the_noise_of_a_machine_has_its_published_loudness() {
    let levels = [
        -60.0, -60.0, 78.0, 79.0, 89.0, 72.0, 80.0, 89.0, 75.0, 87.0, 85.0, 79.0, 86.0, 80.0, 71.0,
        70.0, 72.0, 71.0, 72.0, 74.0, 69.0, 65.0, 67.0, 77.0, 68.0, 58.0, 45.0, 30.0,
    ];
    let found = loudness(&levels, Field::Free).unwrap();
    assert!((found.sones - 83.296).abs() < 0.005, "{}", found.sones);
    assert!((found.phon() - 103.802).abs() < 0.005, "{}", found.phon());
    let sum: f64 = found.specific.iter().sum::<f64>() * 0.1;
    assert!((sum / found.sones - 1.0).abs() < 0.01);
    let around = loudness(&levels, Field::Diffuse).unwrap();
    assert!(around.sones > found.sones);
}

#[test]
fn silence_and_what_is_too_loud() {
    let quiet = loudness(&[-60.0; BANDS], Field::Free).unwrap();
    assert_eq!((quiet.sones, quiet.sharpness()), (0.0, 0.0));
    assert!(loudness(&[121.0; BANDS], Field::Free).is_err());
    assert!(loudness(&[f64::NAN; BANDS], Field::Free).is_err());
    // Ten more phon: twice as loud.
    assert!((phon(4.0) - 60.0).abs() < 1e-12 && phon(0.0) >= 2.7);
}

/// A narrow noise at 1 kHz with 60 dB is what sharpness counts from.
#[test]
fn sharpness_rises_with_the_place() {
    let of = |band: usize| {
        let mut levels = [-60.0; BANDS];
        levels[band] = 60.0;
        loudness(&levels, Field::Free).unwrap().sharpness()
    };
    assert!((of(16) - 1.0).abs() < 0.06, "{}", of(16));
    assert!(of(10) < of(16) && of(16) < of(22) && of(22) < of(26));
}
