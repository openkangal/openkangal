// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar hangs from a hinge and is let go far from its lowest position. Its
//! period is `2 pi sqrt(J / P) / M(1, cos(a / 2))` with the inertia `J` about
//! the hinge, the moment `P` of the weight when the bar lies flat, the swing
//! `a` and Gauss' arithmetic-geometric mean `M`: the complete elliptic
//! integral (Abramowitz and Stegun, 17.6.3).

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::pendulum_period;

const LENGTH: f64 = 300.0;
const MASS: f64 = 1e-3;
const SWING: f64 = 2.5;

fn period() -> f64 {
    let inertia = MASS * LENGTH * LENGTH / 3.0;
    pendulum_period(inertia, 0.5 * MASS * GRAVITY * LENGTH, SWING)
}

pub fn problem() -> Problem {
    Problem {
        id: "pendulum",
        title: "Pendulum with a large swing",
        physics: Physics::Motion,
        about: "A slender bar on a hinge is let go 143 degrees from its lowest position.",
        source: Source::ClosedForm("complete elliptic integral; Abramowitz and Stegun, 17.6"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("swing", SWING, "rad"),
            Input::new("gravity", GRAVITY, "mm/s²"),
        ],
        checks: vec![
            Check::exact("period", "s", period(), 1e-4),
            Check::theory("energy found over that at the start", "", 1.0, 1e-4),
        ],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Bar", MASS, DVec3::ZERO, DVec3::NEG_Y * LENGTH),
        ],
        joints: vec![hinge("Hinge", [0, 1], DVec3::ZERO)],
        gravity: DVec3::NEG_Y * GRAVITY,
        start: vec![at_start(0, Along::Turn, Some(SWING), 0.0)],
        ..Model::default()
    };
    // It is at the bottom after a quarter, and again a whole period later.
    let out = follow(&model, 1.25 * period(), 5, size)?;
    let found = through_zero(last(&out)) - through_zero(&out.moments[1]);
    let energy = 1.0 + out.quality.imbalance;
    Ok(measured(&model, &out, vec![found, energy]))
}
