// SPDX-License-Identifier: AGPL-3.0-or-later
//! A channel that widens at a step to twice its height.
//!
//! Behind the step the flow turns back and lies on the floor again after a
//! length that depends on the Reynolds number alone. With the mean speed and
//! twice the height of the channel before the step, Erturk (*Computers &
//! Fluids* 37, 2008) computes 4.982 step heights at 200; Armaly and others
//! (1983) measured the same within their scatter.

use crate::flow::{
    boxed, fluid, outlet, profile, reynolds, run, steady, still, HIGH_X, HIGH_Y, LOW_X, LOW_Y,
};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Block, Case, Fineness, Flow};

pub fn problem() -> Problem {
    Problem {
        id: "backward-step",
        title: "Flow over a step",
        physics: Physics::Flow,
        about: "A channel 1 m high that widens to 2 m at a step, with a developed flow of 1 m/s before it.",
        source: Source::Benchmark("Erturk 2008"),
        inputs: vec![Input::new("height of the step", 1000.0, "mm"), reynolds(200.0)],
        checks: vec![Check::theory("length of the eddy", "mm", 4982.0, 0.02)],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let far = 1e3;
    let step = Block {
        low: DVec3::splat(-far),
        high: DVec3::new(0.0, 1.0, far),
        face: 1,
    };
    let fine = Fineness::even(h);
    let room = (DVec3::new(-3.0, 0.0, 0.0), DVec3::new(20.0, 2.0, h));
    let mesh = boxed(&step, room, [false, false, true], &fine)?;
    let case = Case::new(fluid(0.01, 1.0))
        .with(
            LOW_X,
            profile(|p| DVec3::X * (6.0 * (p.y - 1.0) * (2.0 - p.y))),
        )
        .with(HIGH_X, outlet())
        .with(LOW_Y, still())
        .with(HIGH_Y, still());
    let flow = steady(&mesh, &case)?;
    let length =
        turns_forward(&flow).ok_or(VerifyError::NothingToMeasure("the end of the eddy"))?;
    Ok(run(&mesh, vec![1000.0 * length]))
}

/// Where the friction on the floor changes from backward to forward.
pub(super) fn turns_forward(flow: &Flow) -> Option<f64> {
    let mut floor: Vec<(f64, f64)> = (flow.walls.iter())
        .filter(|w| w.place == LOW_Y)
        .map(|w| (w.centre.x, w.shear.x))
        .collect();
    floor.sort_by(|a, b| a.0.total_cmp(&b.0));
    (floor.windows(2).filter(|p| p[0].1 < 0.0 && p[1].1 >= 0.0))
        .map(|p| p[0].0 - p[0].1 * (p[1].0 - p[0].0) / (p[1].1 - p[0].1))
        .next_back()
}
