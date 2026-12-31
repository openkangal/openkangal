// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slender curved cantilever of the test set of MacNeal and Harder (1985,
//! "A proposed standard set of problems to test finite element accuracy"),
//! loaded in its plane.
//!
//! A quarter ring of rectangular section, clamped at one end, with a force
//! along the radius at the other. The set gives radii 4.12 and 4.32,
//! thickness 0.1, E = 1e7, nu = 0.25, force 1 and the deflection 0.08734.
//! Here the shape is 25 times larger with other values of force and modulus;
//! the ratio `u E L / F` stays.
//!
//! The published 0.08734 is itself approximate: the plane elasticity solution
//! (Timoshenko and Goodier, "Bending of a curved bar by a force at the end")
//!
//! `u = pi F (a² + b²) / (E t N)`, `N = a² - b² + (a² + b²) ln(b/a)`
//!
//! gives 0.08857, and thin-ring theory `pi F R³ / (4 E I)` 0.08854. The
//! reference is the elasticity value; it leaves out what the clamp does near
//! itself, so it is judged as a theory.

use crate::engine::Case;
use crate::geometry::{ring_sector, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, PI};

const INNER: f64 = 103.0;
const OUTER: f64 = 108.0;
const THICKNESS: f64 = 2.5;
const MODULUS: f64 = 70_000.0;
const RATIO: f64 = 0.25;
const FORCE: f64 = 5.0;

/// The deflection by plane elasticity.
pub(super) fn deflection([inner, outer, thickness]: [f64; 3], modulus: f64, force: f64) -> f64 {
    let sum = inner * inner + outer * outer;
    let n = inner * inner - outer * outer + sum * (outer / inner).ln();
    PI * force * sum / (modulus * thickness * n)
}

pub fn problem() -> Problem {
    Problem {
        id: "curved-cantilever",
        title: "Slender curved cantilever",
        physics: Physics::Static,
        about: "A quarter ring of rectangular section clamped at one end, a force along the radius spread over the other.",
        source: Source::Benchmark(
            "MacNeal and Harder, curved beam loaded in its plane (enlarged 25 times); value by plane elasticity",
        ),
        inputs: vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("force", FORCE, "N"),
            Input::new("Young's modulus", MODULUS, "MPa"),
            Input::new("Poisson's ratio", RATIO, ""),
        ],
        checks: vec![Check::theory(
            "deflection of the end",
            "mm",
            deflection([INNER, OUTER, THICKNESS], MODULUS, FORCE),
            0.015,
        )],
        status: Status::Solved(Method {
            sizes: &[2.5, 2.0, 1.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), THICKNESS)?;
    let (_, f) = Case::new(&part, size)
        .material(MODULUS, RATIO)
        .clamp(&[part.side(2)?])
        .force(part.side(0)?, DVec3::X * FORCE)
        .solve()?;
    Ok(f.run(vec![mean(
        &f,
        "the loaded end",
        |p| near(p.y, 0.0),
        |i| f.displacement[i].x,
    )?]))
}
