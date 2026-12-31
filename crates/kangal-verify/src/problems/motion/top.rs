// SPDX-License-Identifier: AGPL-3.0-or-later
//! A heavy top on its tip that goes round at one lean. Lagrange's top:
//! `I cos(q) p² - C s p + m g h = 0` with the inertia `I` across the axis
//! through the tip, `C` about the axis, the spin `s` along the axis and the
//! lean `q`; the slower of the two answers for `p` is meant (Goldstein,
//! Classical Mechanics, 5.7).

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::slow_precession;

const MASS: f64 = 1e-3;
const HEIGHT: f64 = 40.0;
const LEAN: f64 = 0.5;
const SPIN: f64 = 600.0;
/// About the axis and across it, through the centre of mass, t·mm².
const ABOUT_AXIS: f64 = 0.4;
const ACROSS: f64 = 0.25;
const TIME: f64 = 0.5;

fn precession() -> f64 {
    let about_tip = ACROSS + MASS * HEIGHT * HEIGHT;
    let pull = MASS * GRAVITY * HEIGHT;
    slow_precession(about_tip, ABOUT_AXIS, SPIN, pull, LEAN).unwrap_or(f64::NAN)
}

pub fn problem() -> Problem {
    Problem {
        id: "spinning-top",
        title: "Spinning top",
        physics: Physics::Motion,
        about: "A heavy top on its tip goes round slowly without nodding.",
        source: Source::ClosedForm("Lagrange's top; Goldstein, Classical Mechanics, 5.7"),
        inputs: vec![
            Input::new("mass", MASS, "t"),
            Input::new("height of the centre of mass", HEIGHT, "mm"),
            Input::new("inertia about the axis", ABOUT_AXIS, "t·mm²"),
            Input::new("inertia across it, through the centre", ACROSS, "t·mm²"),
            Input::new("spin", SPIN, "rad/s"),
            Input::new("lean", LEAN, "rad"),
        ],
        checks: vec![
            Check::exact(
                "way round in half a second",
                "rad",
                precession() * TIME,
                1e-3,
            ),
            Check::exact("height at the end", "mm", HEIGHT * LEAN.cos(), 1e-3),
        ],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let axis = DVec3::new(LEAN.sin(), 0.0, LEAN.cos());
    let line = DMat3::from_cols(axis * axis.x, axis * axis.y, axis * axis.z);
    let inertia = (DMat3::IDENTITY - line) * ACROSS + line * ABOUT_AXIS;
    let mut top = Body::new("Top", MASS, axis * HEIGHT, inertia);
    let p = precession();
    top.turning = DVec3::Z * p + axis * (SPIN - p * LEAN.cos());
    top.speed = top.turning.cross(top.centre);
    let tip = Joint::new("Tip", JointKind::Spherical, [0, 1], DVec3::ZERO, DVec3::Z);
    let model = Model {
        bodies: vec![Body::ground("Floor"), top],
        joints: vec![tip],
        gravity: DVec3::NEG_Z * GRAVITY,
        ..Model::default()
    };
    let out = follow(&model, TIME, 50, size)?;
    // The angle from moment to moment, summed.
    let angle = |m: &Moment| m.places[1].at.y.atan2(m.places[1].at.x);
    let ways = out.moments.windows(2).map(|w| {
        let way = angle(&w[1]) - angle(&w[0]);
        way.rem_euclid(std::f64::consts::TAU)
    });
    let round: f64 = ways.sum();
    Ok(measured(
        &model,
        &out,
        vec![round, last(&out).places[1].at.z],
    ))
}
