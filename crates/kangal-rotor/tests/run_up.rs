// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor on its way through a critical speed, against one mass followed by
//! itself in steps a hundred times finer (docs/design/rotor-dynamics.md,
//! "Running up").

use kangal_response::never;
use kangal_rotor::*;
use std::f64::consts::{PI, TAU};

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

const MASS: f64 = 0.002;
const STIFFNESS: f64 = 500.0;
const OFF: f64 = 0.01;
const LENGTH: f64 = 200.0;

/// A stiff light shaft with a disc in its middle: one mass on two bearings.
/// `ratio` of the critical damping.
fn one_mass(ratio: f64) -> (Rotor, f64) {
    let own = (2.0 * STIFFNESS / MASS).sqrt();
    let damping = ratio * MASS * own;
    let rotor = Rotor {
        stations: (0..5).map(|i| LENGTH * f64::from(i) / 4.0).collect(),
        shaft: (0..4)
            .map(|gap| ShaftPiece {
                gap,
                outer: 60.0,
                inner: 0.0,
                young: 210_000.0,
                poisson: 0.3,
                density: 1e-14,
                loss_time: 0.0,
            })
            .collect(),
        discs: vec![Disc {
            station: 2,
            mass: MASS,
            polar: 0.0,
            diametral: 5.0,
        }],
        bearings: vec![
            Bearing::even(0, STIFFNESS, damping),
            Bearing::even(4, STIFFNESS, damping),
        ],
        housing: None,
        without_shear: true,
    };
    (rotor, own)
}

const OFF_AXIS: [Unbalance; 1] = [Unbalance {
    station: 2,
    moment: MASS * OFF,
    angle: 0.0,
}];

fn passage(speeds: &[[f64; 2]]) -> Passage<'_> {
    Passage {
        speeds,
        unbalances: &OFF_AXIS,
        blow: None,
        shaken: None,
        watched: &[2],
        kept: 200,
    }
}

/// The largest way of a mass with `x'' + 2 z w x' + w² x = push` in both
/// directions, by the formulas of Runge and Kutta.
fn followed(own: f64, ratio: f64, gain: f64, time: f64) -> f64 {
    let push = |t: f64| {
        let (speed, angle) = (gain * t, 0.5 * gain * t * t);
        let (sin, cos) = angle.sin_cos();
        [
            OFF * (speed * speed * cos + gain * sin),
            OFF * (speed * speed * sin - gain * cos),
        ]
    };
    let change = |t: f64, s: [f64; 4]| {
        let p = push(t);
        let of = |x: f64, v: f64, p: f64| p - 2.0 * ratio * own * v - own * own * x;
        [s[2], s[3], of(s[0], s[2], p[0]), of(s[1], s[3], p[1])]
    };
    let on = |s: [f64; 4], d: [f64; 4], h: f64| [0, 1, 2, 3].map(|i| s[i] + h * d[i]);
    let steps = (time * gain * time / TAU * 2000.0) as usize;
    let h = time / steps as f64;
    let (mut s, mut most) = ([0.0; 4], 0.0f64);
    for i in 0..steps {
        let t = h * i as f64;
        let a = change(t, s);
        let b = change(t + 0.5 * h, on(s, a, 0.5 * h));
        let c = change(t + 0.5 * h, on(s, b, 0.5 * h));
        let d = change(t + h, on(s, c, h));
        s = [0, 1, 2, 3].map(|i| s[i] + h / 6.0 * (a[i] + 2.0 * (b[i] + c[i]) + d[i]));
        most = most.max(s[0].hypot(s[1]));
    }
    most
}

#[test]
fn a_quick_passage_swings_less() {
    let ratio = 0.02;
    let (rotor, own) = one_mass(ratio);
    let standing = OFF / (2.0 * ratio);
    let mut before = 0.0;
    // So many turns up to the critical speed; it goes on to twice as fast.
    for turns in [10.0, 50.0] {
        let time = 2.0 * turns * TAU / own;
        let speeds = [[0.0, 0.0], [2.0 * time, 2.0 * own]];
        let run = rotor.run_up(&passage(&speeds), &never).unwrap();
        let want = followed(own, ratio, own / time, 2.0 * time);
        near("the largest way", run.swing, want, 0.01);
        assert!(run.swing > before && run.swing < standing);
        // It comes late.
        assert!(run.speed > own, "{} at {}", run.swing, run.speed);
        // Each bearing carries half of what the mass does.
        near(
            "on a bearing",
            run.forces[0][0],
            STIFFNESS * run.swing,
            0.01,
        );
        assert_eq!(run.stretches.len(), 200);
        let kept = run
            .stretches
            .iter()
            .map(|s| s.swings[0])
            .fold(0.0, f64::max);
        near("what is kept", kept, run.swing, 1e-9);
        before = run.swing;
    }
}

#[test]
fn a_very_slow_passage_is_as_bad_as_standing_there() {
    let ratio = 0.05;
    let (rotor, own) = one_mass(ratio);
    let speeds = [[0.0, 0.8 * own], [3000.0 / own * TAU, 1.2 * own]];
    let run = rotor.run_up(&passage(&speeds), &never).unwrap();
    let peak = OFF / (2.0 * ratio * (1.0 - ratio * ratio).sqrt());
    near("the peak", run.swing, peak, 0.005);
}

/// At an even speed it goes on as it started: in its circle.
#[test]
fn an_even_speed_stays_steady() {
    let (rotor, own) = one_mass(0.05);
    let speeds = [[0.0, 0.7 * own], [40.0 * TAU / own, 0.7 * own]];
    let run = rotor.run_up(&passage(&speeds), &never).unwrap();
    let still = rotor.unbalance(&[0.7 * own], &OFF_AXIS, &never).unwrap();
    for s in &run.stretches {
        near("the circle", s.swings[0], still[0].orbits[2].major, 0.005);
        near("the force", s.forces[0], still[0].bearing_forces[0], 0.005);
    }
}

/// A push much shorter than a swing gives the mass a speed: `way = I / (m
/// w)`. A base that jerks does the same with `I / m` its own change of speed.
#[test]
fn a_short_blow_gives_a_speed() {
    let (rotor, own) = one_mass(0.0);
    let long = TAU / own;
    let speeds = [[0.0, 0.01 * own], [2.0 * long, 0.01 * own]];
    let length = long / 100.0;
    let area = 2.0 * length / PI;
    let blow = Blow {
        station: 2,
        force: 300.0,
        angle: 0.7,
        start: 0.1 * long,
        length,
    };
    let of_blow = Passage {
        unbalances: &[],
        blow: Some(blow),
        ..passage(&speeds)
    };
    let run = rotor.run_up(&of_blow, &never).unwrap();
    near("a blow", run.swing, blow.force * area / (MASS * own), 0.01);
    near(
        "its direction",
        run.shape[2][1].atan2(run.shape[2][0]).tan(),
        0.7f64.tan(),
        0.01,
    );
    let shaken = Shaken {
        acceleration: 1e5,
        angle: 0.0,
        start: 0.1 * long,
        length,
        half_waves: 1,
    };
    let of_base = Passage {
        unbalances: &[],
        shaken: Some(shaken),
        ..passage(&speeds)
    };
    let run = rotor.run_up(&of_base, &never).unwrap();
    near("a base", run.swing, shaken.acceleration * area / own, 0.01);
}

#[test]
fn what_cannot_be_run_is_refused() {
    let (rotor, own) = one_mass(0.05);
    let falls = [[1.0, 0.0], [0.5, own]];
    assert!(rotor.run_up(&passage(&falls), &never).is_err());
    let long = [[0.0, own], [1e7, own]];
    assert!(rotor.run_up(&passage(&long), &never).is_err());
    let speeds = [[0.0, own], [1.0, own]];
    let nowhere = Passage {
        watched: &[9],
        ..passage(&speeds)
    };
    let refused = rotor.run_up(&nowhere, &never).unwrap_err();
    assert_eq!(refused, RotorError::NoSuchStation(9));
    let stop = rotor.run_up(&passage(&speeds), &|| true);
    assert!(stop.is_err());
}
