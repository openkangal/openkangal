// SPDX-License-Identifier: AGPL-3.0-or-later
//! A square bar whose one end only slides on its face: three motions are free,
//! and beside them it vibrates as half of a free bar twice as long.
//!
//! Euler and Bernoulli for the free bar of length `2 l`: `beta 2 l = 4.730041`.

use super::with_steel;
use crate::assembly::{on, run_of, Assembly, STEEL};
use crate::engine::{DENSITY, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::Hold;
use std::f64::consts::PI;

const LENGTH: f64 = 150.0;
const SIDE: f64 = 10.0;

pub fn problem() -> Problem {
    let whole = 2.0 * LENGTH;
    let first = 4.730_041f64.powi(2) / (2.0 * PI)
        * (YOUNG * SIDE * SIDE / 12.0 / (DENSITY * whole.powi(4))).sqrt();
    Problem {
        id: "sliding-bar-frequency",
        title: "First frequency of a bar that can still slide",
        physics: Physics::Frequency,
        about: "A square bar held only square to the face of one end: beside its three free motions it bends as half of a free bar.",
        source: Source::ClosedForm("Euler-Bernoulli beam"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory("first frequency", "Hz", first, 0.015),
            Check::exact("free motions", "", 3.0, 1e-9),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let bar = Part::extruded(&rectangle(SIDE, SIDE), LENGTH)?;
    let mut a = Assembly::default();
    a.body("Bar", &bar, STEEL, size);
    a.hold(Hold::Slide, vec![on(0, bar.start()?)]);
    let modes = a.modes(1)?;
    let found = vec![modes.field.modes[0].frequency, modes.field.free as f64];
    Ok(run_of(&modes, found))
}
