// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turbulent flow over a step: a stream that leaves a sharp edge.
//!
//! The channel of Driver and Seegmiller (1985): it widens from 8 to 9 heights of the
//! step, at a Reynolds number of 36,000 by that height, with a boundary layer 1.5
//! heights thick before the step. They measured that the flow lies on the floor again
//! after 6.26 heights. The same two equations of turbulence solved by other programs
//! on fine cells give 6.50 (NASA Turbulence Modeling Resource, "2D Backward Facing
//! Step", SST); the solver is judged by that, since the rest is the model.

use super::backward_step::turns_forward;
use crate::flow::{
    boxed, fluid, outlet, profile, reynolds, run, steady, still, HIGH_X, HIGH_Y, LOW_X, LOW_Y,
};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Block, Case, Fineness, Turbulence};

const REYNOLDS: f64 = 36_000.0;
/// Where the flow enters, in heights of the step before it: far enough for the
/// turbulence near the floor to become its own.
const BEFORE: f64 = 14.0;
/// Thickness of the boundary layer there; it grows to 1.5 on the way.
const LAYER: f64 = 1.3;

pub fn problem() -> Problem {
    Problem {
        id: "turbulent-step",
        title: "Turbulent flow over a step",
        physics: Physics::Flow,
        about: "A channel 8 m high that widens to 9 m at a step, with 1 m/s in its middle.",
        source: Source::Benchmark("Driver and Seegmiller; NASA Turbulence Modeling Resource"),
        inputs: vec![
            Input::new("height of the step", 1000.0, "mm"),
            reynolds(REYNOLDS),
        ],
        checks: vec![Check::theory("length of the eddy", "mm", 6500.0, 0.06)],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5, 31.25],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: at the walls and behind the step. Cells are twice as large elsewhere.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let base = 2.0 * size / 1000.0;
    let far = 1e3;
    let step = Block {
        low: DVec3::splat(-far),
        high: DVec3::new(0.0, 1.0, far),
        face: 1,
    };
    let behind = (DVec3::new(-1.0, 0.0, -far), DVec3::new(10.0, 2.5, far), 1);
    let fine = Fineness {
        at_walls: 1,
        finer: vec![behind],
        keep: [false, false, true],
        ..Fineness::even(base)
    };
    let room = (DVec3::new(-BEFORE, 0.0, 0.0), DVec3::new(30.0, 9.0, base));
    let mesh = boxed(&step, room, [false, false, true], &fine)?;
    let mut case = Case::new(fluid(1.0 / REYNOLDS, 1.0))
        .with(LOW_X, profile(|p| DVec3::X * entering(p.y)))
        .with(HIGH_X, outlet())
        .with(LOW_Y, still())
        .with(HIGH_Y, still());
    case.turbulence = Turbulence::Sst;
    let flow = steady(&mesh, &case)?;
    let length =
        turns_forward(&flow).ok_or(VerifyError::NothingToMeasure("the end of the eddy"))?;
    Ok(run(&mesh, vec![1000.0 * length]))
}

/// Speed of the entering flow: the usual seventh root in the layers at both walls.
fn entering(y: f64) -> f64 {
    let from_wall = (y - 1.0).min(9.0 - y).max(0.0);
    (from_wall / LAYER).min(1.0).powf(1.0 / 7.0)
}
