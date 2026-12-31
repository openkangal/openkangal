// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat from the walls of a channel into the flow, far behind the inlet.
//!
//! There the film coefficient, counted from the mean temperature of what
//! flows, no longer changes: over twice the height it gives the numbers 7.541
//! for walls of one temperature and 8.235 for an even flow of heat (Shah and
//! London 1978).

use crate::flow::{fluid, outlet, profile, reynolds, run, steady, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, Case, Condition, Heat, Mesh, Wall, WallHeat};

const VISCOSITY: f64 = 0.02;

pub fn problem() -> Problem {
    Problem {
        id: "warm-channel",
        title: "Channel with warm walls",
        physics: Physics::Flow,
        about: "A channel 1 m high and 10 m long with a developed flow of 1 m/s; the heat numbers near its end, with walls of 1 °C and with 1 W/m² from each wall.",
        source: Source::ClosedForm("Shah and London"),
        inputs: vec![reynolds(100.0)],
        checks: vec![
            Check::exact("heat number, walls of one temperature", "", 7.5407, 0.01),
            Check::exact("heat number, even flow of heat", "", 8.2353, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[100.0, 50.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: across the channel. Along it the cells grow from the inlet on.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let rows = (1000.0 / size).round() as usize;
    let mesh = blocks([6 * rows, rows, 1], [false, false, true], |p| {
        DVec3::new(10.0 * p.x * p.x, p.y, 0.1 * p.z)
    });
    let values = [WallHeat::Temperature(1.0), WallHeat::Flux(1.0)]
        .into_iter()
        .map(|heat| heat_number(&mesh, rows, heat))
        .collect::<Result<_, _>>()?;
    Ok(run(&mesh, values))
}

fn heat_number(mesh: &Mesh, rows: usize, heat: WallHeat) -> Result<f64, VerifyError> {
    let wall = Condition::Wall(Wall {
        heat,
        ..Wall::default()
    });
    let mut case = Case::new(fluid(VISCOSITY, 1.0))
        .with(LOW_X, profile(|p| DVec3::X * (6.0 * p.y * (1.0 - p.y))))
        .with(HIGH_X, outlet())
        .with(LOW_Y, wall.clone())
        .with(HIGH_Y, wall);
    case.heat = Heat::Carried;
    let flow = steady(mesh, &case)?;
    // A column of cells near the outlet, not the last one.
    let column = 6 * rows - 3;
    let cells = || (0..rows).map(|j| column + 6 * rows * j);
    let passes: f64 = cells().map(|c| flow.velocity[c].x).sum();
    let carried: f64 = cells()
        .map(|c| flow.velocity[c].x * flow.temperature[c])
        .sum();
    let wall = (flow.walls.iter())
        .find(|w| w.cell as usize == column)
        .ok_or(VerifyError::NothingToMeasure("the end of the wall"))?;
    let film = wall.heat / (wall.temperature - carried / passes);
    Ok(film * 2.0 / VISCOSITY)
}
