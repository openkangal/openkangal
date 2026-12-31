// SPDX-License-Identifier: AGPL-3.0-or-later
//! What cannot be computed is said, with the reason.

use super::*;
use crate::MotionError;

fn asked(model: &Model) -> Result<Outcome, MotionError> {
    let settings = Settings {
        kept: 10,
        ..Settings::default()
    };
    run(model, &settings, &mut |_| true)
}

fn wheel() -> Model {
    Model {
        bodies: vec![
            Body::ground("Frame"),
            ball("Wheel", 1e-3, 10.0, DVec3::ZERO),
        ],
        joints: vec![hinge("Axle", [0, 1], DVec3::ZERO)],
        drives: vec![turns(0, Law::even(0.0, 5.0))],
        ..Model::default()
    }
}

#[test]
fn a_part_without_mass_is_named() {
    let mut model = wheel();
    model.bodies[1].mass = 0.0;
    assert_eq!(
        asked(&model).unwrap_err(),
        MotionError::NoMass("Wheel".into())
    );
    model.bodies.truncate(1);
    assert_eq!(asked(&model).unwrap_err(), MotionError::NothingMoves);
}

#[test]
fn two_drives_that_disagree_are_found() {
    let mut model = wheel();
    model.drives.push(turns(0, Law::even(0.0, 5.0)));
    assert!(asked(&model).is_ok(), "they agree");
    model.drives[1] = turns(0, Law::even(0.0, 6.0));
    assert_eq!(asked(&model).unwrap_err(), MotionError::Fighting(0.0));
}

/// Of the crank and the rod of [`locking`], mm.
const LENGTHS: (f64, f64) = (50.0, 40.0);

/// A crank that is too long to let its slider pass.
fn locking() -> Model {
    let (r, l) = LENGTHS;
    let (pin, end) = (DVec3::X * r, DVec3::X * (r + l));
    Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Crank", 1e-3, DVec3::ZERO, pin),
            bar("Rod", 1e-3, pin, end),
            ball("Slider", 1e-3, 10.0, end),
        ],
        joints: vec![
            hinge("Main", [0, 1], DVec3::ZERO),
            hinge("Pin", [1, 2], pin),
            hinge("End", [2, 3], end),
            Joint::new("Guide", JointKind::Prismatic, [0, 3], end, DVec3::X),
        ],
        drives: vec![turns(0, Law::even(0.1, 1.0))],
        ..Model::default()
    }
}

/// It goes as far as it can, and what was until then is kept.
fn assert_locks(model: &Model) {
    let (r, l) = LENGTHS;
    let out = asked(model).unwrap();
    // The pin can go up to the length of the rod: asin(40 / 50).
    let Some(MotionError::Stuck(t)) = out.ended else {
        panic!("{:?}", out.ended);
    };
    assert_near(t, (l / r).asin() - 0.1, 1e-4);
    assert_eq!(out.moments.len(), 9);
}

#[test]
fn a_linkage_that_locks_keeps_what_was_before() {
    assert_locks(&locking());
}

/// A pendulum beside it leaves a motion free, so all of them are integrated:
/// the lock is still told as one.
#[test]
fn a_linkage_locks_beside_a_free_motion() {
    let mut model = locking();
    let (hook, bob) = (DVec3::Z * 100.0, DVec3::new(80.0, 0.0, 100.0));
    model.bodies.push(ball("Pendulum", 1e-3, 10.0, bob));
    model.joints.push(hinge("Hook", [0, 4], hook));
    model.gravity = DVec3::NEG_Y * G;
    assert_locks(&model);
}

#[test]
fn it_stops_when_it_is_told_to() {
    let stopped = run(&wheel(), &Settings::default(), &mut |at| at < 0.5);
    assert_eq!(stopped.unwrap_err(), MotionError::Stopped);
}
