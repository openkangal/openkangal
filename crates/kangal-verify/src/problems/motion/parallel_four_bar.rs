// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two equal bars carry a third one that stays level: the four-bar mechanism
//! of the benchmarks of multibody codes (González, Dopico, Lugrís, Cuadrado,
//! "A benchmarking system for MBS simulation software", 2006), here hanging.
//! With bars of one length `l` and mass `m` it moves as one pendulum of the
//! inertia `2 m l² / 3 + m l²`, on which the weights pull with `2 m g l`.
//! Its hinges hold three motions twice.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::pendulum_period;

const LENGTH: f64 = 1000.0;
const MASS: f64 = 1e-3;
const SWING: f64 = 1.2;

fn period() -> f64 {
    let inertia = 5.0 / 3.0 * MASS * LENGTH * LENGTH;
    pendulum_period(inertia, 2.0 * MASS * GRAVITY * LENGTH, SWING)
}

pub fn problem() -> Problem {
    Problem {
        id: "parallel-four-bar",
        title: "Parallel four-bar mechanism",
        physics: Physics::Motion,
        about: "Two equal bars hang from the frame and carry a third one; let go 69 degrees from their lowest position.",
        source: Source::ClosedForm("one pendulum of the inertia of all three bars"),
        inputs: vec![
            Input::new("length of each bar", LENGTH, "mm"),
            Input::new("swing", SWING, "rad"),
            Input::new("gravity", GRAVITY, "mm/s²"),
        ],
        checks: vec![Check::exact("period", "s", period(), 1e-4)],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (a, b) = (DVec3::NEG_Y * LENGTH, DVec3::new(LENGTH, -LENGTH, 0.0));
    let far = DVec3::X * LENGTH;
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("First bar", MASS, DVec3::ZERO, a),
            bar("Level bar", MASS, a, b),
            bar("Second bar", MASS, far, b),
        ],
        joints: vec![
            hinge("A", [0, 1], DVec3::ZERO),
            hinge("B", [1, 2], a),
            hinge("C", [2, 3], b),
            hinge("D", [0, 3], far),
        ],
        gravity: DVec3::NEG_Y * GRAVITY,
        start: vec![at_start(0, Along::Turn, Some(SWING), 0.0)],
        ..Model::default()
    };
    let out = follow(&model, 1.25 * period(), 5, size)?;
    let found = through_zero(last(&out)) - through_zero(&out.moments[1]);
    Ok(measured(&model, &out, vec![found]))
}
