// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laminar flow in a round pipe, driven by an even fall of pressure `G`.
//!
//! Hagen and Poiseuille: mean speed `G R² / (8 mu)`, friction at the wall
//! `G R / 2`. The pipe lies askew to the lines of the cells, so every cell at
//! the wall is cut differently. The bore is an exact cylinder.

use crate::flow::{boxed, fluid, mean_speed, reynolds, run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Bore, Case, Fineness, Rod};

const RADIUS: f64 = 0.5;
const VISCOSITY: f64 = 0.01;

pub fn problem() -> Problem {
    Problem {
        id: "pipe-laminar",
        title: "Laminar flow in a round pipe",
        physics: Physics::Flow,
        about: "A slice of an endless pipe of 1 m bore, driven by an even fall of pressure that gives a mean speed of 1 m/s.",
        source: Source::ClosedForm("Hagen and Poiseuille"),
        inputs: vec![Input::new("bore", 1000.0, "mm"), reynolds(100.0)],
        checks: vec![Check::exact("mean speed", "m/s", 1.0, 0.02)],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5, 31.25],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let bore = Bore(Rod {
        through: DVec3::new(0.0, 0.013, 0.008),
        along: DVec3::X,
        radius: RADIUS,
        face: 1,
    });
    let half = DVec3::new(0.5 * h, 0.625, 0.625);
    let fine = Fineness::even(h);
    let mesh = boxed(&bore, (-half, half), [true, false, false], &fine)?;
    let mut case = Case::new(fluid(VISCOSITY, 1.0));
    case.drive = DVec3::X * (8.0 * VISCOSITY / (RADIUS * RADIUS));
    let flow = steady(&mesh, &case)?;
    Ok(run(&mesh, vec![mean_speed(&mesh, &flow)]))
}
