// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports that shake unlike each other: a mass between two equal springs,
//! each on a support of its own. The wanted values were worked out apart from
//! the code.

use crate::*;
use std::f64::consts::TAU;

const OWN: f64 = 5.0;
const RATIO: f64 = 0.02;
/// The mode, no rest of either support, and what each carries at rest: where
/// the mass is, and how far the first spring is stretched.
const MASS: [f64; 5] = [1.0, 0.0, 0.0, 0.5, 0.5];
const STRETCH: [f64; 5] = [1.0, 0.0, 0.0, -0.5, 0.5];

/// Each support pulls the mass with half of the springs.
const HALF: [f64; 1] = [-0.5];

/// From the first support to the second; `speed` below 0: the other way.
fn wave(speed: f64) -> Likeness {
    Likeness::Wave(Wave {
        places: vec![[0.0; 3], [10_000.0, 0.0, 0.0]],
        way: [1.0, 0.0, 0.0],
        speed,
        loss: 0.2 / 60_000.0,
    })
}

fn supports() -> [Excitation; 2] {
    let even = Curve::new(vec![[1.0, 1e6], [20.0, 1e6]], Interpolation::Linear).unwrap();
    let one = Excitation {
        forces: HALF.to_vec(),
        ..shaken(even)
    };
    [one.clone(), one]
}

fn rms(likeness: &Likeness, pattern: &[f64; 5]) -> f64 {
    let run = random_alike(&modes(&[OWN], RATIO), &supports(), likeness, &never).unwrap();
    let patterns = pattern.each_ref().map(std::slice::from_ref);
    let seen = (Quantity::Displacement, Frame::Absolute);
    let own = run.rms(&patterns, Form::Single, seen.0, seen.1).unwrap()[0];
    // The area under its density is the same mean square.
    let range = FrequencyRange::new(1.0, 20.0, 4000);
    let f = range.frequencies(&modes(&[OWN], RATIO)).unwrap();
    let d = run.density(pattern, seen.0, seen.1, &f).unwrap();
    let area: f64 = (f.windows(2).zip(d.windows(2)))
        .map(|(f, d)| 0.5 * (f[1] - f[0]) * (d[0] + d[1]))
        .sum();
    near("the area", area.sqrt(), own, 2e-3);
    own
}

#[test]
fn a_wave_is_neither_together_nor_apart() {
    for (likeness, mass, stretch) in [
        (Likeness::Even(1.0), 21.5174, 14.1594),
        (Likeness::Even(0.0), 15.2151, 14.3933),
        // The first spring stands on the support the wave comes to first, or
        // last: as when both are looked at from the other side.
        (wave(1e5), 16.2552, 10.7867),
        (wave(-1e5), 16.2552, 10.7488),
    ] {
        near("the mass", rms(&likeness, &MASS), mass, 1e-4);
        near("the stretch", rms(&likeness, &STRETCH), stretch, 1e-4);
    }
}

/// The rule by largest values with sizes of three times the root mean square
/// gives three times what the random shaking gives.
#[test]
fn the_rule_for_a_shock_agrees_with_the_random_shaking() {
    let largest = 42.4782 * (TAU * OWN).powi(2);
    let one = Shaken {
        forces: HALF.to_vec(),
        spectrum: DesignSpectrum::new(Curve::constant(largest)).unwrap(),
        scale: 1.0,
    };
    let shaken = [one.clone(), one];
    let ground = Ground {
        moves: 43.8706,
        range: [1.0, 20.0],
    };
    let patterns = STRETCH.each_ref().map(std::slice::from_ref);
    let run = |unlike: &Unlike| {
        let m = modes(&[OWN], RATIO);
        let what = (Form::Single, Quantity::Displacement);
        spectrum_unlike(&m, &shaken, (unlike, ground), &patterns, what, &never).unwrap()[0]
    };
    near(
        "together",
        run(&Unlike::Alike(Likeness::Even(1.0))),
        42.4782,
        1e-4,
    );
    near(
        "apart",
        run(&Unlike::Alike(Likeness::Even(0.0))),
        43.1800,
        1e-4,
    );
    for (speed, wanted) in [(1e5, 10.7867), (-1e5, 10.7488)] {
        let own = run(&Unlike::Alike(wave(speed)));
        near("a wave", own, 3.0 * wanted, 1e-3);
    }
    // The sizes of both supports, whatever they know of each other. They differ:
    // the first strains the spring as the ground goes, the second against it.
    near("the worst", run(&Unlike::Worst), 28.6839 + 32.2761, 1e-4);
}

/// Two masses in a row, pushed at the first and seen at the second.
#[test]
fn which_motion_brings_the_most() {
    let root5 = 5f64.sqrt();
    let [slow, fast] = [(3.0 - root5) / 2.0, (3.0 + root5) / 2.0];
    // Shapes (1, r) of [[2, -1], [-1, 1]], scaled to a modal mass of 1.
    let shape = |square: f64| {
        let r = 2.0 - square;
        let size = (0.001 * (1.0 + r * r)).sqrt();
        [1.0 / size, r / size]
    };
    let [a, b] = [shape(slow), shape(fast)];
    let frequency = |square: f64| (square * 1e6).sqrt() / TAU;
    let m = modes(&[frequency(slow), frequency(fast)], 0.02);
    let push = pushed(&[a[0], b[0]], Curve::constant(1.0));
    let axis = vec![a[1], b[1], 0.0, 0.0];
    for (omega, first) in [(618.0340, 1.000_076), (1000.0, 0.723_893)] {
        let run = harmonic(&m, std::slice::from_ref(&push), &[omega / TAU], &never).unwrap();
        let w = run.weights(0, Quantity::Displacement, Frame::Relative);
        let shares = shares_of_swing(std::slice::from_ref(&axis), &w).unwrap();
        near("the first", shares[0], first, 2e-5);
        near("all", shares.iter().sum(), 1.0, 1e-12);
    }
    let even = Curve::new(vec![[0.01, 1.0], [1e5, 1.0]], Interpolation::Log).unwrap();
    let run = random(&m, &[pushed(&[a[0], b[0]], even)], &never).unwrap();
    let together = run.together(Quantity::Displacement, Frame::Relative);
    let shares = shares_of_random(&[axis], &together).unwrap();
    near("the first", shares[0], 0.9475, 2e-4);
    near("the second", shares[1], 0.0525, 2e-3);
}
