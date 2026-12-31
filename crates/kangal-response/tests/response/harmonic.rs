// SPDX-License-Identifier: AGPL-3.0-or-later
//! Harmonic loads.

use crate::*;
use kangal_response::patterns::Swing;
use std::f64::consts::{FRAC_PI_2, TAU};

const OWN: f64 = 40.0;

fn at_rest() -> f64 {
    1.0 / (TAU * OWN).powi(2)
}

#[test]
fn one_mass_at_resonance_and_its_half_power_width() {
    let m = modes(&[OWN], 0.02);
    let range = FrequencyRange::new(0.0, 100.0, 50);
    let frequencies = range.frequencies(&m).unwrap();
    let load = pushed(&[1.0], Curve::constant(1.0));
    let run = harmonic(&m, std::slice::from_ref(&load), &frequencies, &never).unwrap();
    let curve = run
        .curve(&ONE, Quantity::Displacement, Frame::Relative)
        .unwrap();
    near("at rest", curve[0].amplitude(), at_rest(), 1e-12);
    let own = frequencies
        .iter()
        .position(|f| *f == OWN)
        .expect("the resonance itself");
    near(
        "at resonance",
        curve[own].amplitude() / at_rest(),
        25.0,
        1e-9,
    );
    near("a quarter behind", curve[own].phase(), -FRAC_PI_2, 1e-9);
    let peak = peaks(&frequencies, &curve)[0];
    near("the peak", peak.frequency, OWN, 0.006);
    // Straight lines between the points of the grid.
    near(
        "the damping from the width",
        peak.width.unwrap() / (2.0 * OWN),
        0.02,
        0.01,
    );
    for (i, f) in frequencies.iter().enumerate() {
        let want = hand::magnification(f / OWN, 0.02);
        near("everywhere", curve[i].amplitude() / at_rest(), want, 1e-9);
        assert!(run.power_balance(i, &m, &load).unwrap() < 1e-10);
    }
}

/// `sqrt(1 + (2 z r)²)` times the magnification, whichever way the motion of
/// the base is given.
#[test]
fn a_base_passes_its_motion_on() {
    let m = modes(&[OWN], 0.1);
    for r in [0.3, 1.0, 1.414, 4.0] {
        let f = r * OWN;
        let want = (1.0 + (0.2 * r).powi(2)).sqrt() * hand::magnification(r, 0.1);
        for given in [
            Quantity::Displacement,
            Quantity::Velocity,
            Quantity::Acceleration,
        ] {
            let e = Excitation {
                drive: Drive::Base(given),
                ..shaken(Curve::constant(3.0))
            };
            let run = harmonic(&m, &[e], &[f], &never).unwrap();
            let got = run.curve(&ONE, given, Frame::Absolute).unwrap()[0];
            near(
                "from the base to the mass",
                got.amplitude() / 3.0,
                want,
                1e-9,
            );
        }
    }
}

#[test]
fn damping_of_every_kind() {
    let structural = Damping {
        structural: 0.04,
        ..Damping::default()
    };
    let rayleigh = Damping::rayleigh_through([(20.0, 0.03), (80.0, 0.03)]).unwrap();
    for (damping, ratio) in [(structural, 0.02), (rayleigh, 0.024)] {
        let m = Modes::new(&[OWN], &damping).unwrap();
        near("the ratio", m.ratio(0), ratio, 1e-9);
        let load = pushed(&[1.0], Curve::constant(1.0));
        let run = harmonic(&m, std::slice::from_ref(&load), &[OWN], &never).unwrap();
        let curve = run
            .curve(&ONE, Quantity::Displacement, Frame::Relative)
            .unwrap();
        near(
            "at resonance",
            curve[0].amplitude() / at_rest(),
            0.5 / ratio,
            1e-9,
        );
        assert!(run.power_balance(0, &m, &load).unwrap() < 1e-10);
    }
    let none = modes(&[OWN], 0.0);
    let load = pushed(&[1.0], Curve::constant(1.0));
    let run = harmonic(&none, std::slice::from_ref(&load), &[OWN], &never);
    assert_eq!(run.unwrap_err(), ResponseError::Undamped(0));
    assert!(harmonic(&none, &[load], &[0.9 * OWN], &never).is_ok());
    assert!(Damping::rayleigh_through([(20.0, 0.001), (80.0, 0.2)]).is_err());
}

/// A mode at 1000 Hz left out: below 200 Hz its rest stands for it within
/// `(f / 1000)²`.
#[test]
fn the_rest_stands_for_a_missing_mode() {
    let load = |forces: &[f64]| pushed(forces, Curve::constant(1.0));
    let frequencies = [50.0, 200.0];
    let all = harmonic(
        &modes(&[OWN, 1000.0], 0.02),
        &[load(&[1.0, 3.0])],
        &frequencies,
        &never,
    );
    let few = harmonic(&modes(&[OWN], 0.02), &[load(&[1.0])], &frequencies, &never);
    let seen = (Quantity::Displacement, Frame::Relative);
    let all = all
        .unwrap()
        .curve(&[0.0, 2.0, 0.0, 0.0], seen.0, seen.1)
        .unwrap();
    let rest = 2.0 * 3.0 / (TAU * 1000.0).powi(2);
    let few = few
        .unwrap()
        .curve(&[0.0, rest, 0.0], seen.0, seen.1)
        .unwrap();
    for (f, (a, b)) in frequencies.iter().zip(all.iter().zip(&few)) {
        near(
            "the rest",
            b.amplitude(),
            a.amplitude(),
            1.05 * (f / 1000.0f64).powi(2),
        );
    }
}

/// The largest over a turn, found without looking at every angle.
#[test]
fn the_largest_stress_of_a_turn() {
    let swing = Swing {
        re: vec![10.0, -4.0, 1.0, 3.0, 0.0, 5.0],
        im: vec![2.0, 7.0, 0.0, -6.0, 1.0, 2.0],
    };
    let got = swing.largest(Form::VonMises)[0];
    let at = |i: usize| {
        let s = swing.at(TAU * i as f64 / 5000.0);
        Form::VonMises.product(&s, &s).sqrt()
    };
    let want = (0..5000).map(at).fold(0.0, f64::max);
    near("the largest", got, want, 1e-6);
}

#[test]
fn coverage_counts_the_modes_that_matter() {
    let m = modes(&[10.0, 50.0, 200.0], 0.02);
    // Of a mass of 1: 0.8, then 0.12 of it.
    let e = Excitation {
        forces: vec![-(0.8f64.sqrt()), 0.12f64.sqrt(), 0.0],
        ..shaken(Curve::constant(1.0))
    };
    let c = Coverage::of(&m, &e, 1.0, 100.0);
    assert_eq!(
        (c.needed(0.75), c.needed(0.9), c.needed(0.95)),
        (Some(1), Some(2), None)
    );
    assert_eq!(c.verdict(false), Verdict::Enough);
    assert_eq!(
        Coverage::of(&m, &e, 1.0, 190.0).verdict(true),
        Verdict::ReachTooShort
    );
    assert_eq!(
        Coverage::of(&m, &e, 2.0, 100.0).verdict(false),
        Verdict::TooLittleTaken
    );
}
