// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of S-N and stress-strain curves.

use crate::curve::{
    AfterEnd, AfterLast, CurveAt, Hardening, Life, SnCurves, StrainMeasure, StrainPart,
    StressMeasure, StressStrain,
};
use crate::*;

const T: f64 = ROOM_TEMPERATURE;

fn sn(points: &[[f64; 2]], after_last: AfterLast) -> SnCurves {
    SnCurves {
        stress: StressMeasure::Amplitude,
        stress_ratio: Some(-1.0),
        unit: Unit::MPa,
        after_last,
        curves: vec![CurveAt::any(points)],
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

fn cycles(life: Result<Life, DataError>) -> f64 {
    match life {
        Ok(Life::Cycles(n)) => n,
        other => panic!("{other:?}"),
    }
}

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

#[test]
fn a_power_law_is_reproduced_between_its_ends() {
    // N = 1e6 (200/S)^5 from 1e3 to 1e6 cycles.
    let first = 200.0 * 1000.0_f64.powf(0.2);
    let c = sn(&[[1e3, first], [1e6, 200.0]], AfterLast::Endless);
    near(
        cycles(c.life_at(T, 300.0)),
        1e6 * (200.0 / 300.0_f64).powi(5),
        1e-10,
    );
    near(cycles(c.life_at(T, first)), 1e3, 1e-12);
    near(cycles(c.life_at(T, 200.0)), 1e6, 1e-12);
    assert_eq!(c.life_at(T, 199.0), Ok(Life::Endless));
    assert!(matches!(
        c.life_at(T, first + 1.0),
        Err(DataError::AboveCurve { .. })
    ));
    let on = SnCurves {
        after_last: AfterLast::Extrapolate,
        ..c.clone()
    };
    near(cycles(on.life_at(T, 100.0)), 32e6, 1e-10);
    let end = SnCurves {
        after_last: AfterLast::Refuse,
        ..c
    };
    assert!(matches!(
        end.life_at(T, 100.0),
        Err(DataError::BelowCurve { .. })
    ));
}

/// A shallow slope carried on to hardly any stress gives more cycles than a
/// number holds.
#[test]
fn a_life_beyond_all_numbers_is_endless() {
    // N = 1e6 (200/S)^40.
    let first = 200.0 * 1000.0_f64.powf(1.0 / 40.0);
    let c = sn(&[[1e3, first], [1e6, 200.0]], AfterLast::Extrapolate);
    near(cycles(c.life_at(T, 100.0)), 1e6 * 2.0_f64.powi(40), 1e-9);
    for amplitude in [1e-6, f64::MIN_POSITIVE, 0.0] {
        assert_eq!(c.life_at(T, amplitude), Ok(Life::Endless), "{amplitude}");
    }
}

#[test]
fn a_level_part_gives_the_shorter_life() {
    let c = sn(
        &[[1e3, 400.0], [1e6, 200.0], [1e8, 200.0]],
        AfterLast::Extrapolate,
    );
    near(cycles(c.life_at(T, 200.0)), 1e6, 1e-12);
    assert!(matches!(
        c.life_at(T, 150.0),
        Err(DataError::BelowCurve { .. })
    ));
}

#[test]
fn the_curve_between_two_temperatures_has_the_mean_stress() {
    let mut c = sn(&[], AfterLast::Refuse);
    c.curves = vec![
        CurveAt::at(300.0, &[[1e3, 400.0], [1e6, 200.0]]),
        CurveAt::at(500.0, &[[1e4, 200.0], [1e7, 100.0]]),
    ];
    let p = c.amplitudes_at(400.0).unwrap();
    // Only the cycles both curves have.
    assert_eq!((p[0][0], p[p.len() - 1][0]), (1e4, 1e6));
    // At 1e4 cycles the first has 400 / 2^(1/3).
    near(p[0][1], 0.5 * (400.0 / 2.0_f64.cbrt() + 200.0), 1e-12);
    assert!(matches!(
        c.life_at(600.0, 100.0),
        Err(DataError::OutsideTable { .. })
    ));
    c.curves[0].temperature = None;
    assert_eq!(c.check(), Err(DataError::CurveTemperatures));
}

#[test]
fn broken_curves_are_refused_by_name() {
    let check = |p: &[[f64; 2]]| sn(p, AfterLast::Refuse).check();
    assert_eq!(check(&[[1e3, 100.0]]), Err(DataError::TooFewPoints));
    assert_eq!(
        check(&[[1e3, 100.0], [1e3, 90.0]]),
        Err(DataError::CurveNotRising)
    );
    assert_eq!(
        check(&[[1e3, 100.0], [1e4, 110.0]]),
        Err(DataError::StressRises)
    );
    assert_eq!(
        check(&[[1e3, 100.0], [1e4, 0.0]]),
        Err(DataError::NotPositive(0.0))
    );
    let mut c = sn(&[[1e3, 100.0], [1e4, 90.0]], AfterLast::Refuse);
    c.stress_ratio = Some(1.0);
    assert_eq!(c.check(), Err(DataError::BadArgument(1.0)));
}

fn tensile(measure: StrainMeasure, strain: StrainPart, points: &[[f64; 2]]) -> StressStrain {
    StressStrain {
        measure,
        strain,
        unit: Unit::MPa,
        after_end: AfterEnd::Refuse,
        curves: vec![CurveAt::any(points)],
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

const E: f64 = 200_000.0;

#[test]
fn the_elastic_part_of_a_total_curve_is_taken_off() {
    // Yield at 400 MPa and a strain of 0.002, then 500 MPa at 0.0525.
    let c = tensile(
        StrainMeasure::True,
        StrainPart::Total,
        &[[0.0, 0.0], [0.002, 400.0], [0.0525, 500.0]],
    );
    let h = c.hardening_at(T, |_| Ok(E)).unwrap();
    assert_eq!(h.points.len(), 2);
    assert_eq!(h.points[0], [0.0, 400.0]);
    near(h.points[1][0], 0.05, 1e-12);
    let (stress, slope) = h.stress(0.025).unwrap();
    near(stress, 450.0, 1e-12);
    near(slope, 2000.0, 1e-10);
    assert!(matches!(h.stress(0.06), Err(DataError::BeyondCurve { .. })));
}

#[test]
fn engineering_values_become_true_ones() {
    let c = tensile(
        StrainMeasure::Engineering,
        StrainPart::Total,
        &[[0.0, 0.0], [0.002, 400.0], [0.1, 500.0]],
    );
    let h = c.hardening_at(T, |_| Ok(E)).unwrap();
    // 500 · 1.1 = 550 MPa; ln 1.1 - 550/200000 = 0.0925602.
    near(h.points[1][1], 550.0, 1e-12);
    near(h.points[1][0], 0.092_560_18, 1e-7);
    near(h.points[0][1], 400.8, 1e-12);
}

#[test]
fn a_curve_that_does_not_fit_is_refused() {
    let run = |strain, points: &[[f64; 2]]| {
        tensile(StrainMeasure::True, strain, points)
            .hardening_at(T, |_| Ok(E))
            .unwrap_err()
    };
    // 400 MPa at 0.001: twice as stiff as E.
    let stiff = [[0.0, 0.0], [0.001, 400.0], [0.05, 500.0]];
    assert_eq!(run(StrainPart::Total, &stiff), DataError::NotOfThisModulus);
    let late = [[0.01, 400.0], [0.05, 500.0]];
    assert_eq!(run(StrainPart::Plastic, &late), DataError::NoYieldPoint);
    let necking = [[0.0, 400.0], [0.1, 500.0], [0.2, 450.0]];
    assert_eq!(run(StrainPart::Plastic, &necking), DataError::StressFalls);
}

#[test]
fn hardening_between_temperatures_and_ideal_plasticity() {
    let mut c = tensile(StrainMeasure::True, StrainPart::Plastic, &[]);
    c.curves = vec![
        CurveAt::at(300.0, &[[0.0, 400.0], [0.1, 500.0]]),
        CurveAt::at(500.0, &[[0.0, 200.0], [0.05, 220.0], [0.2, 260.0]]),
    ];
    c.after_end = AfterEnd::Hold;
    let h = c.hardening_at(350.0, |_| Ok(E)).unwrap();
    // A quarter of the way: 0.75 · 400 + 0.25 · 200.
    near(h.points[0][1], 350.0, 1e-12);
    // At 0.05: 0.75 · 450 + 0.25 · 220.
    near(h.stress(0.05).unwrap().0, 392.5, 1e-12);
    let end = h.stress(0.1).unwrap();
    assert_eq!(h.stress(1.0).unwrap(), end);
    assert_eq!(end.1, 0.0);
}

#[test]
fn a_hardening_curve_without_points_is_refused() {
    let of = |points: Vec<[f64; 2]>| Hardening {
        points,
        after_end: AfterEnd::Refuse,
    };
    assert_eq!(of(vec![]).stress(0.0), Err(DataError::TooFewPoints));
    let one = of(vec![[0.0, 300.0]]);
    assert_eq!(one.stress(0.0), Err(DataError::TooFewPoints));
}

#[test]
fn the_yield_point_of_a_strong_alloy_fits_its_modulus() {
    // 1200 MPa over 110 GPa: 1.1 % elastic, 1.8e-4 off as true values.
    let curve = StressStrain {
        measure: StrainMeasure::Engineering,
        strain: StrainPart::Plastic,
        unit: Unit::MPa,
        after_end: AfterEnd::Refuse,
        curves: vec![CurveAt::any(&[[0.0, 1200.0], [0.05, 1300.0]])],
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    };
    let h = curve.hardening_at(ROOM_TEMPERATURE, |_| Ok(110_000.0));
    let start = h.unwrap().points[0];
    assert_eq!(start[0], 0.0);
    assert!((start[1] - 1200.0 * (1.0 + 1200.0 / 110_000.0)).abs() < 1e-9);
}
