// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick hollow ball under inner pressure.
//!
//! Lamé, with `k = p a³ / (b³ - a³)`: the stress along the sphere is
//! `k (1 + b³ / (2 r³))`, the radius grows by
//! `k / E ((1 - 2 nu) r + (1 + nu) b³ / (2 r²))`.
//!
//! Every plane and every cone through the centre only slides along itself,
//! so any piece cut by them on sliders is the whole ball. The piece here
//! reaches 30 degrees up and down and 60 degrees around: sliders on two
//! planes and on two cones, which no other problem has.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::sample::{hoop_of_ball, mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use std::f64::consts::{FRAC_PI_3, FRAC_PI_6};

const INNER: f64 = 10.0;
const OUTER: f64 = 20.0;
const PRESSURE: f64 = 50.0;

pub fn problem() -> Problem {
    let cube = OUTER.powi(3);
    let k = PRESSURE * INNER.powi(3) / (cube - INNER.powi(3));
    let growth =
        |r: f64| k / YOUNG * ((1.0 - 2.0 * POISSON) * r + (1.0 + POISSON) * cube / (2.0 * r * r));
    let along = |r: f64| k * (1.0 + cube / (2.0 * r.powi(3)));
    Problem {
        id: "sphere-pressure",
        title: "Hollow ball under pressure",
        physics: Physics::Static,
        about: "A piece of a hollow ball, cut by two planes and two cones through the centre, with sliders on the cuts and pressure inside.",
        source: Source::ClosedForm("Lamé (ball)"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
        ]),
        checks: vec![
            Check::exact("growth of the inner radius", "mm", growth(INNER), 0.01),
            Check::exact("growth of the outer radius", "mm", growth(OUTER), 0.01),
            Check::exact("hoop stress inside", "MPa", along(INNER), 0.06),
            Check::exact("hoop stress outside", "MPa", along(OUTER), 0.06),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.0, 1.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let profile = ring_sector(INNER, OUTER, -FRAC_PI_6, FRAC_PI_6);
    let part = Part::turned(&profile, FRAC_PI_3)?;
    let (_, f) = Case::new(&part, size)
        .slide(&[part.start()?, part.end()?, part.side(0)?, part.side(2)?])
        .pressure(part.side(3)?, PRESSURE)
        .solve()?;
    let on = |place, r: f64, value: &dyn Fn(usize) -> f64| {
        mean(&f, place, |p| near(p.length(), r), value)
    };
    let growth = |i: usize| f.displacement[i].dot(f.nodes[i].normalize());
    let along = |i: usize| hoop_of_ball(&f.stress[i], f.nodes[i]);
    Ok(f.run(vec![
        on("the inner sphere", INNER, &growth)?,
        on("the outer sphere", OUTER, &growth)?,
        on("the inner sphere", INNER, &along)?,
        on("the outer sphere", OUTER, &along)?,
    ]))
}
