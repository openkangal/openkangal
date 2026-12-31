// SPDX-License-Identifier: AGPL-3.0-or-later
//! The buckling of a slender column, `pi² E I / (4 L²)` for one end clamped
//! and the other free. The shear of the solid takes 0.2 % off.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::YOUNG;
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::Load;
use kangal_analysis::{Action, Hold};
use std::f64::consts::PI;

const LENGTH: f64 = 200.0;
const SIDE: f64 = 10.0;

pub fn problem() -> Problem {
    let load = PI * PI * YOUNG * SIDE.powi(4) / 12.0 / (4.0 * LENGTH * LENGTH);
    Problem {
        id: "euler-column",
        title: "Buckling of a column",
        physics: Physics::Buckling,
        about: "A slender square bar clamped at one end, pressed along its axis at the free one.",
        source: Source::ClosedForm("Euler's column"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
        ]),
        checks: vec![Check::theory("critical force", "N", load, 0.01)],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let bar = Part::slab(&rectangle(SIDE, SIDE), 0.0, LENGTH)?;
    let mut a = Assembly::default();
    a.body("Column", &bar, STEEL, size);
    a.hold(Hold::Clamp, vec![on(0, bar.start()?)]);
    let force = 1000.0;
    let load = Load::Faces {
        action: Action::Force(-DVec3::Z * force),
        faces: vec![on(0, bar.end()?)],
    };
    let r = a.buckling(vec![load], 1)?;
    let first = r
        .first()
        .ok_or(VerifyError::NothingToMeasure("the buckled column"))?;
    Ok(Run {
        elements: r.shape.elements,
        nodes: r.shape.nodes.len(),
        values: vec![first * force],
    })
}
