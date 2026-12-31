// SPDX-License-Identifier: AGPL-3.0-or-later
//! Air between a warm and a cold upright wall, moved by its own lightness.
//!
//! De Vahl Davis (*Int. J. Numerical Methods in Fluids* 3, 1983): the mean
//! heat number of the square room at Rayleigh number 1e5 and Prandtl number
//! 0.71 is 4.519 (4.522 by later spectral computations).

use crate::flow::{boxed, fluid, run, steady, still, warm, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Case, Fineness, Heat, NoWalls};

const RAYLEIGH: f64 = 1e5;
const PRANDTL: f64 = 0.71;

pub fn problem() -> Problem {
    Problem {
        id: "warm-cavity",
        title: "Air rising at a warm wall",
        physics: Physics::Flow,
        about:
            "A square room with one warm and one cold upright wall, floor and ceiling insulated.",
        source: Source::Benchmark("de Vahl Davis 1983"),
        inputs: vec![
            Input::new("Rayleigh number", RAYLEIGH, ""),
            Input::new("Prandtl number", PRANDTL, ""),
        ],
        checks: vec![Check::exact("mean heat number", "", 4.522, 0.02)],
        status: Status::Solved(Method {
            sizes: &[50.0, 25.0, 12.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let far = DVec3::new(1.0, 1.0, h);
    let fine = Fineness::even(h);
    let mesh = boxed(&NoWalls, (DVec3::ZERO, far), [false, false, true], &fine)?;
    // Gravity, expansion and the difference of temperature are one.
    let fluid = fluid((PRANDTL / RAYLEIGH).sqrt(), PRANDTL);
    let mut case = Case::new(fluid)
        .with(LOW_X, warm(1.0))
        .with(HIGH_X, warm(0.0))
        .with(LOW_Y, still())
        .with(HIGH_Y, still());
    case.heat = Heat::Rising {
        gravity: -DVec3::Y,
        at: 0.5,
    };
    let flow = steady(&mesh, &case)?;
    let heat = flow.wall_heat(|p| p == LOW_X) / h;
    Ok(run(&mesh, vec![heat / fluid.conductivity]))
}
