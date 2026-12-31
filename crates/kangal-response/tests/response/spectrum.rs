// SPDX-License-Identifier: AGPL-3.0-or-later
//! Response spectra.

use crate::*;
use std::f64::consts::TAU;

fn flat(value: f64) -> DesignSpectrum {
    DesignSpectrum::new(Curve::constant(value)).unwrap()
}

/// Five modes of an even chain of five masses, the first period 2 s, damping
/// 5 %, each with a largest force of its own, and what the rules make of
/// them. The wanted values were worked out apart from the code from these
/// very forces, so it does not matter where the forces come from.
#[test]
fn five_modes_by_the_three_rules() {
    let shears = [60.469, 24.533, 9.867, 2.943, 0.595];
    // An even chain of five: w_n in the ratio of sin((2 n - 1) pi / 22); the
    // first period is 2 s.
    let w = |n: usize| ((2 * n + 1) as f64 * std::f64::consts::PI / 22.0).sin();
    let frequencies: Vec<f64> = (0..5).map(|n| 0.5 * w(n) / w(0)).collect();
    let m = modes(&frequencies, 0.05);
    let shaken = [Shaken {
        forces: shears.to_vec(),
        spectrum: flat(1.0),
        scale: 1.0,
    }];
    let patterns: [&[f64]; 7] = [&[1.0], &[1.0], &[1.0], &[1.0], &[1.0], &[], &[]];
    for (combination, want) in [
        (Combination::Srss, 66.066),
        (Combination::Cqc, 66.507),
        (Combination::Sum, 98.407),
    ] {
        let case = SpectrumCase {
            combination,
            without_missing_mass: true,
            ..SpectrumCase::default()
        };
        let what = (Form::Single, Quantity::Acceleration);
        let got = spectrum(&m, &shaken, &case, &patterns, what).unwrap()[0];
        near(&format!("{combination:?}"), got, want, 2e-5);
    }
}

/// Two modes within a tenth of each other count together, a third does not.
#[test]
fn close_modes_go_together() {
    let m = modes(&[10.0, 10.9, 20.0], 0.05);
    let shaken = [Shaken {
        forces: vec![3.0, -4.0, 12.0],
        spectrum: flat(1.0),
        scale: 1.0,
    }];
    let patterns: [&[f64]; 5] = [&[1.0], &[1.0], &[1.0], &[], &[]];
    let case = SpectrumCase {
        combination: Combination::TenPercent,
        without_missing_mass: true,
        ..SpectrumCase::default()
    };
    let what = (Form::Single, Quantity::Acceleration);
    let got = spectrum(&m, &shaken, &case, &patterns, what).unwrap()[0];
    near("ten percent", got, (49.0f64 + 144.0).sqrt(), 1e-12);
}

/// One mass and a stiff one that goes with the ground.
#[test]
fn a_missing_mass_moves_with_the_ground() {
    let m = modes(&[4.0], 0.05);
    let curve = Curve::new(
        vec![[1.0, 8.0], [10.0, 8.0], [33.0, 2.0]],
        Interpolation::Log,
    );
    let shaken = [Shaken {
        forces: vec![-1.0],
        spectrum: DesignSpectrum::new(curve.unwrap()).unwrap(),
        scale: 1.0,
    }];
    // The accelerations of the two; the shape does not move the stiff one.
    let patterns: [&[f64]; 3] = [&[1.0, 0.0], &[], &[1.0, 1.0]];
    let case = SpectrumCase::default();
    let what = (Form::Single, Quantity::Acceleration);
    let got = spectrum(&m, &shaken, &case, &patterns, what).unwrap();
    near("the mass", got[0], 8.0, 1e-12);
    near("the stiff one", got[1], 2.0, 1e-12);
    let what = (Form::Single, Quantity::Displacement);
    let moved = spectrum(&m, &shaken, &case, &patterns, what).unwrap();
    near(
        "the way of the mass",
        moved[0],
        8.0 / (TAU * 4.0f64).powi(2),
        1e-12,
    );
}

#[test]
fn directions_and_dampings() {
    let m = modes(&[4.0], 0.03);
    let of = |value: f64| Shaken {
        forces: vec![1.0],
        spectrum: flat(value),
        scale: 1.0,
    };
    let patterns: [&[f64]; 5] = [&[1.0], &[], &[], &[], &[]];
    let what = (Form::Single, Quantity::Acceleration);
    for (directions, want) in [(Directions::Srss, 5.0), (Directions::Part(0.3), 4.9)] {
        let case = SpectrumCase {
            directions,
            without_missing_mass: true,
            ..SpectrumCase::default()
        };
        let got = spectrum(&m, &[of(3.0), of(4.0)], &case, &patterns, what).unwrap()[0];
        near("two directions", got, want, 1e-12);
    }
    let curves = [(0.02, 4.0), (0.05, 2.0)].map(|(z, v)| (z, Curve::constant(v)));
    let both = DesignSpectrum::by_damping(curves.to_vec()).unwrap();
    let middle = (0.02f64 * 0.05).sqrt();
    near("between two dampings", both.at(4.0, middle), 3.0, 1e-12);
    near("beyond them", both.at(4.0, 0.2), 2.0, 1e-12);
}

/// E. L. Wilson, A. Der Kiureghian, E. P. Bayo, A Replacement for the SRSS
/// Method in Seismic Analysis (1981), Table I: correlation of the modes of a four-storey building with 5 %
/// damping. Frequencies are printed to 0.01 rad/s and correlations to 0.001: the
/// value must be one that rounding of both can explain.
#[test]
fn the_published_correlation_of_modes() {
    let f = [13.87, 13.93, 43.99, 44.19, 54.42];
    for (i, j, want) in [
        (0, 1, 0.998),
        (0, 2, 0.006),
        (0, 4, 0.004),
        (2, 3, 0.998),
        (2, 4, 0.180),
        (3, 4, 0.186),
    ] {
        let with = |a: f64, b: f64| correlation([f[i] + a, 0.05], [f[j] + b, 0.05]);
        let (least, most) = (with(-0.005, 0.005), with(0.005, -0.005));
        println!("on {i} {j}: {least:.4} to {most:.4}, wanted {want}");
        assert!(
            least - 5e-4 <= want && want <= most + 5e-4,
            "error: {i} {j}: {least} to {most}, not {want}"
        );
    }
}
