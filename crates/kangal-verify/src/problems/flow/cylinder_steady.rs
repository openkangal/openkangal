// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round rod in a channel, a little off its middle, at Reynolds number 20.
//!
//! The benchmark 2D-1 of Schäfer and Turek (1996). The values are those of
//! later computations with spectral methods (Nabh 1998), good to all digits
//! given: drag 5.579535, difference of pressure from front to back 0.117520.

use crate::flow::{
    boxed, fluid, outlet, profile, reynolds, run, steady, still, HIGH_X, HIGH_Y, LOW_X, LOW_Y,
};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Case, Fineness, Mesh, Place, Rod};

const HEIGHT: f64 = 0.41;
const RADIUS: f64 = 0.05;
pub(super) const ROD: Place = Place::Wall(1);

pub fn problem() -> Problem {
    Problem {
        id: "cylinder-steady",
        title: "Rod across a steady stream",
        physics: Physics::Flow,
        about: "A rod of 0.1 m in a channel of 0.41 m, 0.2 m above its floor, with a developed flow of 0.2 m/s.",
        source: Source::Benchmark("Schäfer and Turek, 2D-1"),
        inputs: vec![Input::new("diameter", 100.0, "mm"), reynolds(20.0)],
        checks: vec![
            Check::exact("drag number", "", 5.579_535, 0.02),
            Check::exact("pressure front to back", "Pa", 0.117_520, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[10.25, 5.125, 2.5625],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: at the rod. Cells are twice as large around it and four times
/// farther away.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let (mesh, depth) = channel(size / 1000.0)?;
    let flow = steady(&mesh, &case(0.3))?;
    let force = flow.force(|p| p == ROD, DVec3::ZERO).total() / depth;
    let end = |x: f64| {
        let at = |w: &&kangal_flow::WallValue| (w.centre.x - x).abs() + (w.centre.y - 0.2).abs();
        (flow.walls.iter().filter(|w| w.place == ROD))
            .min_by(|a, b| at(a).total_cmp(&at(b)))
            .map_or(f64::NAN, |w| w.pressure)
    };
    let drag = force.x / (0.5 * 0.2 * 0.2 * 2.0 * RADIUS);
    Ok(run(&mesh, vec![drag, end(0.15) - end(0.25)]))
}

/// The cells with this size at the rod, and how thick their one layer is.
pub(super) fn channel(h: f64) -> Result<(Mesh, f64), VerifyError> {
    let rod = Rod {
        through: DVec3::new(0.2, 0.2, 0.0),
        along: DVec3::Z,
        radius: RADIUS,
        face: 1,
    };
    let depth = 4.0 * h;
    let fine = Fineness {
        at_walls: 2,
        finer: vec![(DVec3::new(0.0, 0.0, -1.0), DVec3::new(0.6, HEIGHT, 1.0), 1)],
        keep: [false, false, true],
        ..Fineness::even(depth)
    };
    let room = (DVec3::ZERO, DVec3::new(2.2, HEIGHT, depth));
    Ok((boxed(&rod, room, [false, false, true], &fine)?, depth))
}

/// With this speed in the middle of the channel.
pub(super) fn case(top: f64) -> Case {
    let parabola =
        move |p: DVec3| DVec3::X * (4.0 * top * p.y * (HEIGHT - p.y) / (HEIGHT * HEIGHT));
    Case::new(fluid(1e-3, 1.0))
        .with(LOW_X, profile(parabola))
        .with(HIGH_X, outlet())
        .with(LOW_Y, still())
        .with(HIGH_Y, still())
}
