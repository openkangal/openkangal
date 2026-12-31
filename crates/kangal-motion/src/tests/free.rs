// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free motions against closed forms.

use super::*;
use crate::hand::{damped, pendulum_period, slow_precession};
use crate::{Effort, JointSpring, Push, Spring, StartAt};
use std::f64::consts::FRAC_PI_2;

const LENGTH: f64 = 300.0;

/// A bar that hangs along -y from the origin.
fn pendulum() -> Model {
    Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Bar", 1e-3, DVec3::ZERO, DVec3::NEG_Y * LENGTH),
        ],
        joints: vec![hinge("Pivot", [0, 1], DVec3::ZERO)],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    }
}

fn from(joint: usize, value: f64, speed: f64) -> StartAt {
    StartAt {
        joint,
        along: Along::Turn,
        value: Some(value),
        speed: Some(speed),
    }
}

#[test]
fn a_pendulum_with_a_large_swing_keeps_its_period() {
    let mut model = pendulum();
    let swing = 2.5;
    model.start = vec![from(0, swing, 0.0)];
    let m = 1e-3;
    let inertia = m * LENGTH * LENGTH / 3.0;
    let period = pendulum_period(inertia, m * G * LENGTH / 2.0, swing);
    let out = go(&model, 3.0 * period, 12);
    for (k, want) in [(0, swing), (2, -swing), (4, swing), (12, swing)] {
        assert_near(out.moments[k].joints[0].values[0], want, 1e-5);
    }
    assert_near(out.moments[1].joints[0].values[0], 0.0, 1e-5);
    // At the lowest place: the weight and what holds it on its circle.
    let low = &out.moments[1];
    let w = low.joints[0].speeds[0];
    let want = m * (G + w * w * LENGTH / 2.0);
    assert_near(low.applied[0].force.length(), want, 1e-4 * want);
    assert!(out.quality.imbalance < 1e-6, "{:?}", out.quality);
    assert_balanced(&model, &out);
}

/// Two bars on each other, against their equations in the two angles, solved
/// with small steps.
#[test]
fn a_double_pendulum_goes_as_its_two_equations_say() {
    let (l, m) = (LENGTH, 1e-3);
    let mut model = pendulum();
    let (a, b) = (DVec3::NEG_Y * l, DVec3::NEG_Y * 2.0 * l);
    model.bodies.push(bar("Second", m, a, b));
    model.joints.push(hinge("Knee", [1, 2], a));
    let (p, q) = (2.0, 1.0);
    model.start = vec![from(0, p, 0.0), from(1, q, 0.0)];
    let out = go(&model, 1.0, 10);

    // y = angles from the vertical and their speeds.
    let slope = |y: [f64; 4]| {
        let d = y[0] - y[1];
        let (s, c) = d.sin_cos();
        let i = m * l * l;
        let (a11, a12, a22) = (4.0 / 3.0 * i, 0.5 * i * c, i / 3.0);
        let b1 = -0.5 * i * s * y[3] * y[3] - 1.5 * m * G * l * y[0].sin();
        let b2 = 0.5 * i * s * y[2] * y[2] - 0.5 * m * G * l * y[1].sin();
        let det = a11 * a22 - a12 * a12;
        [
            y[2],
            y[3],
            (b1 * a22 - a12 * b2) / det,
            (a11 * b2 - a12 * b1) / det,
        ]
    };
    let add = |y: [f64; 4], k: [f64; 4], h: f64| std::array::from_fn(|i| y[i] + h * k[i]);
    let mut y = [p, p + q, 0.0, 0.0];
    let h = 1e-4;
    for _ in 0..10_000 {
        let k1 = slope(y);
        let k2 = slope(add(y, k1, 0.5 * h));
        let k3 = slope(add(y, k2, 0.5 * h));
        let k4 = slope(add(y, k3, h));
        y = std::array::from_fn(|i| y[i] + h / 6.0 * (k1[i] + 2.0 * (k2[i] + k3[i]) + k4[i]));
    }
    let last = &out.moments[10];
    assert_near(last.joints[0].values[0], y[0], 1e-4);
    assert_near(
        last.joints[0].values[0] + last.joints[1].values[0],
        y[1],
        1e-4,
    );
    assert!(out.quality.imbalance < 1e-6, "{:?}", out.quality);
}

#[test]
fn a_top_goes_round_at_one_lean() {
    let (mass, high, lean) = (1e-3, 40.0, 0.5f64);
    let axis = DVec3::new(lean.sin(), 0.0, lean.cos());
    let (own, across) = (1e-3 * 400.0, 1e-3 * 250.0);
    let line = DMat3::from_cols(axis * axis.x, axis * axis.y, axis * axis.z);
    let inertia = (DMat3::IDENTITY - line) * across + line * own;
    let mut top = Body::new("Top", mass, axis * high, inertia);
    let spin = 600.0;
    let about_tip = across + mass * high * high;
    let p = slow_precession(about_tip, own, spin, mass * G * high, lean).unwrap();
    // Along the axis it turns with `spin`, the precession's part included.
    top.turning = DVec3::Z * p + axis * (spin - p * lean.cos());
    top.speed = top.turning.cross(top.centre);
    let model = Model {
        bodies: vec![Body::ground("Floor"), top],
        joints: vec![Joint::new(
            "Tip",
            JointKind::Spherical,
            [0, 1],
            DVec3::ZERO,
            DVec3::Z,
        )],
        gravity: DVec3::NEG_Z * G,
        ..Model::default()
    };
    let time = 0.5;
    let out = go(&model, time, 10);
    for m in &out.moments {
        let at = m.places[1].at;
        assert_near(at.z, high * lean.cos(), 1e-4 * high);
        let want = DVec3::new((p * m.time).cos(), (p * m.time).sin(), 0.0);
        let flat = DVec3::new(at.x, at.y, 0.0).normalize();
        assert!(flat.distance(want) < 1e-4, "{flat} {want}");
    }
    assert!(out.quality.imbalance < 1e-6, "{:?}", out.quality);
}

#[test]
fn a_mass_on_a_spring_dies_out_as_it_should() {
    let (mass, k, ratio) = (2e-3f64, 5.0f64, 0.1);
    let rate = (k / mass).sqrt();
    let damping = 2.0 * ratio * (k * mass).sqrt();
    let slide = |bodies| Joint::new("Slide", JointKind::Prismatic, bodies, DVec3::ZERO, DVec3::X);
    let mut model = Model {
        bodies: vec![Body::ground("Frame"), ball("Mass", mass, 10.0, DVec3::ZERO)],
        joints: vec![slide([0, 1])],
        joint_springs: vec![JointSpring {
            name: "Spring".into(),
            joint: 0,
            along: Along::Slide,
            stiffness: k,
            damping,
            free_at: 0.0,
        }],
        start: vec![StartAt {
            joint: 0,
            along: Along::Slide,
            value: Some(20.0),
            speed: None,
        }],
        ..Model::default()
    };
    let out = go(&model, 0.5, 25);
    for m in &out.moments {
        let want = damped(20.0, rate, ratio, m.time);
        assert_near(m.joints[0].values[1], want, 1e-5);
    }
    assert!(out.quality.imbalance < 1e-6);
    // The same with a spring between two points in the line of the slide.
    model.joint_springs.clear();
    model.springs = vec![Spring {
        name: "Spring".into(),
        bodies: [0, 1],
        points: [DVec3::NEG_X * 100.0, DVec3::ZERO],
        stiffness: k,
        damping,
        length: 100.0,
    }];
    let same = go(&model, 0.5, 25);
    for (a, b) in out.moments.iter().zip(&same.moments) {
        assert_near(a.joints[0].values[1], b.joints[0].values[1], 1e-5);
    }
}

#[test]
fn a_drive_that_pushes_and_a_force_do_the_same() {
    let mut model = pendulum();
    model.gravity = DVec3::ZERO;
    let mut pushed = model.clone();
    model.drives = vec![Drive {
        name: "Motor".into(),
        joint: 0,
        along: Along::Turn,
        how: How::Pushes(Effort::even(30.0)),
    }];
    pushed.pushes = vec![Push {
        name: "Force".into(),
        body: 1,
        at: DVec3::NEG_Y * LENGTH,
        force: DVec3::X * (30.0 / LENGTH),
        moment: DVec3::ZERO,
        turns: true,
        course: Effort::even(1.0),
        by: None,
    }];
    let inertia = 1e-3 * LENGTH * LENGTH / 3.0;
    let time = (2.0 * FRAC_PI_2 * inertia / 30.0).sqrt();
    for model in [&model, &pushed] {
        let out = go(model, time, 4);
        let last = &out.moments[4];
        assert_near(last.joints[0].values[0], FRAC_PI_2, 1e-6);
        assert_near(last.energy.given, 30.0 * FRAC_PI_2, 1e-4);
        assert_near(last.energy.moving, 30.0 * FRAC_PI_2, 1e-4);
        assert_balanced(model, &out);
    }
}
