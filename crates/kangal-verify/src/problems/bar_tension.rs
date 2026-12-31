// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar in tension.
//!
//! Held by sliders on three faces that meet in a corner, so nothing hinders
//! the contraction: stress `F / A` everywhere, elongation `F L / (E A)`,
//! contraction `nu F b / (E A)`, energy half the force times the elongation.
//! The displacements are linear, so every mesh must give them to rounding.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

const LENGTH: f64 = 60.0;
const WIDTH: f64 = 12.0;
const HEIGHT: f64 = 8.0;
const FORCE: f64 = 9600.0;

/// Only rounding is allowed.
const EXACT: f64 = 1e-6;

pub fn problem() -> Problem {
    let stress = FORCE / (WIDTH * HEIGHT);
    let elongation = stress / YOUNG * LENGTH;
    Problem {
        id: "bar-tension",
        title: "Bar in tension",
        physics: Physics::Static,
        about: "A bar pulled at one end by a force spread over the end face; sliders on the other end and on two long faces.",
        source: Source::ClosedForm("uniform uniaxial stress"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![
            Check::exact("elongation", "mm", elongation, EXACT),
            Check::exact("change of width", "mm", -POISSON * stress / YOUNG * WIDTH, EXACT),
            Check::exact("largest von Mises stress", "MPa", stress, EXACT),
            Check::exact("strain energy", "N mm", 0.5 * FORCE * elongation, EXACT),
            Check::exact("reaction along the bar", "N", -FORCE, EXACT),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0, 3.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, WIDTH), HEIGHT)?;
    let (r, f) = Case::new(&part, size)
        .slide(&[part.side(3)?, part.side(0)?, part.start()?])
        .force(part.side(1)?, DVec3::X * FORCE)
        .solve()?;
    let u = &f.displacement;
    Ok(f.run(vec![
        mean(&f, "the pulled end", |p| near(p.x, LENGTH), |i| u[i].x)?,
        mean(&f, "the free side", |p| near(p.y, WIDTH), |i| u[i].y)?,
        r.max_von_mises.value,
        r.energy,
        r.reaction.x,
    ]))
}
