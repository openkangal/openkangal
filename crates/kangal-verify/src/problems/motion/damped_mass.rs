// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mass on a spring with a damper, let go at rest:
//! `x = x0 e^(-d w t) (cos(w' t) + d w / w' sin(w' t))` with
//! `w' = w sqrt(1 - d²)`.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::damped;
use kangal_motion::Spring;

const MASS: f64 = 2e-3;
const STIFFNESS: f64 = 5.0;
const DAMPING: f64 = 0.1;
const START: f64 = 20.0;
const TIME: f64 = 0.25;

fn rate() -> f64 {
    (STIFFNESS / MASS).sqrt()
}

pub fn problem() -> Problem {
    Problem {
        id: "damped-mass",
        title: "Mass on a spring with a damper",
        physics: Physics::Motion,
        about: "A mass on a guide is let go 20 mm from where its spring is at rest.",
        source: Source::ClosedForm("damped oscillator"),
        inputs: vec![
            Input::new("mass", MASS, "t"),
            Input::new("stiffness", STIFFNESS, "N/mm"),
            Input::new("damping ratio", DAMPING, ""),
        ],
        checks: vec![Check::exact(
            "place after a quarter of a second",
            "mm",
            damped(START, rate(), DAMPING, TIME),
            1e-3,
        )],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let guide = Joint::new("Guide", JointKind::Prismatic, [0, 1], DVec3::ZERO, DVec3::X);
    let model = Model {
        bodies: vec![Body::ground("Frame"), lump("Mass", MASS, DVec3::ZERO)],
        joints: vec![guide],
        springs: vec![Spring {
            name: "Spring".into(),
            bodies: [0, 1],
            points: [DVec3::NEG_X * 100.0, DVec3::ZERO],
            stiffness: STIFFNESS,
            damping: 2.0 * DAMPING * MASS * rate(),
            length: 100.0,
        }],
        start: vec![at_start(0, Along::Slide, Some(START), 0.0)],
        ..Model::default()
    };
    let out = follow(&model, TIME, 5, size)?;
    let place = last(&out).joints[0].values[1];
    Ok(measured(&model, &out, vec![place]))
}
