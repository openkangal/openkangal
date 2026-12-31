// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar between two sliders that gets warm.
//!
//! It cannot grow longer, so it is pressed with `E alpha dT`; it is free to
//! grow thicker, by `(1 + nu) alpha dT` of its width. The strain energy is
//! `V (E alpha dT)² / (2 E)`. All of it is even: every mesh gives it to
//! rounding.

use super::with_steel;
use crate::engine::{Case, POISSON, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};

const LENGTH: f64 = 60.0;
const WIDTH: f64 = 12.0;
const HEIGHT: f64 = 8.0;
/// Steel, 1/K.
const EXPANSION: f64 = 1.2e-5;
const RISE: f64 = 100.0;
/// Only rounding is allowed.
const EXACT: f64 = 1e-6;

pub fn problem() -> Problem {
    let stress = YOUNG * EXPANSION * RISE;
    let volume = LENGTH * WIDTH * HEIGHT;
    Problem {
        id: "held-bar-heated",
        title: "Heated bar between sliders",
        physics: Physics::ThermalStress,
        about: "A bar with sliders on both ends, free across, warmed evenly.",
        source: Source::ClosedForm("hindered expansion"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("expansion", EXPANSION, "1/K"),
            Input::new("rise of temperature", RISE, "K"),
        ]),
        checks: vec![
            Check::exact("stress along the bar", "MPa", -stress, EXACT),
            Check::exact(
                "change of width",
                "mm",
                (1.0 + POISSON) * EXPANSION * RISE * WIDTH,
                EXACT,
            ),
            Check::exact(
                "strain energy",
                "N mm",
                volume * stress * stress / (2.0 * YOUNG),
                EXACT,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, WIDTH), HEIGHT)?;
    let ends = [part.side(3)?, part.side(1)?];
    let (r, f) = Case::new(&part, size)
        .slide(&ends)
        .slide(&[part.side(0)?, part.start()?])
        .heat(RISE, EXPANSION)
        .solve()?;
    let u = &f.displacement;
    Ok(f.run(vec![
        mean(&f, "the bar", |_| true, |i| f.stress[i][0])?,
        mean(&f, "the free side", |p| near(p.y, WIDTH), |i| u[i].y)?,
        r.energy,
    ]))
}
