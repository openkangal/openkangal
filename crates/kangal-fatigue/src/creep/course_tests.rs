// SPDX-License-Identifier: AGPL-3.0-or-later
//! Courses against sums and integrals worked out by hand.

use super::*;
use kangal_matdata::Quality;

/// `lg t = P / T - 20` with P straight over the logarithm of the stress: at
/// one temperature the life goes with a power of the stress.
fn rupture() -> LarsonMiller {
    LarsonMiller {
        constant: 20.0,
        points: vec![[10.0, 28_000.0], [1000.0, 20_000.0]],
        temperatures: [700.0, 1200.0],
        scatter: 0.0,
        origin: Origin::new(Quality::Example, "test"),
    }
}

fn law(time_exponent: f64) -> Norton {
    Norton {
        log_factor: 10.0,
        stress_exponent: 5.0,
        activation: 400_000.0,
        time_exponent,
        origin: Origin::default(),
    }
}

fn pulled(stress: f64) -> [[f64; 6]; 1] {
    [[stress, 0.0, 0.0, 0.0, 0.0, 0.0]]
}

fn moment(hours: f64, factor: f64) -> Moment {
    Moment {
        hours,
        factors: vec![factor],
    }
}

fn even(hours: f64, kelvin: f64) -> Warmth<'static> {
    Warmth {
        hours,
        temperature: Temperature::Even(kelvin),
    }
}

fn course(field: &[[f64; 6]]) -> Course<'_> {
    Course {
        fields: vec![field],
        constant: None,
        moments: vec![moment(0.0, 1.0)],
        warmth: vec![even(0.0, 900.0)],
        hours: 100.0,
        rupture: rupture(),
        rupture_stress: RuptureStress(0.0),
        creep: Some(CreepLaws(vec![(900.0, law(1.0))])),
    }
}

fn one(c: &Course) -> Used {
    c.run(&mut |_| true).unwrap()[0]
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a / b - 1.0).abs() < by, "{a} for {b}");
}

#[test]
fn loads_that_stand_use_the_hours_over_the_life() {
    let field = pulled(100.0);
    let c = course(&field);
    // P(100) = 24 000: lg t = 24 000 / 900 - 20.
    let life = 10f64.powf(24_000.0 / 900.0 - 20.0);
    near(one(&c).damage, 100.0 / life, 1e-9);
    let rate = law(1.0).strain(100.0, 900.0, 1.0);
    near(c.strain(one(&c), 7.0), 700.0 * rate, 1e-9);
    near(c.runs_to(one(&c), 0.01), 0.01 / (100.0 * rate), 1e-9);
}

#[test]
fn a_jump_adds_the_shares_of_both_sides() {
    let field = pulled(100.0);
    let mut c = course(&field);
    c.moments = vec![moment(0.0, 1.0), moment(40.0, 1.0), moment(40.0, 0.5)];
    let share = |hours: f64, stress| hours / rupture().hours(stress, 900.0);
    near(one(&c).damage, share(40.0, 100.0) + share(60.0, 50.0), 1e-9);
    let pieces = c.pieces(0);
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[1].hours, [40.0, 100.0]);
    assert_eq!(pieces[1].stress, [50.0, 50.0]);
}

/// The life goes with the power `m = 4000 / T` of the stress here: loads
/// that rise evenly from nothing do `1 / (m + 1)` of what full ones do.
#[test]
fn a_ramp_is_the_integral_of_its_power() {
    let field = pulled(100.0);
    let full = one(&course(&field));
    let mut c = course(&field);
    c.moments = vec![moment(0.0, 0.0), moment(100.0, 1.0)];
    let m = 4000.0 / 900.0;
    near(one(&c).damage, full.damage / (m + 1.0), 0.01);
    near(one(&c).growth, full.growth / 6.0, 0.01);
}

#[test]
fn heat_that_rises_is_followed_in_small_steps() {
    let field = pulled(100.0);
    let mut c = course(&field);
    c.warmth = vec![even(0.0, 850.0), even(100.0, 950.0)];
    // Simpson's rule on a thousand pieces.
    let rate = |h: f64| 1.0 / rupture().hours(100.0, 850.0 + h);
    let n = 1000;
    let sum: f64 = (0..n)
        .map(|i| {
            let (a, b) = (i as f64 * 0.1, (i + 1) as f64 * 0.1);
            (rate(a) + 4.0 * rate(0.5 * (a + b)) + rate(b)) * 0.1 / 6.0
        })
        .sum();
    near(one(&c).damage, sum, 0.01);
    // It stays as hot as at the end.
    c.hours = 200.0;
    near(one(&c).damage, sum + 100.0 * rate(100.0), 0.01);
}

#[test]
fn slowing_creep_goes_on_from_the_strain_it_has() {
    let field = pulled(100.0);
    let mut c = course(&field);
    c.creep = Some(CreepLaws(vec![(900.0, law(0.4))]));
    let whole = law(0.4).strain(100.0, 900.0, 500.0);
    near(c.strain(one(&c), 5.0), whole, 1e-9);
    near(c.runs_to(one(&c), whole), 5.0, 1e-9);
}

#[test]
fn between_two_laws_the_rate_lies_on_a_line_of_logarithms() {
    let double = Norton {
        log_factor: 12.0,
        ..law(1.0)
    };
    let laws = CreepLaws(vec![(800.0, law(1.0)), (1000.0, double.clone())]);
    let middle = laws.first_hour(100.0, 900.0);
    near(
        middle,
        law(1.0).strain(100.0, 900.0, 1.0) * 1f64.exp(),
        1e-9,
    );
    near(
        laws.first_hour(100.0, 1100.0),
        double.strain(100.0, 1100.0, 1.0),
        1e-9,
    );
}

#[test]
fn the_reserve_uses_the_whole_life() {
    let field = pulled(100.0);
    let c = course(&field);
    let hotter = c.reserve(0, |damage| damage);
    // 100 h: T = 24 000 / (20 + 2).
    near(900.0 + hotter, 24_000.0 / 22.0, 1e-6);
    assert_eq!(c.reserve(0, |_| 2.0), 0.0);
}

#[test]
fn a_course_that_makes_no_sense_is_refused() {
    let field = pulled(100.0);
    let mut c = course(&field);
    c.moments = vec![moment(5.0, 1.0), moment(4.0, 1.0)];
    assert!(c.check().is_err());
    let mut c = course(&field);
    c.moments[0].factors.push(1.0);
    assert!(c.check().is_err());
    let mut c = course(&field);
    c.warmth.clear();
    assert!(c.check().is_err());
}
