// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin solid disc that turns about its axis.
//!
//! In plane stress the radial and the tangential stress at the centre are
//! both `(3 + nu) / 8 rho w² R²`, and the rim grows by
//! `(1 - nu) rho w² R³ / (4 E)`. A quarter with sliders on its two cuts and
//! on one flat face, so the thickness is free to shrink.

use super::with_steel;
use crate::engine::{Case, DENSITY, POISSON, YOUNG};
use crate::geometry::{line, ring_sector, Part};
use crate::sample::mean;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use std::f64::consts::FRAC_PI_2;

const RADIUS: f64 = 100.0;
const THICKNESS: f64 = 4.0;
const SPEED: f64 = 1000.0;

pub fn problem() -> Problem {
    let pull = DENSITY * (SPEED * RADIUS).powi(2);
    Problem {
        id: "spinning-disc",
        title: "Spinning solid disc",
        physics: Physics::Static,
        about: "A thin free disc turning about its axis; a quarter of it.",
        source: Source::ClosedForm("rotating disc in plane stress"),
        inputs: with_steel(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("speed", SPEED, "rad/s"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory(
                "stress at the centre",
                "MPa",
                (3.0 + POISSON) / 8.0 * pull,
                0.02,
            ),
            Check::theory(
                "growth of the rim",
                "mm",
                (1.0 - POISSON) * pull * RADIUS / (4.0 * YOUNG),
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[12.0, 8.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // Curve 1 of a sector is its outer arc.
    let arc = ring_sector(RADIUS / 2.0, RADIUS, 0.0, FRAC_PI_2).swap_remove(1);
    let profile = [
        line(DVec2::ZERO, DVec2::new(RADIUS, 0.0)),
        arc,
        line(DVec2::new(0.0, RADIUS), DVec2::ZERO),
    ];
    let part = Part::extruded(&profile, THICKNESS)?;
    let (_, f) = Case::new(&part, size)
        .slide(&[part.side(0)?, part.side(2)?, part.start()?])
        .spin(DVec3::ZERO, DVec3::Z, SPEED)
        .solve()?;
    let from_axis = |p: DVec3| p.truncate().length();
    let u = &f.displacement;
    let centre = |p: DVec3| from_axis(p) < 1e-6;
    let rim = |p: DVec3| from_axis(p) > RADIUS - 1e-6;
    Ok(f.run(vec![
        mean(&f, "the axis", centre, |i| {
            (f.stress[i][0] + f.stress[i][1]) / 2.0
        })?,
        mean(&f, "the rim", rim, |i| u[i].truncate().length())?,
    ]))
}
