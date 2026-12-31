// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cantilever with a force across its free end.
//!
//! Deflection after Timoshenko, `F L³ / (3 E I) + F L / (k G A)` with
//! `k = 5/6` for a rectangle. Beam theory lets the clamped section contract;
//! the solid's clamp does not, which makes it stiffer by a part of about
//! `(h / L)²`, so the deflection is judged as a theory.
//!
//! The bending stress away from the ends, `F (L - x) c / I`, is exact also
//! for the solid (Saint-Venant's flexure). It is read over the middle of the
//! top and referred to half the length.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

const LENGTH: f64 = 100.0;
const SIDE: f64 = 10.0;
const FORCE: f64 = 1000.0;

pub fn problem() -> Problem {
    let area = SIDE * SIDE;
    let inertia = SIDE.powi(4) / 12.0;
    let shear = YOUNG / (2.0 * (1.0 + POISSON));
    let deflection = FORCE * LENGTH.powi(3) / (3.0 * YOUNG * inertia)
        + FORCE * LENGTH / (5.0 / 6.0 * shear * area);
    let stress = FORCE * (LENGTH / 2.0) * (SIDE / 2.0) / inertia;
    Problem {
        id: "cantilever-force",
        title: "Cantilever with an end force",
        physics: Physics::Static,
        about: "A square bar clamped at one end, a force across it spread over the other end.",
        source: Source::ClosedForm("Timoshenko beam; bending stress of Saint-Venant's flexure"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![
            Check::theory("deflection of the end", "mm", -deflection, 0.015),
            Check::exact("bending stress at half length", "MPa", stress, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, SIDE), SIDE)?;
    let (_, f) = Case::new(&part, size)
        .clamp(&[part.side(3)?])
        .force(part.side(1)?, -DVec3::Y * FORCE)
        .solve()?;
    let middle = |p: DVec3| near(p.y, SIDE) && (p.x - LENGTH / 2.0).abs() <= 0.15 * LENGTH;
    Ok(f.run(vec![
        mean(
            &f,
            "the loaded end",
            |p| near(p.x, LENGTH),
            |i| f.displacement[i].y,
        )?,
        mean(&f, "the middle of the top", middle, |i| {
            f.stress[i][0] * (LENGTH / 2.0) / (LENGTH - f.nodes[i].x)
        })?,
    ]))
}
