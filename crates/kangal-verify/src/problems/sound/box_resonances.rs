// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonances of the air in a box with rigid walls:
//! `f = c/2 sqrt((l/a)² + (m/b)² + (n/d)²)`.

use crate::engine::mesh;
use crate::geometry::{rectangle, Part};
use crate::sound::{run_of, space, with_air, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::hand;

const SIDES: [f64; 3] = [500.0, 400.0, 300.0];

pub fn problem() -> Problem {
    let known = hand::box_resonances(SIDES, SPEED, 4);
    Problem {
        id: "box-resonances",
        title: "Resonances of the air in a box",
        physics: Physics::Sound,
        about: "The air in a closed box with rigid walls.",
        source: Source::ClosedForm("standing waves in a box"),
        inputs: with_air(vec![
            Input::new("length", SIDES[0], "mm"),
            Input::new("width", SIDES[1], "mm"),
            Input::new("height", SIDES[2], "mm"),
        ]),
        checks: vec![
            Check::exact("first resonance", "Hz", known[0], 0.002),
            Check::exact("fourth resonance", "Hz", known[3], 0.002),
        ],
        status: Status::Solved(Method {
            sizes: &[120.0, 80.0, 50.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(SIDES[0], SIDES[1]), SIDES[2])?;
    let mesh = mesh(&part, size)?;
    let found = kangal_sound::resonances(&space(&mesh)?, &[], 4, &|| false)?;
    let values = vec![found[0].frequency, found[3].frequency];
    Ok(run_of(&mesh, values))
}
