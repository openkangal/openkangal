// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shafts that are not round, against the closed forms of one mass on two
//! stiffnesses that turn with it (docs/design/uneven-shaft.md).

use kangal_response::never;
use kangal_rotor::*;
use std::f64::consts::PI;

/// Own speeds of the mass along the soft and the hard way, rad/s.
const SOFT: f64 = 100.0;
const HARD: f64 = 120.0;

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

/// A mass of 1 in the middle of a shaft of nearly no mass on two very stiff
/// bearings; `damping` acts on the mass from outside, of the critical one at
/// the mean speed.
fn one_mass(angle: f64, damping: f64) -> UnevenRotor {
    let mean = 0.5 * (SOFT * SOFT + HARD * HARD);
    let part = (HARD * HARD - SOFT * SOFT) / (HARD * HARD + SOFT * SOFT);
    let (length, second) = (1.0f64, PI / 64.0 * 0.02f64.powi(4));
    // k = 48 E I / L³ for a mass of 1.
    let young = mean * length.powi(3) / (48.0 * second);
    let piece = |gap| ShaftPiece {
        gap,
        outer: 0.02,
        inner: 0.0,
        young,
        poisson: 0.3,
        density: 1e-6,
        loss_time: 0.0,
    };
    let mut bearings = vec![Bearing::even(0, 1e13, 0.0), Bearing::even(2, 1e13, 0.0)];
    if damping > 0.0 {
        bearings.push(Bearing::even(1, 0.0, 2.0 * damping * 110.0));
    }
    UnevenRotor {
        rotor: Rotor {
            stations: vec![0.0, 0.5 * length, length],
            shaft: vec![piece(0), piece(1)],
            discs: vec![Disc {
                station: 1,
                mass: 1.0,
                polar: 0.0,
                diametral: 0.0,
            }],
            bearings,
            without_shear: true,
            housing: None,
        },
        shaft: vec![OutOfRound { part, angle }; 2],
    }
}

/// Between its two critical speeds nothing holds it; at 110 rad/s it grows
/// with 9.959 1/s, and only strong damping from outside stops that.
#[test]
fn between_its_two_critical_speeds_it_swings_up() {
    // Where the hard way stands on the shaft does not matter.
    for angle in [0.0, 0.7] {
        let r = one_mass(angle, 0.0);
        for (speed, want) in [(99.9, 0.0), (100.1, 1.404), (110.0, 9.959), (120.1, 0.0)] {
            let got = r.growth(speed).unwrap();
            assert!((got - want).abs() < 2e-3, "{got} at {speed}");
        }
        // Of three steps none falls between 100 and 120: they are found.
        let bands = r.bands(250.0, 3, &never).unwrap();
        let [band] = bands[..] else {
            panic!("{bands:?}");
        };
        near("its beginning", band.from, SOFT, 1e-5);
        near("its end", band.to, HARD, 1e-5);
        near("its growth", band.growth, 10.0, 0.01);
    }
    let least = |damping: f64| {
        let bands = one_mass(0.0, damping).bands(200.0, 40, &never).unwrap();
        bands.iter().map(|b| b.growth).fold(0.0, f64::max)
    };
    assert!((least(0.01) - 8.86).abs() < 0.05);
    assert!((least(0.08) - 1.19).abs() < 0.05);
    assert_eq!(least(0.10), 0.0);
}

/// The weight shakes it at `w1 w2 / sqrt(2 (w1² + w2²))`, near half its
/// critical speed, and twice a turn.
#[test]
fn the_weight_shakes_it_at_half_speed() {
    let r = one_mass(0.3, 0.0);
    let half = SOFT * HARD / (2.0 * (SOFT * SOFT + HARD * HARD)).sqrt();
    near("the speed", half, 54.32145, 1e-6);
    let twice = |speed: f64| r.sagging(speed, 9.81).unwrap().twice;
    assert!(twice(half * 1.000_01) > 1e3 * twice(20.0));
    // Slowly turned it sags by the mean of both ways, and by half their
    // difference to both sides.
    let (soft, hard) = (9.81 / (SOFT * SOFT), 9.81 / (HARD * HARD));
    let slow = r.sagging(1e-3, 9.81).unwrap();
    near("the sag", slow.sag, 0.5 * (soft + hard), 1e-4);
    near("twice a turn", slow.twice, 0.5 * (soft - hard), 1e-4);
}

/// A round shaft: no band, no swinging under its weight, and the same critical
/// speeds and growth as seen from outside.
#[test]
fn a_round_shaft_stays_what_it_was() {
    let mut r = one_mass(0.0, 0.0);
    r.shaft = vec![OutOfRound::default(); 2];
    r.rotor.discs[0].polar = 2e-3;
    r.rotor.discs[0].diametral = 1.2e-3;
    assert!(r.bands(300.0, 30, &never).unwrap().is_empty());
    let own = r.sagging(40.0, 9.81).unwrap();
    assert!(own.twice < 1e-9 * own.sag, "{own:?}");
    // The loss of the material drives it above its critical speed.
    for p in &mut r.rotor.shaft {
        p.loss_time = 1e-4;
    }
    let speed = 200.0;
    let outside = r.rotor.whirls(speed, 6).unwrap();
    let outside = outside.iter().map(|w| w.growth).fold(f64::MIN, f64::max);
    assert!(outside > 0.0);
    near("the growth", r.growth(speed).unwrap(), outside, 1e-4);
}

/// Bearings that are stiffer one way have no axes in which all stands still.
#[test]
fn uneven_bearings_are_refused() {
    let mut r = one_mass(0.0, 0.0);
    r.rotor.bearings[0].points[0].stiffness[1][1] *= 0.5;
    let why = r.growth(50.0).unwrap_err().to_string();
    assert!(why.contains("stiffer one way"), "{why}");
}
