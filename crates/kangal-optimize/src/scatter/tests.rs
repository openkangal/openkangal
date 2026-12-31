// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::normal::above;
use crate::plans::{Input, Kind, Plan};
use crate::study::{Limit, Variable};
use crate::trust::{Fit, Trust};

fn normal(mean: f64, spread: f64) -> Law {
    Law::Normal { mean, spread }
}

/// Strength less stress, both normal: the distance is that of the means over
/// the root of the sum of the squares of the spreads.
#[test]
fn two_normal_inputs_have_a_closed_share() {
    let laws = [normal(300.0, 15.0), normal(200.0, 20.0)];
    let mut margin = |p: &[f64]| Some(p[0] - p[1]);
    let own = likeliest(&laws, &mut margin).unwrap();
    assert!((own.distance - 4.0).abs() < 1e-6, "{}", own.distance);
    // 3.167e-5 lie beyond four spreads.
    assert!((own.share / 3.167_124e-5 - 1.0).abs() < 1e-5);
    assert!((own.parts[0] - 0.36).abs() < 1e-6 && (own.parts[1] - 0.64).abs() < 1e-6);
    // By hand: 300 - 4 * 15 * 0.6 and 200 + 4 * 20 * 0.8.
    assert!((own.at[0] - 264.0).abs() < 1e-3 && (own.at[1] - 264.0).abs() < 1e-3);
    let more = around(&laws, &mut margin, &own, 20_000, 1).unwrap();
    assert!((more.share / own.share - 1.0).abs() < 0.05);
    assert!(more.bounds[0] < own.share && own.share < more.bounds[1]);
}

#[test]
fn a_middle_that_fails_has_a_share_above_half() {
    let mut margin = |p: &[f64]| Some(p[0] - 12.0);
    let own = likeliest(&[normal(10.0, 2.0)], &mut margin).unwrap();
    assert!((own.distance + 1.0).abs() < 1e-6);
    assert!((own.share - above(-1.0)).abs() < 1e-9);
}

/// Two waiting times of mean 1: their sum is above s in e^-s (1 + s) of all
/// cases. The limit is bent among normal numbers.
#[test]
fn the_sum_of_two_exponentials() {
    let one = Law::WeakestLink {
        shape: 1.0,
        scale: 1.0,
    };
    let laws = [one.clone(), one];
    let known = |s: f64| (-s).exp() * (1.0 + s);
    let parts = drawn(&laws, 20_000, 3).unwrap();
    let failed = parts.iter().filter(|p| p[0] + p[1] > 4.0).count();
    let share = counted(failed, parts.len()).unwrap();
    assert!((share.share - known(4.0)).abs() < 0.008, "{}", share.share);
    let mut margin = |p: &[f64]| Some(12.0 - p[0] - p[1]);
    let near = likeliest(&laws, &mut margin).unwrap();
    let small = around(&laws, &mut margin, &near, 40_000, 2).unwrap();
    assert!(
        (small.share / known(12.0) - 1.0).abs() < 0.3,
        "{}",
        small.share
    );
}

#[test]
fn the_told_band_holds() {
    let laws = [normal(0.0, 1.0)];
    let known = above(1.5);
    let holds = |seed: &u64| {
        let parts = drawn(&laws, 400, *seed).unwrap();
        let failed = parts.iter().filter(|p| p[0] > 1.5).count();
        let [low, high] = counted(failed, 400).unwrap().bounds;
        low <= known && known <= high
    };
    let held = (1..=100).filter(holds).count();
    assert!(held >= 90, "{held} of 100");
}

/// Stress = load / width, on a square law through 9 runs.
#[test]
fn parts_are_counted_on_a_fit_that_was_tested() {
    let ranges = [
        Variable::new("load", 800.0, 1200.0),
        Variable::new("width", 9.0, 11.0),
    ];
    let plan = Plan {
        kind: Kind::Even,
        runs: 16,
        seed: 1,
        middle: false,
    };
    let runs = plan.laid(&[Input::Range; 2], 100).unwrap().runs;
    let at: Vec<Vec<f64>> = (runs.iter())
        .map(|r| vec![800.0 + 400.0 * r[0], 9.0 + 2.0 * r[1]])
        .collect();
    let stress: Vec<f64> = at.iter().map(|p| p[0] / p[1]).collect();
    let fit = Trust::of(&ranges, &at, &stress, Fit::Square, 1).unwrap();
    let limit = Limit::at_most("stress", 110.0);
    let laws = [normal(1000.0, 50.0), normal(10.0, 0.2)];
    let own = on_fits(&laws, &[(&fit, &limit)], 4000, 1).unwrap();
    assert!(matches!(own.basis, Basis::Fit { explained } if explained > 0.99));
    // load - 110 width is normal: mean -100, spread sqrt(50² + 22²).
    let known = above(100.0 / 50f64.hypot(22.0));
    assert!((own.share - known).abs() < 0.01, "{} {known}", own.share);
    assert!(own.bounds[0] < known && known < own.bounds[1]);
    let wide = [normal(1000.0, 400.0), normal(10.0, 0.2)];
    let refused = on_fits(&wide, &[(&fit, &limit)], 1000, 1);
    assert!(matches!(refused, Err(NoShare::Outside(_))));
}

#[test]
fn what_has_no_share_says_why() {
    let laws = [normal(1.0, 0.1), normal(1.0, 0.0)];
    assert_eq!(drawn(&laws, 5, 1).err(), Some(NoShare::Law(1)));
    let one = [normal(1.0, 0.1)];
    assert_eq!(
        likeliest(&one, &mut |_| Some(3.0)).err(),
        Some(NoShare::Flat)
    );
    let none = likeliest(&one, &mut |_| None).err();
    assert_eq!(none, Some(NoShare::NoValue(vec![1.0])));
    assert_eq!(counted(0, 0).err(), Some(NoShare::NoParts));
}
