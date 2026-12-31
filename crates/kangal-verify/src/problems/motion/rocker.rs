// SPDX-License-Identifier: AGPL-3.0-or-later
//! A crank and rocker. Its angles follow from two circles that cross
//! (Freudenstein, "Approximate synthesis of four-bar linkages", 1955, gives
//! the equation between them), its torque from the energy: without weight and
//! with a crank in balance, `torque * speed` is the change of the energy of
//! the rocker, here the only part with mass worth naming.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::rocker_angle;
use std::f64::consts::FRAC_PI_2;

const FRAME: f64 = 100.0;
const CRANK: f64 = 30.0;
const COUPLER: f64 = 90.0;
const ROCKER: f64 = 60.0;
const SPEED: f64 = 20.0;
/// Of the rocker about its pivot, t·mm².
const INERTIA: f64 = 5.0;

fn angle(at: f64) -> f64 {
    rocker_angle(FRAME, CRANK, COUPLER, ROCKER, at)
}

/// `J b'' b' w²`, the derivatives by the angle of the crank from its
/// neighbours.
fn torque(at: f64) -> f64 {
    let h = 1e-3;
    let v = [-2.0, -1.0, 0.0, 1.0, 2.0].map(|k| angle(at + k * h));
    let first = (v[0] - 8.0 * v[1] + 8.0 * v[3] - v[4]) / (12.0 * h);
    let second = (-v[0] + 16.0 * v[1] - 30.0 * v[2] + 16.0 * v[3] - v[4]) / (12.0 * h * h);
    INERTIA * first * second * SPEED * SPEED
}

pub fn problem() -> Problem {
    Problem {
        id: "crank-and-rocker",
        title: "Crank and rocker",
        physics: Physics::Motion,
        about: "A four-bar linkage whose crank turns evenly; seen after a quarter of a turn.",
        source: Source::ClosedForm("Freudenstein's equation and the energy of the rocker"),
        inputs: vec![
            Input::new("frame", FRAME, "mm"),
            Input::new("crank", CRANK, "mm"),
            Input::new("coupler", COUPLER, "mm"),
            Input::new("rocker", ROCKER, "mm"),
            Input::new("inertia of the rocker about its pivot", INERTIA, "t·mm²"),
            Input::new("speed of the crank", SPEED, "rad/s"),
        ],
        checks: vec![
            Check::theory(
                "turn of the rocker",
                "rad",
                angle(FRAC_PI_2) - angle(0.0),
                1e-8,
            ),
            // The light coupler counts for less than this.
            Check::theory("torque of the crank", "N·mm", torque(FRAC_PI_2), 1e-4),
        ],
        status: driven(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let pin = DVec3::X * CRANK;
    let pivot = DVec3::X * FRAME;
    let b = angle(0.0);
    let top = pivot + ROCKER * DVec3::new(b.cos(), b.sin(), 0.0);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Crank", 1e-3, DVec3::ZERO, pin),
            bar("Coupler", 1e-9, pin, top),
            Body::new("Rocker", 1e-3, pivot, DMat3::IDENTITY * INERTIA),
        ],
        joints: vec![
            hinge("Main", [0, 1], DVec3::ZERO),
            hinge("Pin", [1, 2], pin),
            hinge("Top", [2, 3], top),
            hinge("Pivot", [0, 3], pivot),
        ],
        drives: crank(SPEED),
        ..Model::default()
    };
    let out = follow(&model, FRAC_PI_2 / SPEED, 10, size)?;
    let m = last(&out);
    let values = vec![m.joints[3].values[0], m.drives[0].effort];
    Ok(measured(&model, &out, values))
}
