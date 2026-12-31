// SPDX-License-Identifier: AGPL-3.0-or-later
//! Random vibration.

use crate::*;
use std::f64::consts::TAU;

const OWN: f64 = 100.0;

/// The same density over a range so wide that nothing is left outside.
fn white(density: f64) -> Curve {
    let points = vec![[0.01, density], [1e5, density]];
    Curve::new(points, Interpolation::Log).unwrap()
}

/// White noise on one mass: `x² = S / (8 z w³)`, its speed `w` times that, one
/// turn per period, and Miles' formula for the acceleration.
#[test]
fn white_noise_on_one_mass() {
    let w = TAU * OWN;
    for z in [0.002, 0.02, 0.1] {
        let r = random(&modes(&[OWN], z), &[shaken(white(4.0))], &never).unwrap();
        let patterns = ONE.each_ref().map(std::slice::from_ref);
        let rms = |q, frame| r.rms(&patterns, Form::Single, q, frame).unwrap()[0];
        let way = (4.0 / (8.0 * z * w.powi(3))).sqrt();
        near(
            "the way",
            rms(Quantity::Displacement, Frame::Relative),
            way,
            1e-4,
        );
        near(
            "the speed",
            rms(Quantity::Velocity, Frame::Relative),
            w * way,
            1e-4,
        );
        // Miles leaves out what the damper passes on.
        let miles = hand::miles(OWN, z, 4.0) * (1.0 + 4.0 * z * z).sqrt();
        near(
            "the acceleration",
            rms(Quantity::Acceleration, Frame::Absolute),
            miles,
            1e-3,
        );
        let turns = r
            .crossings(
                &patterns,
                Form::Single,
                Quantity::Displacement,
                Frame::Relative,
            )
            .unwrap()[0];
        near("turns per second", turns, OWN, 1e-4);
    }
}

/// White noise makes two modes go together as the complete quadratic
/// combination says.
#[test]
fn white_noise_agrees_with_the_quadratic_combination() {
    let f = [OWN, 1.07 * OWN];
    let both = Excitation {
        forces: vec![1.0, 1.0],
        ..shaken(white(1.0))
    };
    let r = random(&modes(&f, 0.03), &[both], &never).unwrap();
    let d = r.together(Quantity::Displacement, Frame::Relative);
    let got = d.at(0, 1) / (d.at(0, 0) * d.at(1, 1)).sqrt();
    near(
        "together",
        got,
        correlation([f[0], 0.03], [f[1], 0.03]),
        1e-4,
    );
}

/// The area under the response density is the mean square, and two shakings
/// that know nothing of each other add their squares.
#[test]
fn densities_add_up() {
    let m = modes(&[OWN, 3.0 * OWN], 0.05);
    let points = vec![[20.0, 0.1], [80.0, 2.0], [500.0, 2.0], [2000.0, 0.05]];
    let curve = Curve::new(points, Interpolation::Log).unwrap();
    let of = |forces: [f64; 2]| Excitation {
        forces: forces.to_vec(),
        ..shaken(curve.clone())
    };
    let r = random(&m, &[of([-1.0, 0.3]), of([0.5, 1.0])], &never).unwrap();
    let values = [1.0, -0.4, 1e-7, 2e-7, 1.0, 0.0];
    let patterns = values.each_ref().map(std::slice::from_ref);
    let (q, frame) = (Quantity::Acceleration, Frame::Absolute);
    let rms = r.rms(&patterns, Form::Single, q, frame).unwrap()[0];
    let count = 400_000;
    let width = 1980.0 / f64::from(count);
    let f: Vec<f64> = (0..count)
        .map(|i| 20.0 + (f64::from(i) + 0.5) * width)
        .collect();
    let area: f64 = r
        .density(&values, q, frame, &f)
        .unwrap()
        .iter()
        .sum::<f64>()
        * width;
    near("the area", area.sqrt(), rms, 1e-6);
    let alone = |k: usize, forces| {
        let r = random(&m, &[of(forces)], &never).unwrap();
        let own = [values[0], values[1], values[2 + k], values[4 + k]];
        let own = own.each_ref().map(std::slice::from_ref);
        r.rms(&own, Form::Single, q, frame).unwrap()[0]
    };
    let both = alone(0, [-1.0, 0.3]).hypot(alone(1, [0.5, 1.0]));
    near("two shakings", rms, both, 1e-10);
}

/// The von Mises stress by its mean square: two stresses without anything in
/// common.
#[test]
fn the_mean_square_of_a_stress() {
    let m = modes(&[OWN, 40.0 * OWN], 0.01);
    let both = Excitation {
        forces: vec![1.0, 1.0],
        ..shaken(white(1.0))
    };
    let r = random(&m, &[both], &never).unwrap();
    let pull = [5.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let shear = [0.0, 0.0, 0.0, 0.0, 0.0, 700.0];
    let patterns: [&[f64]; 4] = [&pull, &shear, &[], &[]];
    let seen = (Quantity::Displacement, Frame::Relative);
    let got = r.rms(&patterns, Form::VonMises, seen.0, seen.1).unwrap()[0];
    let c = r.together(seen.0, seen.1);
    let want = (25.0 * c.at(0, 0) + 3.0 * 490_000.0 * c.at(1, 1)).sqrt();
    near("von Mises", got, want, 1e-10);
}

/// Loads that know all of each other are one load of all sizes together; with
/// less the mean square lies between that and the sum of the squares, evenly.
#[test]
fn loads_that_know_of_each_other() {
    let m = modes(&[OWN, 1.4 * OWN], 0.04);
    let points = vec![[20.0, 0.5], [2000.0, 0.5]];
    let curve = Curve::new(points, Interpolation::Log).unwrap();
    // The second one is four times as dense: twice as large.
    let more = Curve::new(vec![[20.0, 2.0], [2000.0, 2.0]], Interpolation::Log).unwrap();
    let two = [
        pushed(&[1.0, 0.5], curve.clone()),
        pushed(&[-0.8, 0.3], more),
    ];
    let one = [pushed(&[1.0 - 1.6, 0.5 + 0.6], curve)];
    // The rests: that of the one is made of the two likewise.
    let values = [1.0, -0.7, 1e-6, 3e-6, 0.0, 0.0];
    let together = [1.0, -0.7, 1e-6 + 6e-6, 0.0];
    let q = Quantity::Displacement;
    let square = |r: &Random, values: &[f64]| {
        let patterns: Vec<&[f64]> = values.iter().map(std::slice::from_ref).collect();
        r.rms(&patterns, Form::Single, q, Frame::Relative).unwrap()[0].powi(2)
    };
    let linked = |link| random_linked(&m, &two, link, &never).unwrap();
    let all = square(&random(&m, &one, &never).unwrap(), &together);
    near("one shaking", square(&linked(1.0), &values), all, 1e-9);
    let none = square(&random(&m, &two, &never).unwrap(), &values);
    near("strangers", square(&linked(0.0), &values), none, 1e-12);
    let part = linked(0.3);
    near(
        "in between",
        square(&part, &values),
        0.7 * none + 0.3 * all,
        1e-9,
    );
    // The curve over the frequency says the same.
    let at = [90.0, 100.0, 140.0];
    let density = |r: &Random, values: &[f64]| r.density(values, q, Frame::Relative, &at).unwrap();
    let (mixed, apart) = (density(&part, &values), density(&linked(0.0), &values));
    let one = density(&random(&m, &one, &never).unwrap(), &together);
    for ((got, apart), one) in mixed.iter().zip(apart).zip(one) {
        near("the density", *got, 0.7 * apart + 0.3 * one, 1e-12);
    }
    assert!(random_linked(&m, &two, 1.1, &never).is_err());
}

/// A motion nothing holds follows the force: `x'' = F / m` at every
/// frequency.
#[test]
fn a_free_motion_under_white_noise() {
    let m = modes(&[0.0, OWN], 0.02);
    let points = vec![[10.0, 3.0], [1000.0, 3.0]];
    let noise = Curve::new(points, Interpolation::Log).unwrap();
    let r = random(&m, &[pushed(&[2.0, 0.0], noise)], &never).unwrap();
    let patterns = [1.0, 0.0, 0.0, 0.0];
    let patterns = patterns.each_ref().map(std::slice::from_ref);
    let felt = r.rms(
        &patterns,
        Form::Single,
        Quantity::Acceleration,
        Frame::Absolute,
    );
    near(
        "felt",
        felt.unwrap()[0],
        (4.0 * 3.0 * 990.0f64).sqrt(),
        1e-9,
    );
}
