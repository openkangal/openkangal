// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a case can choose: the reserve, the cycles that do the damage, and
//! what a stress of one number does not see, against hand calculations.

use kangal_fatigue::*;

/// Endurance limit 250 MPa at a million cycles, slope 10; 600 MPa tensile.
fn steel() -> StressLife {
    let curve = SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap();
    StressLife::new(curve, Some(600.0), Some(400.0))
}

fn pull(s: f64) -> [f64; 6] {
    [s, 0.0, 0.0, 0.0, 0.0, 0.0]
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got}, not {want}");
}

/// 150 about 150 MPa. The loads as a whole reach the line of Goodman at
/// `1 / (150 / 250 + 150 / 600)`; the amplitude alone at
/// `250 (1 - 150 / 600) / 150`.
#[test]
fn the_reserve_of_the_amplitude_is_larger_than_that_of_the_loads() {
    let field = [pull(300.0)];
    let mut case = FatigueCase::new(&field, Loading::ZeroToMax, Strength::Stress(steel()));
    case.wanted = 1e7;
    let of = |case: &FatigueCase| compute(case, &mut |_| true).unwrap().safety[0];
    near(of(&case), 1.0 / 0.85, 1e-9);
    case.overload = Overload::Amplitude;
    near(of(&case), 1.25, 1e-9);
}

/// Ten cycles of 300 and 990 of 260 MPa reversed: the damage is
/// `n / (1e6 (250 / s)^10)`.
#[test]
fn the_cycles_say_what_each_does() {
    let field = [pull(300.0)];
    let block = |size: f64, cycles: f64| Block {
        max: size,
        min: -size,
        cycles,
    };
    let small = 260.0 / 300.0;
    let blocks = vec![block(small, 990.0), block(1.0, 10.0)];
    let mut case = FatigueCase::new(&field, Loading::Blocks(blocks), Strength::Stress(steel()));
    let all = counted(&case, 0, 20).unwrap();
    assert_eq!(all.len(), 2);
    near(all[0].range, 600.0, 1e-12);
    assert_eq!(all[0].count, 10.0);
    let part = |s: f64, n: f64| n * (s / 250.0).powi(10);
    let (large, small) = (part(300.0, 10.0), part(260.0, 990.0));
    near(all[0].share.unwrap(), large / (large + small), 1e-9);
    // More sizes than there are rows: sorted into fields, none lost.
    let many = (1..=100).map(|i| block(0.01 * f64::from(i), 1.0)).collect();
    case.loading = Loading::Blocks(many);
    let sorted = counted(&case, 0, 20).unwrap();
    assert!(sorted.len() <= 20 && sorted.len() > 5, "{}", sorted.len());
    near(sorted.iter().map(|c| c.count).sum(), 100.0, 1e-12);
    near(sorted.iter().filter_map(|c| c.share).sum(), 1.0, 1e-12);
    assert!(sorted.windows(2).all(|w| w[0].range >= w[1].range));
}

/// A pull that comes and goes under one across it that stays: von Mises with
/// a sign sees the direction turn by a right angle, and does not say so.
#[test]
fn a_constant_pull_across_turns_the_directions() {
    let field = [pull(100.0), pull(100.0)];
    let still = [[0.0, 60.0, 0.0, 0.0, 0.0, 0.0], pull(60.0)];
    let mut case = FatigueCase::new(&field, Loading::ZeroToMax, Strength::Stress(steel()));
    assert_eq!(turning(&case).unwrap(), [0.0, 0.0]);
    case.constant = Some(&still);
    let turned = turning(&case).unwrap();
    assert!(
        (turned[0] - 90.0).abs() < 1e-6 && turned[1] < 1e-6,
        "{turned:?}"
    );
}

/// A shaft of a brittle metal in reversed torsion breaks by the pull at 45
/// degrees, as large as the shear: von Mises asks for `sqrt(3)` times as much.
#[test]
fn a_brittle_shaft_goes_by_its_pull() {
    let field = [[0.0, 0.0, 0.0, 0.0, 0.0, 100.0]];
    let mut case = FatigueCase::new(&field, Loading::Reversed, Strength::Stress(steel()));
    case.wanted = 1e7;
    let of = |case: &FatigueCase| compute(case, &mut |_| true).unwrap().safety[0];
    near(of(&case), 2.5 / 3f64.sqrt(), 1e-9);
    case.measure = Measure::LargestPrincipal;
    near(of(&case), 2.5, 1e-9);
    case.measure = Measure::CriticalNormal;
    near(of(&case), 2.5, 1e-4);
}
