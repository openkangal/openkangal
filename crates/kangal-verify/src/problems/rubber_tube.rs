// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thick cylinder under inner pressure once more, of a material that hardly
//! changes its volume, as rubber (R. H. MacNeal, R. L. Harder, Finite Elements
//! in Analysis and Design 1 (1985), problem of the thick-walled cylinder).
//!
//! Lamé as in `thick_cylinder.rs`. With Poisson's ratio near a half an element
//! that keeps its own volume at every point is far too stiff, and its mean
//! stress wrong by factors.

use crate::engine::Case;
use crate::geometry::{ring_sector, Part};
use crate::sample::{hoop, mean, near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 10.0;
const OUTER: f64 = 20.0;
const LENGTH: f64 = 8.0;
const PRESSURE: f64 = 0.1;
const YOUNG: f64 = 6.0;
const POISSON: f64 = 0.4999;

pub fn problem() -> Problem {
    let k = PRESSURE * INNER.powi(2) / (OUTER.powi(2) - INNER.powi(2));
    let growth =
        (1.0 + POISSON) * k / YOUNG * ((1.0 - 2.0 * POISSON) * INNER + OUTER.powi(2) / INNER);
    Problem {
        id: "rubber-tube",
        title: "Rubber tube under pressure",
        physics: Physics::Static,
        about: "A quarter of a tube of a material that hardly changes its volume, with pressure in the bore; sliders on the planes of symmetry and on both ends.",
        source: Source::ClosedForm("Lamé (plane strain)"),
        inputs: vec![
            Input::new("Young's modulus", YOUNG, "MPa"),
            Input::new("Poisson's ratio", POISSON, ""),
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
        ],
        checks: vec![
            Check::exact("growth of the bore radius", "mm", growth, 0.01),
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
        .material(YOUNG, POISSON)
        .slide(&[part.side(0)?, part.side(2)?, part.start()?, part.end()?])
        .pressure(part.side(3)?, PRESSURE)
        .solve()?;
    let bore =
        |value: &dyn Fn(usize) -> f64| mean(&f, "the bore", |p| near(radius(p), INNER), value);
    let outside =
        |value: &dyn Fn(usize) -> f64| mean(&f, "the outside", |p| near(radius(p), OUTER), value);
    let growth = |i: usize| {
        let (u, p) = (f.displacement[i], f.nodes[i]);
        (u.x * p.x + u.y * p.y) / radius(p)
    };
    let hoop_at = |i: usize| hoop(&f.stress[i], f.nodes[i]);
    Ok(f.run(vec![
        bore(&growth)?,
        bore(&hoop_at)?,
        outside(&hoop_at)?,
        outside(&|i| f.stress[i][2])?,
    ]))
}
