// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bars on each other, let go far up. Its motion has no closed form and
//! small errors grow quickly, so it is judged by what must stay: the energy,
//! and at every moment the balance of all forces on each bar.

use super::*;
use crate::{Check, Input, Physics, Source};

const LENGTH: f64 = 300.0;
const MASS: f64 = 1e-3;
const TIME: f64 = 3.0;

pub fn problem() -> Problem {
    Problem {
        id: "double-pendulum",
        title: "Double pendulum",
        physics: Physics::Motion,
        about: "Two slender bars on each other are let go from far up and tumble for 3 s.",
        source: Source::ClosedForm("the energy stays"),
        inputs: vec![
            Input::new("length of each bar", LENGTH, "mm"),
            Input::new("first angle", 2.0, "rad"),
            Input::new("second angle to the first", 1.0, "rad"),
            Input::new("gravity", GRAVITY, "mm/s²"),
        ],
        checks: vec![
            Check::theory("energy found over that at the start", "", 1.0, 1e-3),
            Check::zero("forces on a bar that are left over", 1e-8),
        ],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (knee, end) = (DVec3::NEG_Y * LENGTH, DVec3::NEG_Y * 2.0 * LENGTH);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Upper bar", MASS, DVec3::ZERO, knee),
            bar("Lower bar", MASS, knee, end),
        ],
        joints: vec![
            hinge("Hinge", [0, 1], DVec3::ZERO),
            hinge("Knee", [1, 2], knee),
        ],
        gravity: DVec3::NEG_Y * GRAVITY,
        start: vec![
            at_start(0, Along::Turn, Some(2.0), 0.0),
            at_start(1, Along::Turn, Some(1.0), 0.0),
        ],
        ..Model::default()
    };
    let out = follow(&model, TIME, 100, size)?;
    let left = |k: usize| {
        let of = [1, 2].map(|body| out.loads_on(&model, k, body));
        let all = of.into_iter().flatten().flat_map(|l| l.left);
        all.fold(0.0, f64::max)
    };
    let left = (0..out.moments.len()).map(left).fold(0.0, f64::max);
    let energy = 1.0 + out.quality.imbalance;
    Ok(measured(&model, &out, vec![energy, left]))
}
