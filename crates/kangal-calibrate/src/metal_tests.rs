// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tensile tests made from a known metal.

use crate::metal::{fit, Form};
use crate::reading::{Mode, Test};

const YOUNG: f64 = 200_000.0;

fn near(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got}, not {want}");
}

/// The engineering curve of a metal that hardens as `hardening`, up to the
/// plastic strain `to`, its strain off by `zero` (the grips settle).
fn pulled(hardening: impl Fn(f64) -> f64, to: f64, zero: f64) -> Test {
    let first = hardening(0.0);
    let mut points: Vec<[f64; 2]> = (0..20)
        .map(|k| {
            let s = first * f64::from(k) / 20.0;
            let e = (s / YOUNG).exp_m1();
            [e + zero, s / (1.0 + e)]
        })
        .collect();
    for k in 0..=80 {
        let e = to * (f64::from(k) / 80.0).powi(2);
        let s = hardening(e);
        let strain = (e + s / YOUNG).exp_m1();
        points.push([strain + zero, s / (1.0 + strain)]);
    }
    Test {
        name: "pull".into(),
        mode: Mode::Tension,
        points,
    }
}

#[test]
fn swift_and_voce_come_back() {
    let swift = |e: f64| 530.0 * (0.004 + e).powf(0.22);
    // Beyond the even strain the force falls: n - e0 about 0.216.
    let found = fit(&pulled(swift, 0.35, 0.001), Form::Swift, None, 1.0).unwrap();
    let law = &found.law;
    println!("{law:?}");
    near(law.young, YOUNG, 5e-3);
    near(law.constants[0], 530.0, 5e-3);
    near(law.constants[2], 0.22, 1e-2);
    near(law.even, 0.216, 0.06);
    near(law.curve[30][0], 1.0, 1e-12);
    assert_eq!(law.curve[0][0], 0.0);
    assert!(found.notes[0].contains("guess"));

    let voce = |e: f64| 120.0 + 160.0 * (1.0 - (-14.0 * e).exp());
    let found = fit(&pulled(voce, 0.12, 0.0), Form::Voce, Some(YOUNG), 0.5).unwrap();
    let [first, more, rate] = found.law.constants;
    near(first, 120.0, 0.01);
    near(more, 160.0, 0.01);
    near(rate, 14.0, 0.02);
    assert!(!found.law.young_measured);
}

/// The proof stress lies on the curve 0.2 % beside the elastic line.
#[test]
fn the_proof_stress_is_read() {
    let hardening = |e: f64| 300.0 + 2_000.0 * e;
    let found = fit(&pulled(hardening, 0.05, 0.0), Form::Points, None, 0.0).unwrap();
    // At a plastic strain of 0.002, engineering.
    near(found.law.proof, 304.0, 0.006);
    assert!(found.law.curve.windows(2).all(|w| w[1][0] > w[0][0]));
    assert!(found.law.curve.windows(2).all(|w| w[1][1] >= w[0][1]));
}

/// Pressed and pulled, one metal has one true curve.
#[test]
fn a_pressed_specimen_gives_the_same_curve() {
    let swift = |e: f64| 530.0 * (0.004 + e).powf(0.22);
    let mut test = pulled(swift, 0.2, 0.0);
    for p in &mut test.points {
        // The true values with the other sign, back to engineering ones.
        let (e, s) = (p[0].ln_1p(), p[1] * (1.0 + p[0]));
        let strain = (-e).exp_m1();
        *p = [strain, -s / (1.0 + strain)];
    }
    let found = fit(&test, Form::Swift, Some(YOUNG), 0.5).unwrap();
    near(found.law.constants[0], 530.0, 0.01);
}

#[test]
fn an_elastic_test_says_nothing_of_hardening() {
    let points = (0..10).map(|k| [1e-4 * f64::from(k), 20.0 * f64::from(k)]);
    let test = Test {
        points: points.collect(),
        ..Test::default()
    };
    assert!(fit(&test, Form::Swift, None, 1.0).is_err());
}

/// Whatever made the points wins, whether it goes on rising or levels off.
#[test]
fn the_best_formula_is_the_one_that_made_the_points() {
    let swift = |e: f64| 530.0 * (0.004 + e).powf(0.22);
    let found = fit(&pulled(swift, 0.2, 0.0), Form::Best, Some(YOUNG), 0.5).unwrap();
    assert_eq!(found.law.form, Form::Swift);
    assert!(found.notes.iter().any(|n| n.starts_with("Score")));
    let voce = |e: f64| 150.0 + 120.0 * (1.0 - (-18.0 * e).exp());
    let found = fit(&pulled(voce, 0.12, 0.0), Form::Best, Some(YOUNG), 0.5).unwrap();
    assert_eq!(found.law.form, Form::Voce);
}
