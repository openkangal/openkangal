// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar that hangs from its upper end and carries only its own weight.
//!
//! Sliders on the upper face and on two long faces leave the contraction
//! free. The stress falls evenly from `rho g L` at the top to nothing, and
//! the end sinks by `rho g L² / (2 E)`. That is the theory of a slender bar:
//! in three dimensions the cross sections bend by `nu rho g (y² + z²) / 2E`,
//! which the slider hinders at the top, so the finest mesh stays about
//! `nu (side / L)²` away from it. Only the reaction is exact.

use super::with_steel;
use crate::engine::{Case, DENSITY, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

const LENGTH: f64 = 1000.0;
const SIDE: f64 = 100.0;
const GRAVITY: f64 = 9810.0;

pub fn problem() -> Problem {
    let stress = DENSITY * GRAVITY * LENGTH;
    let weight = stress * SIDE * SIDE;
    Problem {
        id: "hanging-bar",
        title: "Bar under its own weight",
        physics: Physics::Static,
        about: "A bar hanging from a slider on its upper end.",
        source: Source::ClosedForm("slender bar in uniaxial tension"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("gravity", GRAVITY, "mm/s²"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory("stress at the top", "MPa", stress, 0.01),
            Check::theory(
                "sinking of the end",
                "mm",
                stress * LENGTH / (2.0 * YOUNG),
                1e-3,
            ),
            Check::exact("reaction", "N", weight, 1e-6),
        ],
        status: Status::Solved(Method {
            sizes: &[80.0, 50.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // The bar lies along X; its left end is the upper one.
    let part = Part::extruded(&rectangle(LENGTH, SIDE), SIDE)?;
    let (r, f) = Case::new(&part, size)
        .slide(&[part.side(3)?, part.side(0)?, part.start()?])
        .weight(DVec3::X * GRAVITY)
        .solve()?;
    let u = &f.displacement;
    Ok(f.run(vec![
        mean(&f, "the top", |p| near(p.x, 0.0), |i| f.stress[i][0])?,
        mean(&f, "the lower end", |p| near(p.x, LENGTH), |i| u[i].x)?,
        -r.reaction.x,
    ]))
}
