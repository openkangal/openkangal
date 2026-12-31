// SPDX-License-Identifier: AGPL-3.0-or-later
//! Critical speeds over the stiffness of the bearings, against closed forms
//! (docs/design/rotor-dynamics.md, "The map").

use kangal_response::never;
use kangal_rotor::*;
use std::f64::consts::PI;

const LENGTH: f64 = 400.0;
const WIDE: f64 = 10.0;
const YOUNG: f64 = 210_000.0;

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

/// A shaft of `density` with `disc` in its middle, bearings at both ends.
fn rotor(density: f64, disc: Disc) -> Rotor {
    let count = 9;
    Rotor {
        stations: (0..count)
            .map(|i| LENGTH * i as f64 / (count - 1) as f64)
            .collect(),
        shaft: (0..count - 1)
            .map(|gap| ShaftPiece {
                gap,
                outer: WIDE,
                inner: 0.0,
                young: YOUNG,
                poisson: 0.3,
                density,
                loss_time: 0.0,
            })
            .collect(),
        discs: vec![disc],
        bearings: vec![Bearing::even(0, 1.0, 0.0), Bearing::even(8, 1.0, 0.0)],
        housing: None,
        without_shear: true,
    }
}

const DISC: Disc = Disc {
    station: 4,
    mass: 0.002,
    polar: 0.0,
    diametral: 1e-6,
};

/// The springs of both bearings and that of the shaft one after the other;
/// soft bearings let it bounce as one body, on hard ones only the shaft
/// gives.
#[test]
fn a_disc_between_two_springs() {
    let own = rotor(1e-14, DISC);
    let shaft = 48.0 * YOUNG * PI * WIDE.powi(4) / 64.0 / LENGTH.powi(3);
    let first = |k: f64| own.criticals_on(k, 1).unwrap()[0];
    for k in [1.0, 30.0, 1000.0, 1e6] {
        let both = 1.0 / (1.0 / shaft + 1.0 / (2.0 * k));
        near("in series", first(k), (both / DISC.mass).sqrt(), 1e-6);
    }
    near("soft", first(1e-3), (2e-3 / DISC.mass).sqrt(), 1e-4);
    near("hard", first(1e9), (shaft / DISC.mass).sqrt(), 1e-4);
}

/// What the diagram over the speed finds one after the other is on the map,
/// also with a wheel whose turning stiffens it.
#[test]
fn the_map_goes_through_the_critical_speeds() {
    let wheel = Disc {
        station: 2,
        mass: 0.002,
        polar: 1.2,
        diametral: 0.7,
    };
    let mut own = rotor(7.85e-9, wheel);
    for k in [200.0, 5000.0] {
        own.bearings = vec![Bearing::even(0, k, 0.0), Bearing::even(8, k, 0.0)];
        let speeds: Vec<f64> = (0..=40).map(|i| 100.0 * f64::from(i)).collect();
        let found = own.campbell(&speeds, 6, &[1.0], &never).unwrap();
        let with: Vec<f64> = (found.criticals.iter())
            .filter(|c| c.sense > 0.9)
            .map(|c| c.speed)
            .collect();
        let map = own.criticals_on(k, with.len()).unwrap();
        assert!(!with.is_empty() && map.len() == with.len());
        for (a, b) in map.iter().zip(&with) {
            near("a critical speed", *a, *b, 1e-6);
        }
    }
}

#[test]
fn lines_rise_with_the_stiffness() {
    let own = rotor(7.85e-9, DISC);
    let stiffness: Vec<f64> = (0..20).map(|i| 10f64.powf(0.3 * f64::from(i))).collect();
    let map = own.critical_map(&stiffness, 3, &never).unwrap();
    assert_eq!(map.len(), 3);
    for line in &map {
        assert_eq!(line.len(), stiffness.len());
        assert!(line.windows(2).all(|w| w[1][1] >= w[0][1] * (1.0 - 1e-9)));
    }
    let mut loose = own;
    loose.bearings.pop();
    assert_eq!(loose.criticals_on(10.0, 1), Err(RotorError::NotHeld));
}
