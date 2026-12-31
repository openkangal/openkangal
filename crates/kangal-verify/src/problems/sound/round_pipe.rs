// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonances of the air in a round pipe closed at both ends. Along it
//! `f = n c / (2 l)`; across it the first is at `1.841184 c / (2 pi r)`, the
//! first zero of the slope of Bessel's function of order one.

use crate::engine::mesh;
use crate::geometry::{circle, Part};
use crate::sound::{run_of, space, with_air, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::hand::{pipe_resonance, Ends};
use std::f64::consts::TAU;

const LENGTH: f64 = 300.0;
const RADIUS: f64 = 50.0;

pub fn problem() -> Problem {
    let along = pipe_resonance(LENGTH, SPEED, Ends::Alike, 1);
    let across = 1.841_183_781 * SPEED / (TAU * RADIUS);
    Problem {
        id: "round-pipe-resonances",
        title: "Resonances of the air in a round pipe",
        physics: Physics::Sound,
        about: "The air in a round pipe closed at both ends.",
        source: Source::ClosedForm("standing waves in a cylinder"),
        inputs: with_air(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("radius", RADIUS, "mm"),
        ]),
        checks: vec![
            Check::exact("first resonance along", "Hz", along, 0.003),
            // The fourth of all: three come before it along the pipe.
            Check::exact("first resonance across", "Hz", across, 0.005),
        ],
        status: Status::Solved(Method {
            // The wall has some twenty sides at each of these sizes: a coarse
            // skin is made finer until it holds the volume. So 40 and 25 are
            // nearly the same mesh; only 15 is finer than both all through.
            sizes: &[40.0, 25.0, 15.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&[circle(0.0, 0.0, RADIUS)], LENGTH)?;
    let mesh = mesh(&part, size)?;
    let found = kangal_sound::resonances(&space(&mesh)?, &[], 4, &|| false)?;
    let values = vec![found[0].frequency, found[3].frequency];
    Ok(run_of(&mesh, values))
}
