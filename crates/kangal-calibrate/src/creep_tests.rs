// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep laws out of curves made with a known one.

use crate::creep::{fit, strain, Test};
use kangal_matdata::CreepRateAt;

const LAW: CreepRateAt = CreepRateAt {
    log_factor: 18.0,
    stress_exponent: 4.5,
    activation: 390_000.0,
    time_exponent: 0.6,
};

fn curve(stress: f64, kelvin: f64) -> Test {
    let at = |k: i32| 10.0 * f64::from(k * k);
    Test {
        name: format!("{stress} MPa"),
        stress,
        kelvin,
        points: (1..=12)
            .map(|k| [at(k), strain(&LAW, stress, kelvin, at(k))])
            .collect(),
    }
}

#[test]
fn the_law_comes_back_from_its_curves() {
    let tests = [
        curve(100.0, 873.0),
        curve(140.0, 873.0),
        curve(100.0, 923.0),
    ];
    let found = fit(&tests, None).unwrap();
    let law = found.law;
    assert!((law.stress_exponent - 4.5).abs() < 1e-6, "{law:?}");
    assert!((law.activation / 390_000.0 - 1.0).abs() < 1e-6);
    assert!((law.time_exponent - 0.6).abs() < 1e-6);
    assert!(found.mean_off < 1e-6);
}

#[test]
fn one_temperature_needs_the_activation_energy() {
    let tests = [curve(100.0, 873.0), curve(140.0, 873.0)];
    assert!(fit(&tests, None).is_err());
    let found = fit(&tests, Some(390_000.0)).unwrap();
    assert!((found.law.log_factor - 18.0).abs() < 1e-6);
    assert!(found.notes[0].contains("given"));
    assert!(fit(&tests[..1], Some(390_000.0)).is_err());
}
