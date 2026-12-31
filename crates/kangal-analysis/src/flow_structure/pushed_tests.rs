// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies under a push that is told, so without any flow: against motions known by hand.

use super::*;
use kangal_flow::Agreement;
use std::f64::consts::PI;

const STEP: f64 = 1e-3;

fn weights(step: usize) -> Weights {
    match step {
        0 => (1.0 / STEP, [1.0 / STEP, 0.0]),
        _ => (1.5 / STEP, [2.0 / STEP, -0.5 / STEP]),
    }
}

fn body(mass: f64) -> Pushed {
    Pushed {
        mass,
        inertia: DMat3::from_diagonal(DVec3::splat(1e-3)),
        centre: DVec3::ZERO,
        weight: DVec3::ZERO,
        spring: 0.0,
        loose_at: 0.0,
        damping: 0.0,
        stops: [None; 2],
        bounce: 0.0,
    }
}

/// Follows it for `steps`; `push` by its pose and its speed.
fn follow(
    loose: &mut Loose,
    steps: usize,
    push: impl Fn(usize, &Loose, &Pose) -> Push,
) -> Vec<Ended> {
    let mut out = Vec::new();
    for n in 0..steps {
        let w = weights(n);
        let mut agree = Agreement::new(0.5);
        let mut x = loose.expected(STEP);
        let mut now = push(n, loose, &loose.pose(&x));
        for _ in 0..30 {
            let wants = loose.wants(w, &x, &now);
            let left = wants
                .iter()
                .zip(&x)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            if left < 1e-13 {
                break;
            }
            x = agree.next(&x, &wants);
            now = push(n, loose, &loose.pose(&x));
        }
        out.push(loose.take(w, STEP, &x, &now));
    }
    out
}

/// A mass on a spring swings with sqrt(c / m), and a damper takes from its swings what it
/// should.
#[test]
fn a_mass_on_a_spring_swings() {
    let (mass, spring) = (0.5f64, 200.0f64);
    let damping = 0.04 * (mass * spring).sqrt();
    let own = Pushed {
        spring,
        loose_at: 5.0,
        damping,
        ..body(mass)
    };
    let mut loose = Loose::new(&own, Moves::Along(DVec3::X), 10.0);
    let all = follow(&mut loose, 700, |_, _, _| Push::default());
    let (w, d) = ((spring / mass).sqrt(), 0.02f64);
    for (n, e) in all.iter().enumerate().skip(100).step_by(37) {
        let t = STEP * (n + 1) as f64;
        let swings = w * (1.0 - d * d).sqrt();
        let part = (-d * w * t).exp()
            * ((swings * t).cos() + d / (1.0 - d * d).sqrt() * (swings * t).sin());
        assert!(
            (e.far - 5.0 * (1.0 - part)).abs() < 0.05,
            "{t}: {} {}",
            e.far,
            5.0 * (1.0 - part)
        );
    }
}

/// The fluid that has to move along pushes back by five times the mass of the body: found all
/// the same, and the body falls with a sixth of the force over its mass.
#[test]
fn a_light_body_in_a_heavy_fluid() {
    let own = Pushed {
        weight: DVec3::NEG_Z * 2.0,
        ..body(0.1)
    };
    let mut loose = Loose::new(&own, Moves::Along(DVec3::Z), 10.0);
    let all = follow(&mut loose, 200, |n, l, pose| {
        let (new, old) = weights(n);
        let speeds = |k: usize| match l.past.get(k) {
            Some(State::One { speed, .. }) => *speed,
            _ => 0.0,
        };
        let before: f64 = l.before().iter().zip(old).map(|(p, w)| p.shift.z * w).sum();
        let speed = pose.shift.z * new - before;
        let gains = speed * new - speeds(0) * old[0] - speeds(1) * old[1];
        Push {
            force: DVec3::Z * (-0.5 * gains),
            moment: DVec3::ZERO,
        }
    });
    let last = all.last().unwrap();
    let speeds_up = 2.0 / 0.6;
    assert!(
        (last.speed / (-speeds_up * 0.2) - 1.0).abs() < 1e-6,
        "{last:?}"
    );
    assert!(
        (last.far / (-500.0 * speeds_up * 0.04) - 1.0).abs() < 0.01,
        "{last:?}"
    );
}

/// A bar that hangs swings as a pendulum with the length of its moment of inertia.
#[test]
fn a_bar_swings_about_its_end() {
    let (long, mass) = (0.3, 0.2);
    let across = mass * long * long / 12.0;
    let own = Pushed {
        inertia: DMat3::from_diagonal(DVec3::new(across, across, 1e-6)),
        // Drawn 0.05 rad beside hanging down.
        centre: DVec3::new(150.0 * 0.05f64.sin(), 0.0, -150.0 * 0.05f64.cos()),
        weight: DVec3::NEG_Z * (mass * 9.81),
        ..body(mass)
    };
    let mut loose = Loose::new(&own, Moves::About(DVec3::ZERO, DVec3::Y), 300.0);
    let period = 2.0 * PI * (2.0 * long / (3.0 * 9.81)).sqrt();
    let steps = (period / STEP).round() as usize;
    let all = follow(&mut loose, steps, |_, _, _| Push::default());
    assert!(all.last().unwrap().far.abs() < 0.002, "{:?}", all.last());
    // Half a period later it is on the other side.
    let other = all[steps / 2].far.abs();
    assert!((other - 0.1).abs() < 0.002, "{other}");
}

/// Falling on a stop it comes back with a part of its speed, and ends lying on it with its
/// weight.
#[test]
fn a_stop_throws_back_and_holds() {
    let own = Pushed {
        weight: DVec3::NEG_Z * 9.81,
        stops: [Some(-10.0), None],
        bounce: 0.5,
        ..body(1.0)
    };
    let mut loose = Loose::new(&own, Moves::Along(DVec3::Z), 10.0);
    let all = follow(&mut loose, 400, |_, _, _| Push::default());
    let hits = all
        .iter()
        .position(|e| (e.far + 10.0).abs() < 1e-6)
        .unwrap();
    let falls = (2.0 * 0.01 / 9.81f64).sqrt();
    assert!((STEP * (hits + 1) as f64 - falls).abs() < 2.0 * STEP);
    assert!(
        (all[hits].speed / (0.5 * 9.81 * falls) - 1.0).abs() < 0.05,
        "{:?}",
        all[hits]
    );
    assert!(all.iter().all(|e| e.far > -10.0 - 1e-9));
    let last = all.last().unwrap();
    assert!(
        (last.far + 10.0).abs() < 1e-6 && (last.held - 9.81).abs() < 0.02,
        "{last:?}"
    );
}

/// Free in all ways and left alone it keeps going and turning; the moment of its motion stays.
#[test]
fn a_body_let_go_keeps_turning() {
    let own = Pushed {
        inertia: DMat3::from_diagonal(DVec3::new(1e-3, 2e-3, 3e-3)),
        ..body(1.0)
    };
    let mut loose = Loose::new(&own, Moves::Freely, 50.0);
    // Pushed at the ends of ten steps, then let go: half a step more than ten in the mean.
    let all = follow(&mut loose, 400, |n, _, _| match n < 10 {
        true => Push {
            force: DVec3::X * 100.0,
            moment: DVec3::new(0.0, 0.0, 3.0),
        },
        false => Push::default(),
    });
    let last = all.last().unwrap();
    assert!((last.speed - 1.05).abs() < 1e-3, "{last:?}");
    let State::Any { spin, turned, .. } = loose.past[0] else {
        panic!("it moves along a line");
    };
    assert!((spin.z - 0.0315).abs() < 1e-4 && spin.x.abs() < 1e-12);
    // About its third axis with 10.5 rad/s, begun in the course of these steps.
    let angle = 10.5 * STEP * (400.0 - 5.25);
    let turns = 2.0 * turned.z.atan2(turned.w);
    let off = (turns - angle).rem_euclid(2.0 * PI);
    assert!(off.min(2.0 * PI - off) < 0.05, "{turns} {angle}");
}
