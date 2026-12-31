// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cantilever bent by a moment, made by a pair of pressures.
//!
//! The bar ends in a wider head. A pressure pushes on the back of the head
//! above the bar and an equal one pulls below it: no net force, the moment
//! `M = p A d` (`A` each face, `d` the distance of their middles). Away
//! from the clamp and the head the bar is in pure bending, exact also for
//! the solid: stress `M c / I`, curvature `M / (E I)`, and across the bar
//!
//! `u_y = -k/2 (x² + nu (y² - z²))` and a rigid motion,
//!
//! with `y`, `z` from the axis (check: the strains are `k y`, `-nu k y`,
//! `-nu k y` and no shear). The curvature is the least-squares fit of that
//! field to all nodes of the middle half.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::fit::least_squares;
use crate::geometry::{polygon, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

/// Up to the head.
const LENGTH: f64 = 100.0;
const SIDE: f64 = 10.0;
/// How far the head stands out above and below, and its thickness.
const HEAD: f64 = 10.0;
const PRESSURE: f64 = 10.0;

pub fn problem() -> Problem {
    let inertia = SIDE.powi(4) / 12.0;
    let moment = PRESSURE * HEAD * SIDE * (SIDE + HEAD);
    Problem {
        id: "cantilever-end-moment",
        title: "Cantilever with an end moment",
        physics: Physics::Static,
        about: "A square bar clamped at one end, with a wider head at the other; equal pressures push on the back of the head above the bar and pull below it.",
        source: Source::ClosedForm("pure bending of a prismatic bar"),
        inputs: with_steel(vec![
            Input::new("length up to the head", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("overhang and thickness of the head", HEAD, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
            Input::new("moment it makes", moment, "N mm"),
        ]),
        checks: vec![
            Check::exact("curvature", "1/mm", moment / (YOUNG * inertia), 0.005),
            Check::exact("bending stress", "MPa", moment * (SIDE / 2.0) / inertia, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let end = LENGTH + HEAD;
    let profile = polygon(&[
        [0.0, 0.0],
        [LENGTH, 0.0],
        [LENGTH, -HEAD],
        [end, -HEAD],
        [end, SIDE + HEAD],
        [LENGTH, SIDE + HEAD],
        [LENGTH, SIDE],
        [0.0, SIDE],
    ]);
    let part = Part::extruded(&profile, SIDE)?;
    let (_, f) = Case::new(&part, size)
        .clamp(&[part.side(7)?])
        .pressure(part.side(5)?, PRESSURE)
        .pressure(part.side(1)?, -PRESSURE)
        .solve()?;
    let middle = |p: DVec3| (p.x - LENGTH / 2.0).abs() <= LENGTH / 4.0;
    let rows: Vec<([f64; 4], f64)> = (f.nodes.iter().zip(&f.displacement))
        .filter(|(p, _)| middle(**p))
        .map(|(p, u)| {
            let (x, y, z) = (p.x - LENGTH / 2.0, p.y - SIDE / 2.0, p.z - SIDE / 2.0);
            ([1.0, x, z, x * x + POISSON * (y * y - z * z)], u.y)
        })
        .collect();
    let bent = least_squares(&rows).ok_or(VerifyError::NothingToMeasure("the middle half"))?;
    Ok(f.run(vec![
        -2.0 * bent[3],
        mean(
            &f,
            "the middle of the top",
            |p| middle(p) && near(p.y, SIDE),
            |i| f.stress[i][0],
        )?,
    ]))
}
