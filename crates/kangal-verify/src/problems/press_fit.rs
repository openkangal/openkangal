// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bush pressed into a ring of the same length.
//!
//! Lamé, both ends free (plane stress): the pressure `p` makes the bush
//! smaller by `p b / E ((b² + a²) / (b² - a²) - nu)` and the ring wider by
//! `p b / E ((c² + b²) / (c² - b²) + nu)`; together the difference `d` of the
//! radii. The hoop stress in the bore of the ring is
//! `p (c² + b²) / (c² - b²)`, at the bore of the bush `-2 p b² / (b² - a²)`.
//! A quarter with sliders on the planes of symmetry; the parts are drawn with
//! their difference.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::sample::{hoop, mean, near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::{FaceJoint, StartGap};
use kangal_analysis::Hold;
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 10.0;
const MIDDLE: f64 = 20.0;
const OUTER: f64 = 32.0;
const LENGTH: f64 = 6.0;
const OVERLAP: f64 = 0.02;

/// The pressure between the parts.
fn pressure() -> f64 {
    let (a, b, c) = (INNER.powi(2), MIDDLE.powi(2), OUTER.powi(2));
    let bush = (b + a) / (b - a) - POISSON;
    let ring = (c + b) / (c - b) + POISSON;
    OVERLAP * YOUNG / (MIDDLE * (bush + ring))
}

pub fn problem() -> Problem {
    let (a, b, c) = (INNER.powi(2), MIDDLE.powi(2), OUTER.powi(2));
    let p = pressure();
    Problem {
        id: "press-fit",
        title: "Press fit of two rings",
        physics: Physics::Nonlinear,
        about: "A bush in a ring, drawn with the difference of their radii, without friction; a quarter with sliders on the planes of symmetry.",
        source: Source::ClosedForm("Lamé (plane stress)"),
        inputs: with_steel(vec![
            Input::new("bore of the bush, radius", INNER, "mm"),
            Input::new("radius of the fit", MIDDLE, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("difference of the radii", OVERLAP, "mm"),
        ]),
        checks: vec![
            Check::exact("pressure in the fit", "MPa", p, 0.01),
            Check::exact("hoop stress in the bore of the ring", "MPa", p * (c + b) / (c - b), 0.05),
            Check::exact("hoop stress in the bore of the bush", "MPa", -2.0 * p * b / (b - a), 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let sector =
        |from: f64, to: f64| Part::extruded(&ring_sector(from, to, 0.0, FRAC_PI_2), LENGTH);
    let parts = [sector(INNER, MIDDLE + OVERLAP)?, sector(MIDDLE, OUTER)?];
    let mut a = Assembly::default();
    a.body("Bush", &parts[0], STEEL, size);
    a.body("Ring", &parts[1], STEEL, 1.3 * size);
    let fit = [on(0, parts[0].side(1)?), on(1, parts[1].side(3)?)];
    a.join(fit, FaceJoint::Touching, StartGap::AsDrawn);
    let mut planes = Vec::new();
    for (b, part) in parts.iter().enumerate() {
        planes.extend([part.side(0)?, part.side(2)?, part.start()?].map(|f| on(b, f)));
    }
    a.hold(Hold::Slide, planes);
    let (r, f) = a.solve(&[])?;
    // The bush is drawn larger, so the nodes of both sides of the fit are
    // told apart by their radius.
    let bore = |at: f64| {
        mean(
            &f,
            "a bore",
            |x| near(radius(x), at),
            |i| hoop(&f.stress[i], f.nodes[i]),
        )
    };
    let in_fit = |x: glam::DVec3| near(radius(x), MIDDLE + OVERLAP);
    Ok(f.run(vec![
        mean(&f, "the fit", in_fit, |i| r.pressure[i])?,
        bore(MIDDLE)?,
        bore(INNER)?,
    ]))
}
