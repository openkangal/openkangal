// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round crack of radius `a` deep inside a body in tension (I. N. Sneddon
//! 1946; M. K. Kassir and G. C. Sih 1966):
//!
//! * square to the pull `K1 = 2 σ √(a / π)` all around;
//! * open to a pressure p, with no pull, it is the same with p for σ;
//! * leaning by 45° the stress on its plane is σ/2 square to it and σ/2
//!   along it: `K1 = σ √(a / π)`, and around the front
//!   `K2 = 4 / (2 - ν) τ √(a / π) cos ω`,
//!   `K3 = 4 (1 - ν) / (2 - ν) τ √(a / π) sin ω`;
//! * growing by `C K³` it stays round, and the cycles from `a` to `b` are
//!   `2 (1/√a - 1/√b) / (C (2 σ / √π)³)`.
//!
//! The body is a cube of ten times the crack.

use super::super::with_steel;
use super::{largest, mean, run, TENSION, UNIT};
use crate::engine::{Case, POISSON};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_analysis::structure::crack::CrackResult;
use kangal_crack::front::FrontPoint;
use kangal_crack::growth::{follow, Growing, Law, Rate, Steps, Threshold};
use kangal_crack::Contour;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

const RADIUS: f64 = 1.0;
const SIDE: f64 = 20.0;
/// The growth: `C` for mm and MPa·√mm, how far in each step, and how many.
const FACTOR: f64 = 1e-12;
const STEP: f64 = 0.1;
const STEPS: usize = 5;

fn inputs() -> Vec<Input> {
    with_steel(vec![
        Input::new("radius of the crack", RADIUS, "mm"),
        Input::new("side of the cube", SIDE, "mm"),
        Input::new("tension", TENSION, "MPa"),
    ])
}

/// Of a pressure on the crack.
fn opened(stress: f64) -> f64 {
    2.0 * stress * (RADIUS / PI).sqrt()
}

pub(super) fn flat() -> Problem {
    Problem {
        id: "round-crack",
        title: "Round crack in a large body",
        physics: Physics::Fracture,
        about: "A cube in tension with a small round crack in its middle, square to the pull; sliders on three sides.",
        source: Source::ClosedForm("Sneddon"),
        inputs: inputs(),
        checks: vec![
            Check::theory("K1 on average", UNIT, opened(TENSION), 0.02),
            Check::theory("largest K1", UNIT, opened(TENSION), 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[0.35, 0.25],
            judged_from: 0,
            solve: |size| {
                let r = cracked(round(RADIUS, DVec3::Y)?, size)?;
                let k = |p: &FrontPoint| p.k[0];
                Ok(run(&r, vec![mean(&r, k), largest(&r, k)]))
            },
        }),
    }
}

pub(super) fn pressed() -> Problem {
    Problem {
        id: "pressed-round-crack",
        title: "Round crack under a pressure inside",
        physics: Physics::Fracture,
        about: "A cube without a load, with a small round crack in its middle whose faces are pressed apart; sliders on three sides.",
        source: Source::ClosedForm("Sneddon"),
        inputs: with_steel(vec![
            Input::new("radius of the crack", RADIUS, "mm"),
            Input::new("side of the cube", SIDE, "mm"),
            Input::new("pressure in the crack", TENSION, "MPa"),
        ]),
        checks: vec![
            Check::theory("K1 on average", UNIT, opened(TENSION), 0.02),
            Check::theory("largest K1", UNIT, opened(TENSION), 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[0.35, 0.25],
            judged_from: 0,
            solve: |size| {
                let part = Part::extruded(&rectangle(SIDE, SIDE), SIDE)?;
                let r = Case::new(&part, SIDE / 5.0)
                    .slide(&[part.start()?, part.side(0)?, part.side(3)?])
                    .opened(round(RADIUS, DVec3::Y)?, size, TENSION)?;
                let k = |p: &FrontPoint| p.k[0];
                Ok(run(&r, vec![mean(&r, k), largest(&r, k)]))
            },
        }),
    }
}

pub(super) fn leaning() -> Problem {
    let slid = 4.0 / (2.0 - POISSON) * 0.5 * TENSION * (RADIUS / PI).sqrt();
    Problem {
        id: "leaning-round-crack",
        title: "Leaning round crack in a large body",
        physics: Physics::Fracture,
        about: "A cube in tension with a small round crack in its middle at 45 degrees to the pull; sliders on three sides.",
        source: Source::ClosedForm("Kassir and Sih"),
        inputs: inputs(),
        checks: vec![
            Check::theory("K1 on average", UNIT, opened(0.5 * TENSION), 0.03),
            Check::theory("largest K2", UNIT, slid, 0.03),
            Check::theory("largest K3", UNIT, (1.0 - POISSON) * slid, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[0.25, 0.18],
            judged_from: 0,
            solve: |size| {
                let leaning = DVec3::new(0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2);
                let r = cracked(round(RADIUS, leaning)?, size)?;
                let values = vec![
                    mean(&r, |p| p.k[0]),
                    largest(&r, |p| p.k[1].abs()),
                    largest(&r, |p| p.k[2].abs()),
                ];
                Ok(run(&r, values))
            },
        }),
    }
}

pub(super) fn growing() -> Problem {
    let mut inputs = inputs();
    inputs.push(Input::new("factor of the growth", FACTOR, "mm, MPa·√mm"));
    inputs.push(Input::new("exponent of the growth", 3.0, ""));
    inputs.push(Input::new("growth", STEP * (STEPS - 1) as f64, "mm"));
    Problem {
        id: "growing-round-crack",
        title: "Growth of a round crack",
        physics: Physics::Fracture,
        about: "The round crack in a cube grows under a tension that comes and goes, in steps with a new mesh each.",
        source: Source::ClosedForm("Paris' law integrated"),
        inputs,
        checks: vec![Check::theory("cycles over those of the formula", "", 1.0, 0.05)],
        status: Status::Solved(Method {
            sizes: &[0.35, 0.25],
            judged_from: 0,
            solve: grown,
        }),
    }
}

fn grown(size: f64) -> Result<Run, VerifyError> {
    let law = Law {
        rate: Rate::Paris {
            factor: FACTOR,
            exponent: 3.0,
            ratio_weight: None,
        },
        threshold: Threshold::default(),
        counts_closing: false,
    };
    let steps = Steps {
        most: STEPS,
        far: STEP,
        turns: false,
    };
    let mut last = None;
    let history = follow::<VerifyError>(
        round(RADIUS, DVec3::Y)?,
        &Growing::steady(law, 0.0),
        steps,
        POISSON,
        &|_| true,
        &mut |contour: &Contour| {
            let r = cracked(contour.clone(), size)?;
            let points = r.front.iter().flat_map(|l| l.points.clone()).collect();
            last = Some(r);
            Ok(points)
        },
    )?;
    const NONE: VerifyError = VerifyError::NothingToMeasure("the front of the crack");
    let (Some(end), Some(r)) = (history.steps.last(), last) else {
        return Err(NONE);
    };
    let each = FACTOR * (2.0 * TENSION / PI.sqrt()).powi(3);
    let ends = [RADIUS, RADIUS + end.moved].map(|a| 1.0 / a.sqrt());
    let cycles = 2.0 * (ends[0] - ends[1]) / each;
    Ok(run(&r, vec![end.repeats / cycles]))
}

/// Around the middle of the cube, `way` in its plane beside x.
fn round(radius: f64, way: DVec3) -> Result<Contour, VerifyError> {
    // Off the middle by a little, as in a real part.
    let middle = DVec3::splat(0.5 * SIDE) + DVec3::new(0.11, 0.07, 0.05);
    let half = DVec2::splat(radius);
    Ok(Contour::ellipse(middle, DVec3::X, way, half)?)
}

/// The cube pulled along z.
fn cracked(contour: Contour, size: f64) -> Result<CrackResult, VerifyError> {
    let part = Part::extruded(&rectangle(SIDE, SIDE), SIDE)?;
    Case::new(&part, SIDE / 5.0)
        .slide(&[part.start()?, part.side(0)?, part.side(3)?])
        .pressure(part.end()?, -TENSION)
        .crack(contour, size)
}
