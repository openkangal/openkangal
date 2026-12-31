// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep rupture and creep strain against hand calculations and the tables
//! of the reports they come from.

use super::{LarsonMiller, Norton, Origin, RateTest, RuptureTest};
use crate::curve_tests::near;
use kangal_matdata::{MasterCurve, Material, Quality, Unit, Value};

/// `P = 1000 (32 - 4 lg s)`, C = 20.
fn line() -> LarsonMiller {
    let p = |s: f64| [s, 1000.0 * (32.0 - 4.0 * s.log10())];
    LarsonMiller {
        constant: 20.0,
        points: vec![p(50.0), p(100.0), p(500.0)],
        temperatures: [800.0, 1100.0],
        scatter: 0.2,
        origin: Origin::default(),
    }
}

/// 100 MPa at 1000 K: P = 24 000, lg t = 4.
#[test]
fn the_parameter_by_hand() {
    let l = line();
    near(l.hours(100.0, 1000.0), 1e4, 1e-9);
    // At 960 K lg t = 5; 25 K more at the same stress cost 4000 hours.
    near(l.hours(100.0, 960.0), 1e5, 1e-9);
    near(l.strength(1e4, 1000.0), 100.0, 1e-9);
    // The end pieces go on.
    near(l.hours(10.0, 1000.0), 1e8, 1e-6);
    assert!(l.covers(100.0, 1000.0) && !l.covers(10.0, 1000.0) && !l.covers(100.0, 1200.0));
    assert_eq!(l.hours(0.0, 1000.0), f64::INFINITY);
    near(
        l.lowered(1.65).hours(100.0, 1000.0),
        10f64.powf(4.0 - 0.33),
        1e-9,
    );
}

/// Tests made from a known law give its constant and its curve back.
#[test]
fn a_fit_finds_the_law_of_the_tests() {
    let l = line();
    let mut tests = Vec::new();
    for temperature in [850.0, 950.0, 1050.0] {
        for stress in [60.0, 120.0, 300.0] {
            tests.push(RuptureTest {
                temperature,
                stress,
                hours: l.hours(stress, temperature),
            });
        }
    }
    let fitted = LarsonMiller::fitted(&tests, Origin::default()).unwrap();
    near(fitted.constant, 20.0, 1e-6);
    near(fitted.hours(200.0, 1000.0), l.hours(200.0, 1000.0), 1e-5);
    assert!(fitted.scatter < 1e-6);
    assert!(LarsonMiller::fitted(&tests[..3], Origin::default()).is_err());
    // Longer life at more stress is no strength.
    let turned = [(100.0, 10.0), (200.0, 1000.0)].map(|(stress, hours)| RuptureTest {
        temperature: 1000.0,
        stress,
        hours,
    });
    assert!(LarsonMiller::through(&turned, 20.0, Origin::default()).is_err());
}

/// lg t of alloy 718 after equation 5 of ORNL/TM-7134, for the average lot.
fn log_hours_718(stress: f64, temperature: f64) -> f64 {
    let x = stress.log10();
    139.47 + x * (-166.381 + x * (77.007 - 11.297 * x)) - 0.010_352_7 * temperature * x
}

/// The equation as typed in gives the table of the report: its smallest
/// stresses are those of the mean life less 1.65 standard errors of 0.381.
/// The points of the material library lie on the equation.
#[test]
fn alloy_718_follows_its_report() {
    for (celsius, hours, stress) in [
        (649.0, 100.0, 629.0),
        (649.0, 1000.0, 478.0),
        (593.0, 1000.0, 718.0),
        (538.0, 10_000.0, 807.0),
        (704.0, 100.0, 391.0),
    ] {
        let mean: f64 = log_hours_718(stress, celsius + 273.15);
        let error = 0.1450f64.sqrt();
        let off = mean - 1.65 * error - f64::log10(hours);
        assert!(off.abs() < 0.04, "{celsius} °C, {stress} MPa: {off}");
    }
    let alloy = library("Nickel alloy 718, aged");
    for [t, stress, hours] in alloy.creep_rupture.tests.as_ref().unwrap().all() {
        let off = log_hours_718(stress, t) - hours.log10();
        assert!(off.abs() < 2e-3, "{t} K, {stress} MPa: {off}");
    }
    // One curve for all temperatures stays close to the equation.
    let l = LarsonMiller::of(&alloy).unwrap();
    for (celsius, stress) in [
        (550.0, 1000.0),
        (600.0, 750.0),
        (650.0, 600.0),
        (690.0, 400.0),
    ] {
        let t = celsius + 273.15;
        assert!(l.covers(stress, t));
        let off = l.hours(stress, t).log10() - log_hours_718(stress, t);
        assert!(off.abs() < 0.1, "{celsius} °C, {stress} MPa: {off}");
    }
    assert!(l.scatter > 0.38 && l.scatter < 0.39, "{}", l.scatter);
}

fn library(name: &str) -> Material {
    kangal_matdata::builtin::find(name).unwrap()
}

#[test]
fn cast_alloys_give_back_their_tests() {
    let l = LarsonMiller::of(&library("Nickel alloy 247, cast")).unwrap();
    near(l.hours(25.0 * 6.894_757, 1255.372), 126.6, 1e-3);
    near(
        l.hours(45.0 * 6.894_757, 1144.261),
        (818.0f64 * 724.6).sqrt(),
        1e-3,
    );
    assert!(!l.covers(500.0, 1100.0));
    // Twelve rounded points of a table: within half a step of lg t.
    let alloy = library("Nickel alloy 713C, cast");
    let l = LarsonMiller::of(&alloy).unwrap();
    assert!((12.0..25.0).contains(&l.constant), "{}", l.constant);
    assert!(l.scatter < 0.25, "{}", l.scatter);
    for [t, stress, hours] in alloy.creep_rupture.tests.as_ref().unwrap().all() {
        let off = (l.hours(stress, t) / hours).log10();
        assert!(off.abs() < 0.5, "{t} K, {stress} MPa: {off}");
    }
}

#[test]
fn a_material_gives_its_master_curve_and_its_creep_rate() {
    let mut m = library("Steel");
    assert!(LarsonMiller::of(&m).is_err() && Norton::of(&m, 900.0).is_err());
    m.creep_rupture.master = Some(MasterCurve {
        constant: 20.0,
        unit: Unit::Ksi,
        points: vec![[10.0, 28_000.0], [50.0, 23_000.0]],
        temperatures: [900.0, 1100.0],
        scatter: 0.2,
        quality: Quality::Measured,
        source: "Our tests".into(),
        note: String::new(),
    });
    let l = LarsonMiller::of(&m).unwrap();
    // P = 28 000 K at 10 ksi: lg t = 28 - 20.
    near(l.hours(68.947_57, 1000.0), 1e8, 1e-3);
    assert_eq!(l.origin, Origin::new(Quality::Measured, "Our tests"));
    let number = |v| Some(Value::constant(v, Unit::One));
    m.creep_rate.log_factor = number(10.0);
    m.creep_rate.stress_exponent = number(4.0);
    m.creep_rate.activation = Some(Value::constant(300.0, Unit::KJPerMol));
    let law = Norton::of(&m, 900.0).unwrap();
    near(law.activation, 3e5, 1e-12);
    assert_eq!((law.log_factor, law.time_exponent), (10.0, 1.0));
}

#[test]
fn a_creep_law_from_rates_and_its_strain() {
    // Rate 1e-6 at 100 MPa and 1000 K, n = 5, Q = 400 kJ/mol.
    let (n, q, r) = (5.0, 400_000.0, 8.314_462_618);
    let rate =
        |s: f64, t: f64| 1e-6 * (s / 100.0f64).powf(n) * (-q / r * (1.0 / t - 1.0 / 1000.0)).exp();
    let test = |stress: f64, temperature: f64| RateTest {
        temperature,
        stress,
        rate: rate(stress, temperature),
    };
    let tests = [
        test(100.0, 1000.0),
        test(200.0, 1000.0),
        test(150.0, 1100.0),
    ];
    let law = Norton::fitted(&tests, Origin::default()).unwrap();
    near(law.stress_exponent, n, 1e-9);
    near(law.activation, q, 1e-9);
    near(law.strain(100.0, 1000.0, 5000.0), 5e-3, 1e-9);
    near(law.hours_to(0.01, 100.0, 1000.0), 1e4, 1e-9);
    let slowing = Norton {
        time_exponent: 0.4,
        ..law
    };
    // Two halves are the whole, whatever was reached before.
    let half = slowing.strain(150.0, 1050.0, 500.0);
    near(
        slowing.after(half, 150.0, 1050.0, 500.0),
        slowing.strain(150.0, 1050.0, 1000.0),
        1e-9,
    );
}
