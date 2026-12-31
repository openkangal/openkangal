// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanisms whose drives decide everything.

use super::*;
use crate::hand::{rocker_angle, SliderCrank};
use crate::{By, Coupling};
use std::f64::consts::TAU;

/// Crank, rod and slider in the plane z = 0, drawn with the crank along x.
fn slider_crank(m: &SliderCrank, start: f64) -> Model {
    let pin = DVec3::X * m.crank;
    let end = DVec3::X * (m.crank + m.rod);
    let mut rod = bar("Rod", m.rod_mass, pin, end);
    rod.inertia = DMat3::from_diagonal(DVec3::new(1e-3, 1.0, 1.0) * m.rod_inertia);
    Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Crank", 1e-3, DVec3::ZERO, pin),
            rod,
            ball("Slider", m.slider_mass, 10.0, end),
        ],
        joints: vec![
            hinge("Main", [0, 1], DVec3::ZERO),
            hinge("Crank pin", [1, 2], pin),
            hinge("Piston pin", [2, 3], end),
            Joint::new("Guide", JointKind::Prismatic, [0, 3], end, DVec3::X),
        ],
        drives: vec![turns(0, Law::even(start, m.speed))],
        ..Model::default()
    }
}

const ENGINE: SliderCrank = SliderCrank {
    crank: 40.0,
    rod: 140.0,
    speed: 100.0,
    slider_mass: 5e-4,
    rod_mass: 7e-4,
    rod_inertia: 1.2,
};

#[test]
fn the_slider_crank_needs_the_torque_of_the_closed_form() {
    let start = 0.6;
    let model = slider_crank(&ENGINE, start);
    let out = go(&model, TAU / ENGINE.speed, 90);
    assert_eq!((out.freedom.free, out.freedom.left), (1, 0));
    let largest = (0..90)
        .map(|k| ENGINE.torque(TAU * f64::from(k) / 90.0).abs())
        .fold(0.0, f64::max);
    for m in &out.moments {
        let at = start + ENGINE.speed * m.time;
        let x = m.joints[3].values[1] + ENGINE.crank + ENGINE.rod;
        assert_near(x, ENGINE.slider(at), 1e-8);
        let a = ENGINE.slider_acceleration(at);
        assert_near(m.accelerations[3].along.x, a, 1e-6 * 4e5);
        assert_near(m.drives[0].effort, ENGINE.torque(at), 1e-6 * largest);
        let power = m.drives[0].effort * ENGINE.speed;
        assert_near(m.drives[0].power, power, 1e-12 * largest * ENGINE.speed);
    }
    assert_balanced(&model, &out);
    assert!(out.quality.imbalance < 1e-5, "{:?}", out.quality);
}

/// Three hinges and a slide in one plane hold three motions out of it twice
/// over. The forces in the plane are decided all the same.
#[test]
fn a_flat_linkage_is_held_three_times_too_often() {
    let model = slider_crank(&ENGINE, 0.6);
    let out = go(&model, 0.01, 4);
    assert_eq!(out.freedom.doubled, 3);
    assert_eq!(out.freedom.joints, [0, 1, 2, 3]);
    // The main bearing: across are both directions of the plane.
    let main = &out.moments[2].joints[0];
    assert_eq!(main.undecided, [false, false, true, true, true, false]);
    // A ball joint and one that turns about two axes hold no motion twice.
    let mut exact = model.clone();
    exact.joints[2].kind = JointKind::Spherical;
    exact.joints[1].kind = JointKind::Universal;
    exact.joints[1].axis = DVec3::Z;
    exact.joints[1].across = DVec3::Y;
    let once = go(&exact, 0.01, 4);
    assert_eq!((once.freedom.doubled, once.freedom.left), (0, 0));
    assert!(once
        .moments
        .iter()
        .all(|m| m.joints.iter().all(|j| j.undecided == [false; 6])));
    for (a, b) in out.moments.iter().zip(&once.moments) {
        assert_near(a.drives[0].effort, b.drives[0].effort, 1e-3);
    }
}

#[test]
fn a_four_bar_linkage_closes_as_its_circles_cross() {
    let (frame, crank, coupler, rocker) = (100.0, 30.0, 90.0, 60.0);
    let at = 0.8;
    let b = rocker_angle(frame, crank, coupler, rocker, at);
    let pin = DVec3::new(at.cos(), at.sin(), 0.0) * crank;
    let pivot = DVec3::X * frame;
    let top = pivot + DVec3::new(b.cos(), b.sin(), 0.0) * rocker;
    assert_near(pin.distance(top), coupler, 1e-9);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Crank", 1e-3, DVec3::ZERO, pin),
            bar("Coupler", 2e-3, pin, top),
            bar("Rocker", 1.5e-3, top, pivot),
        ],
        joints: vec![
            hinge("O", [0, 1], DVec3::ZERO),
            hinge("A", [1, 2], pin),
            hinge("B", [2, 3], top),
            hinge("C", [0, 3], pivot),
        ],
        drives: vec![turns(0, Law::even(0.0, 10.0))],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    };
    let out = go(&model, TAU / 10.0, 60);
    for m in &out.moments {
        let want = rocker_angle(frame, crank, coupler, rocker, at + 10.0 * m.time) - b;
        let off = (m.joints[3].values[0] - want).rem_euclid(TAU);
        assert!(off.min(TAU - off) < 1e-8, "{off}");
    }
    assert_near(out.moments[60].joints[0].values[0], TAU, 1e-9);
    assert_balanced(&model, &out);
}

/// A gear of 2 to 1 on two shafts in one frame: the torque on the first is
/// that of the second over the ratio.
#[test]
fn a_gear_carries_the_torque_by_its_ratio() {
    let wheel = |name: &str, i: f64, at: DVec3| {
        Body::new(
            name,
            1e-3,
            at,
            DMat3::from_diagonal(DVec3::new(0.6, 0.6, 1.0) * i),
        )
    };
    let away = DVec3::X * 60.0;
    let law = Law::new(|t| [50.0 * t * t, 100.0 * t, 100.0]);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            wheel("Pinion", 2.0, DVec3::ZERO),
            wheel("Wheel", 30.0, away),
        ],
        joints: vec![hinge("In", [0, 1], DVec3::ZERO), hinge("Out", [0, 2], away)],
        couplings: vec![Coupling {
            name: "Gear".into(),
            first: (0, Along::Turn),
            second: (1, Along::Turn),
            ratio: 2.0,
        }],
        drives: vec![turns(0, law)],
        ..Model::default()
    };
    let out = go(&model, 1.0, 10);
    let m = &out.moments[10];
    assert_near(m.joints[0].values[0], 50.0, 1e-8);
    assert_near(m.joints[1].values[0], -25.0, 1e-8);
    // 2 * 100 of itself and 30 * 50 / 2 of the wheel.
    assert_near(m.drives[0].effort, 950.0, 1e-6);
    let on_wheel = m
        .applied
        .iter()
        .find(|a| a.by == By::Coupling(0) && a.body == 2);
    assert_near(on_wheel.unwrap().moment.z, -1500.0, 1e-6);
}

/// A nut on a thread that lifts a weight: the torque is the weight by the way
/// of a radian.
#[test]
fn a_screw_lifts_by_its_pitch() {
    let nut = ball("Nut", 2e-3, 10.0, DVec3::ZERO);
    let model = Model {
        bodies: vec![Body::ground("Screw"), nut],
        joints: vec![Joint::new(
            "Thread",
            JointKind::Screw { pitch: 5.0 },
            [0, 1],
            DVec3::ZERO,
            DVec3::Z,
        )],
        drives: vec![turns(0, Law::even(0.0, TAU))],
        gravity: DVec3::NEG_Z * G,
        ..Model::default()
    };
    let out = go(&model, 2.0, 8);
    let last = &out.moments[8];
    assert_near(last.joints[0].values[1], 10.0, 1e-8);
    assert_near(last.drives[0].effort, 2e-3 * G * 5.0 / TAU, 1e-8);
    assert_near(last.energy.given, 2e-3 * G * 10.0, 1e-6);
}
