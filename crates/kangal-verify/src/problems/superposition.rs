// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two load cases add up.
//!
//! The model is linear: on one mesh, the solution of both loads together is
//! the sum of the two solutions. A gusset plate held in two bolt holes takes
//! a force in its bore and a pressure on one flat side; the largest
//! difference at any node, over the largest value, must be rounding.

use super::with_steel;
use crate::engine::{Case, Fields};
use crate::geometry::{circle, polygon, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

const THICKNESS: f64 = 10.0;
const FORCE: DVec3 = DVec3::new(500.0, -2000.0, 0.0);
const PRESSURE: f64 = 0.5;

pub fn problem() -> Problem {
    Problem {
        id: "superposition",
        title: "Two load cases add up",
        physics: Physics::Static,
        about: "A gusset plate 80 by 60 with a sloping side, clamped in two holes; a force in its bore, a pressure on one flat side, and both together on the same mesh.",
        source: Source::ClosedForm("linearity"),
        inputs: with_steel(vec![
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("force along x", FORCE.x, "N"),
            Input::new("force along y", FORCE.y, "N"),
            Input::new("pressure", PRESSURE, "MPa"),
        ]),
        checks: vec![
            Check::zero("displacement off the sum", 1e-8),
            Check::zero("stress off the sum", 1e-8),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0],
            judged_from: 0,
            solve,
        }),
    }
}

/// The plate; curves 5 and 6 are the bolt holes, 7 is the bore.
pub(super) fn gusset() -> Result<Part, VerifyError> {
    let mut profile = polygon(&[
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 15.0],
        [30.0, 60.0],
        [0.0, 60.0],
    ]);
    profile.extend([
        circle(12.0, 13.0, 5.0),
        circle(12.0, 47.0, 5.0),
        circle(60.0, 13.0, 6.0),
    ]);
    Part::extruded(&profile, THICKNESS)
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = gusset()?;
    let (holes, bore) = ([part.side(5)?, part.side(6)?], part.side(7)?);
    let flat = part.end()?;
    let held = || Case::new(&part, size).clamp(&holes);
    let first = held().force(bore, FORCE);
    let second = held().pressure(flat, PRESSURE);
    let both = held().force(bore, FORCE).pressure(flat, PRESSURE);
    let mesh = both.mesh()?;
    let (_, a) = first.solve_on(&mesh)?;
    let (_, b) = second.solve_on(&mesh)?;
    let (_, sum) = both.solve_on(&mesh)?;
    let flat_u =
        |f: &Fields| -> Vec<f64> { f.displacement.iter().flat_map(|u| u.to_array()).collect() };
    let flat_s = |f: &Fields| -> Vec<f64> { f.stress.iter().flatten().copied().collect() };
    Ok(sum.run(vec![
        off_the_sum(&flat_u(&a), &flat_u(&b), &flat_u(&sum)),
        off_the_sum(&flat_s(&a), &flat_s(&b), &flat_s(&sum)),
    ]))
}

/// The largest of `|a + b - sum|` over the largest of `|sum|`.
fn off_the_sum(a: &[f64], b: &[f64], sum: &[f64]) -> f64 {
    let largest = sum.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let off = (a.iter().zip(b).zip(sum)).fold(0.0f64, |m, ((a, b), s)| m.max((a + b - s).abs()));
    off / largest
}
