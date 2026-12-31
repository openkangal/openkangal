// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

#[test]
fn levels_of_known_sounds() {
    // One pascal as the root of the mean square is 94 dB in air.
    let one = of_pressure(2f64.sqrt(), IN_AIR);
    assert!((one - 93.979).abs() < 1e-3, "{one}");
    assert!((of_power(1.0, POWER) - 120.0).abs() < 1e-12);
    // Two equal tones are 3 dB louder than one.
    assert!((together([60.0, 60.0]) - 63.0103).abs() < 1e-4);
}

/// Values of table 3 of the standard, given there to 0.1 dB at the exact
/// frequencies.
#[test]
fn the_ear_hears_low_tones_less() {
    let known = [
        (10f64.powf(1.8), -26.2),
        (10f64.powf(2.1), -16.1),
        (10f64.powf(2.4), -8.6),
        (1000.0, 0.0),
        (10f64.powf(3.6), 1.0),
        (10f64.powf(3.9), -1.1),
    ];
    for (f, a) in known {
        assert!((a_weighting(f) - a).abs() < 0.06, "{f}: {}", a_weighting(f));
    }
}

/// Of the same table: the C weighting only takes the ends away.
#[test]
fn loud_sounds_are_heard_more_evenly() {
    let known = [
        (1.5, -3.0),
        (2.0, -0.3),
        (3.0, 0.0),
        (3.6, -0.8),
        (3.9, -3.0),
    ];
    for (n, c) in known {
        let f = 10f64.powf(n);
        assert!((c_weighting(f) - c).abs() < 0.06, "{f}: {}", c_weighting(f));
    }
}

/// The third weighting lies between the two (the table of old meters). All
/// three meet at 1 kHz, so above it their order is turned round.
#[test]
fn old_meters_lie_between() {
    for (f, b) in [
        (50.0, -11.6),
        (100.0, -5.6),
        (1000.0, 0.0),
        (10_000.0, -4.3),
    ] {
        let own = b_weighting(f);
        assert!((own - b).abs() < 0.1, "{f}: {own}");
        let (a, c) = (a_weighting(f), c_weighting(f));
        assert!((a.min(c)..=a.max(c)).contains(&own), "{f}: {a} {own} {c}");
    }
}

#[test]
fn bands_follow_each_other_without_a_gap() {
    let bands = thirds(31.5, 8000.0);
    assert_eq!(bands.len(), 25);
    assert!(bands
        .windows(2)
        .all(|w| (w[0].high / w[1].low - 1.0).abs() < 1e-12));
    assert!((bands[15].middle - 1000.0).abs() < 1e-9);
    let tones = [(990.0, 50.0), (1010.0, 50.0), (2000.0, 40.0)];
    let levels = in_bands(&bands, &tones);
    assert!((levels[15].unwrap() - 53.0103).abs() < 1e-4);
    assert_eq!(levels.iter().flatten().count(), 2);
    assert!(thirds(0.0, 100.0).is_empty());
}
