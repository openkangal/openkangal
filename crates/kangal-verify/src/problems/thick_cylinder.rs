// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick cylinder under inner pressure, held along its axis (plane strain).
//!
//! Lamé, with `k = p a² / (b² - a²)`: hoop stress `k (1 + b² / r²)`, radial
//! stress `k (1 - b² / r²)`, axial stress `2 nu k` everywhere, and the radius
//! grows by `(1 + nu) k / E ((1 - 2 nu) r + b² / r)`.
//! A quarter with sliders on the planes of symmetry and on both ends.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::sample::{hoop, mean, near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 10.0;
const OUTER: f64 = 20.0;
const LENGTH: f64 = 8.0;
const PRESSURE: f64 = 50.0;

pub fn problem() -> Problem {
    let k = PRESSURE * INNER.powi(2) / (OUTER.powi(2) - INNER.powi(2));
    let growth =
        |r: f64| (1.0 + POISSON) * k / YOUNG * ((1.0 - 2.0 * POISSON) * r + OUTER.powi(2) / r);
    Problem {
        id: "thick-cylinder",
        title: "Thick cylinder under pressure",
        physics: Physics::Static,
        about: "A quarter of a tube with pressure in the bore; sliders on the planes of symmetry and on both ends.",
        source: Source::ClosedForm("Lamé (plane strain)"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
        ]),
        checks: vec![
            Check::exact("growth of the bore radius", "mm", growth(INNER), 0.005),
            Check::exact("growth of the outer radius", "mm", growth(OUTER), 0.005),
            Check::exact(
                "hoop stress in the bore",
                "MPa",
                k * (1.0 + (OUTER / INNER).powi(2)),
                0.05,
            ),
            Check::exact("hoop stress outside", "MPa", 2.0 * k, 0.05),
            Check::exact("axial stress outside", "MPa", 2.0 * POISSON * k, 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.0, 1.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), LENGTH)?;
    let (_, f) = Case::new(&part, size)
        .slide(&[part.side(0)?, part.side(2)?, part.start()?, part.end()?])
        .pressure(part.side(3)?, PRESSURE)
        .solve()?;
    let bore =
        |value: &dyn Fn(usize) -> f64| mean(&f, "the bore", |p| near(radius(p), INNER), value);
    let outside =
        |value: &dyn Fn(usize) -> f64| mean(&f, "the outside", |p| near(radius(p), OUTER), value);
    // The displacement across the axis is along the radius.
    let growth = |i: usize| {
        let (u, p) = (f.displacement[i], f.nodes[i]);
        (u.x * p.x + u.y * p.y) / radius(p)
    };
    let hoop_at = |i: usize| hoop(&f.stress[i], f.nodes[i]);
    Ok(f.run(vec![
        bore(&growth)?,
        outside(&growth)?,
        bore(&hoop_at)?,
        outside(&hoop_at)?,
        outside(&|i| f.stress[i][2])?,
    ]))
}
