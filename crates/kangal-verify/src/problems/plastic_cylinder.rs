// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick tube held along its axis (plane strain), ideally plastic after von
//! Mises, under a pressure inside that rises until the whole wall yields.
//!
//! Hill: plastic flow has come to the radius `c` at the pressure
//! `s / sqrt 3 (2 ln(c / a) + 1 - c² / b²)`, and to the outside at the limit
//! `2 s / sqrt 3 ln(b / a)`. The ring beyond `c` is elastic under the pressure
//! `q = s / sqrt 3 (1 - c² / b²)`, so the outside grows by
//! `2 (1 - nu²) q c² b / (E (b² - c²))`. That takes the yield condition of a
//! material that keeps its volume also in the elastic part (0.3 instead of
//! 0.5 for Poisson's ratio changes it by about a hundredth).

use super::with_steel;
use crate::engine::{POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::nonlinear::{limit_factor, run_of, History};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{hand, Behaviour, Hardening};
use kangal_analysis::{Action, Hold};
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 100.0;
const OUTER: f64 = 200.0;
const LENGTH: f64 = 25.0;
const YIELDING: f64 = 240.0;
/// Where plastic flow stands when the growth is read.
const FRONT: f64 = 150.0;

pub fn problem() -> Problem {
    let q = YIELDING / 3f64.sqrt() * (1.0 - (FRONT / OUTER).powi(2));
    let growth = 2.0 * (1.0 - POISSON * POISSON) * q * FRONT * FRONT * OUTER
        / (YOUNG * (OUTER * OUTER - FRONT * FRONT));
    Problem {
        id: "plastic-cylinder",
        title: "Limit pressure of a thick cylinder",
        physics: Physics::Nonlinear,
        about: "A tube held along its axis, under a pressure inside that rises until the whole wall yields; a quarter with sliders.",
        source: Source::ClosedForm("Hill, thick tube after von Mises"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
            Input::new("plastic front at the first reading", FRONT, "mm"),
        ]),
        checks: vec![
            Check::exact(
                "limit pressure",
                "MPa",
                hand::tube_limit_pressure(INNER, OUTER, YIELDING),
                0.02,
            ),
            Check::theory("growth of the outer radius", "mm", growth, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[25.0, 16.0, 10.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), LENGTH)?;
    let first = hand::tube_pressure(INNER, OUTER, FRONT, YIELDING);
    let past = 1.2 * hand::tube_limit_pressure(INNER, OUTER, YIELDING);
    let behaviour = Behaviour::Plastic(Hardening::ideal(YIELDING));
    let result = History::new(&part, size, behaviour)
        .hold(
            Hold::Slide,
            &[part.side(0)?, part.side(2)?, part.start()?, part.end()?],
        )
        .load(Action::Pressure(first), part.side(3)?)
        .follow(DVec3::new(OUTER, 0.0, 0.0))
        .stage("Plastic front inside the wall", 1.0)
        .stage("Collapse", past / first)
        .solve()?;
    let growth = result.history[result.steps[0].history].watched[0][0];
    Ok(run_of(&result, vec![first * limit_factor(&result), growth]))
}
