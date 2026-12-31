// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads in time.

use crate::*;
use kangal_response::patterns::envelope;
use std::f64::consts::{PI, TAU};

const OWN: f64 = 5.0;

fn table(points: &[[f64; 2]]) -> Curve {
    Curve::new(points.to_vec(), Interpolation::Linear).unwrap()
}

fn run(m: &Modes, e: Excitation, end: f64, step: f64) -> Transient {
    transient(m, &[e], TimeSpan { end, step }, &Start::Rest, &never).unwrap()
}

/// `(1 - cos w t) / w²`, at every time, however long the step.
#[test]
fn a_sudden_load_moves_twice_as_far() {
    let m = modes(&[OWN], 0.0);
    let w = TAU * OWN;
    for step in [0.001, 0.0137, 0.31] {
        let r = run(&m, pushed(&[1.0], Curve::constant(1.0)), 2.0, step);
        let x = r
            .history(&ONE, Quantity::Displacement, Frame::Relative)
            .unwrap();
        let v = r
            .history(&ONE, Quantity::Velocity, Frame::Relative)
            .unwrap();
        for ((t, x), v) in r.times.iter().zip(x).zip(v) {
            assert!(
                (x * w * w - (1.0 - (w * t).cos())).abs() < 1e-10,
                "error at {t}"
            );
            assert!((v * w - (w * t).sin()).abs() < 1e-10, "error at {t}");
        }
    }
}

/// A triangle of 0.1 s, damping below, at and above the critical one: a run
/// with one step from corner to corner is that with a thousand, and the
/// motion meets its equation.
#[test]
fn the_step_does_not_change_the_motion() {
    let pulse = table(&[[0.0, 0.0], [0.05, 1.0], [0.1, 0.0]]);
    for ratio in [0.0, 0.03, 1.0, 1.0 + 1e-9, 4.0, 60.0] {
        let m = modes(&[OWN], ratio);
        let coarse = run(&m, pushed(&[1.0], pulse.clone()), 0.4, 0.2);
        let fine = run(&m, pushed(&[1.0], pulse.clone()), 0.4, 0.0001);
        for q in [
            Quantity::Displacement,
            Quantity::Velocity,
            Quantity::Acceleration,
        ] {
            let of = |r: &Transient| r.history(&ONE, q, Frame::Relative).unwrap();
            let (a, b) = (of(&coarse), of(&fine));
            let size = b.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            assert!((a[1] - b[2000]).abs() < 1e-9 * size, "error: {ratio} {q:?}");
            assert!((a[2] - b[4000]).abs() < 1e-9 * size, "error: {ratio} {q:?}");
        }
        // The speed is the slope of the way.
        let x = fine
            .history(&ONE, Quantity::Displacement, Frame::Relative)
            .unwrap();
        let v = fine
            .history(&ONE, Quantity::Velocity, Frame::Relative)
            .unwrap();
        let size = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for i in 1..x.len() - 1 {
            let slope = (x[i + 1] - x[i - 1]) / 0.0002;
            assert!(
                (slope - v[i]).abs() < 1e-3 * size,
                "error at {i}: {slope} {}",
                v[i]
            );
        }
    }
}

/// A half sine of the length `t` on a much softer mass gives it the speed of
/// its impulse, `2 a t / pi`.
#[test]
fn a_short_shock_is_an_impulse() {
    let length = 0.002;
    let points: Vec<[f64; 2]> = (0..=100)
        .map(|i| f64::from(i) / 100.0)
        .map(|p| [p * length, (PI * p).sin()])
        .collect();
    let m = modes(&[OWN], 0.0);
    let r = run(&m, shaken(table(&points)), 0.2, 0.001);
    let speed = 2.0 * length / PI;
    let x = r
        .history(&ONE, Quantity::Displacement, Frame::Relative)
        .unwrap();
    let most = x.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    near("the largest way", most, speed / (TAU * OWN), 2e-3);
    // The base itself keeps that speed.
    let base = r
        .history(&[0.0, 0.0, 1.0], Quantity::Velocity, Frame::Absolute)
        .unwrap();
    near("the speed of the base", base[200], speed, 1e-3);
}

/// Dropped with 1 m/s: `v / w` and back.
#[test]
fn a_part_that_hits_the_ground() {
    let m = modes(&[OWN], 0.0);
    let start = Start::Moving {
        displacement: vec![0.0],
        velocity: vec![1000.0],
    };
    let span = TimeSpan::proposed(&m, 0.2);
    let r = transient(&m, &[], span, &start, &never).unwrap();
    let x = r
        .history(&[1.0], Quantity::Displacement, Frame::Relative)
        .unwrap();
    let most = x.iter().copied().fold(0.0, f64::max);
    near("the deepest", most, 1000.0 / (TAU * OWN), 0.0125);
    assert!(span.missed(OWN) < 0.0125);
}

#[test]
fn a_jump_and_a_settled_start() {
    let m = modes(&[OWN], 0.0);
    let w2 = (TAU * OWN).powi(2);
    // Settled under 1, which goes away at 0.1 s.
    let jump = table(&[[0.0, 1.0], [0.1, 1.0], [0.1, 0.0]]);
    let span = TimeSpan {
        end: 0.3,
        step: 0.01,
    };
    let r = transient(&m, &[pushed(&[1.0], jump)], span, &Start::Settled, &never).unwrap();
    let x = r
        .history(&ONE, Quantity::Displacement, Frame::Relative)
        .unwrap();
    let a = r
        .history(&ONE, Quantity::Acceleration, Frame::Relative)
        .unwrap();
    assert!(x[..=10].iter().all(|x| (x * w2 - 1.0).abs() < 1e-12));
    assert!((a[10] + 1.0).abs() < 1e-12, "error: {}", a[10]);
    near("half a turn later", x[20] * w2, -1.0, 1e-9);
}

#[test]
fn the_envelope_is_the_largest_of_every_node() {
    let m = modes(&[OWN, 13.0], 0.01);
    let r = run(&m, pushed(&[1.0, 2.0], Curve::constant(1.0)), 1.0, 0.004);
    // More nodes than are worked on at a time.
    let shape = |k: f64| -> Vec<f64> { (0..3000).map(|i| (k * f64::from(i)).sin()).collect() };
    let (a, b) = (shape(0.7), shape(0.3));
    let patterns: [&[f64]; 4] = [&a, &b, &[], &[]];
    let seen = (Quantity::Displacement, Frame::Relative);
    let found = envelope(&r, &patterns, Form::Length, seen, &never).unwrap();
    assert_eq!(found.len(), 1000);
    for n in [0, 511, 512, 999] {
        let axis = |i: usize| {
            let p = [a[3 * n + i], b[3 * n + i], 0.0, 0.0];
            r.history(&p, seen.0, seen.1).unwrap()
        };
        let [x, y, z] = [0, 1, 2].map(axis);
        let length = |t: usize| (x[t].powi(2) + y[t].powi(2) + z[t].powi(2)).sqrt();
        let want = (0..r.times.len()).map(length).fold(0.0, f64::max);
        near("a node", found[n].value, want, 1e-12);
        near("its time", length(found[n].time), want, 1e-12);
    }
}

#[test]
fn what_cannot_be_run_is_refused() {
    let m = modes(&[OWN], 0.0);
    let span = TimeSpan {
        end: 1.0,
        step: 1e-9,
    };
    let e = [pushed(&[1.0], Curve::constant(1.0))];
    let many = transient(&m, &e, span, &Start::Rest, &never).unwrap_err();
    assert!(
        matches!(many, ResponseError::TooManySteps(_)),
        "error: {many}"
    );
    let span = TimeSpan::proposed(&m, 1.0);
    let stopped = transient(&m, &e, span, &Start::Rest, &|| true).unwrap_err();
    assert_eq!(stopped, ResponseError::Stopped);
    let base = Excitation {
        drive: Drive::Base(Quantity::Displacement),
        ..shaken(Curve::constant(1.0))
    };
    let base = transient(&m, &[base], span, &Start::Rest, &never).unwrap_err();
    assert_eq!(base, ResponseError::NeedsAcceleration);
}

/// A mass that nothing holds, under a force that stays: `F t² / 2`.
#[test]
fn a_free_mass_is_pushed_away() {
    let m = modes(&[0.0, 50.0], 0.02);
    let load = [pushed(&[3.0, 0.0], Curve::constant(1.0))];
    let span = TimeSpan {
        end: 0.2,
        step: 0.01,
    };
    let run = transient(&m, &load, span, &Start::Rest, &never).unwrap();
    let way = run.history(
        &[1.0, 0.0, 0.0, 0.0],
        Quantity::Displacement,
        Frame::Absolute,
    );
    near("the way", *way.unwrap().last().unwrap(), 1.5 * 0.04, 1e-12);
    // It is nowhere at rest under a load.
    assert!(transient(&m, &load, span, &Start::Settled, &never).is_err());
}
