// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cracks right through a plate in tension. Both flat sides slide, so the
//! plate is in plane strain and K is the same all through it.
//!
//! * In the middle: `K = σ √(π a) √sec(π a / W) (1 - 0.025 α² + 0.06 α⁴)`,
//!   `α = 2 a / W`, within 0.1 % (H. Tada, "The Stress Analysis of Cracks
//!   Handbook").
//! * From one side: `K = σ √(π a) (1.12 - 0.231 α + 10.55 α² - 21.72 α³ +
//!   30.39 α⁴)`, `α = a / W`, within 0.5 % up to 0.6 (the same; B. Gross and
//!   J. E. Srawley 1964). The plate is free to bend.
//! * Leaning by 45° in a wide plate: `K1 = K2 = σ √(π a) / 2` for an endless
//!   one; the width of ten cracks adds less than 1 %.

use super::super::with_steel;
use super::{mean, run, TENSION, UNIT};
use crate::engine::Case;
use crate::geometry::{polygon, rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_analysis::structure::crack::CrackResult;
use kangal_crack::Contour;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

const WIDTH: f64 = 20.0;
const HALF_LENGTH: f64 = 30.0;
const THICKNESS: f64 = 4.0;
const LENGTH: f64 = 5.0;
/// Of the plate with the leaning crack: half its sides, and half the crack.
pub(super) const WIDE: f64 = 10.0;
pub(super) const SHORT: f64 = 1.0;

fn endless(length: f64) -> f64 {
    TENSION * (PI * length).sqrt()
}

fn inputs() -> Vec<Input> {
    with_steel(vec![
        Input::new("length", 2.0 * HALF_LENGTH, "mm"),
        Input::new("thickness", THICKNESS, "mm"),
        Input::new("crack", LENGTH, "mm"),
        Input::new("tension", TENSION, "MPa"),
    ])
}

pub(super) fn centre() -> Problem {
    let part = LENGTH / WIDTH;
    let wide = (1.0 / (FRAC_PI_2 * part).cos()).sqrt();
    let wide = wide * (1.0 - 0.025 * part.powi(2) + 0.06 * part.powi(4));
    let mut inputs = inputs();
    inputs.push(Input::new("half width", WIDTH, "mm"));
    Problem {
        id: "centre-crack",
        title: "Plate with a crack in its middle",
        physics: Physics::Fracture,
        about: "Half of a pulled plate with a crack through its middle; sliders on the plane of symmetry, on both flat sides and at one end.",
        source: Source::ClosedForm("the plate of finite width, in the form of Feddersen and Tada"),
        inputs,
        checks: vec![Check::theory("K1", UNIT, endless(LENGTH) * wide, 0.02)],
        status: Status::Solved(Method {
            sizes: &[1.0, 0.7],
            judged_from: 0,
            solve: |size| {
                let part = plate(&rectangle(WIDTH, 2.0 * HALF_LENGTH))?;
                let case = Case::new(&part, WIDTH / 4.0)
                    .slide(&[part.start()?, part.end()?, part.side(0)?, part.side(3)?])
                    .pressure(part.side(2)?, -TENSION);
                let r = case.crack(from_side()?, size)?;
                Ok(run(&r, vec![mean(&r, |p| p.k[0])]))
            },
        }),
    }
}

pub(super) fn edge() -> Problem {
    let part = LENGTH / WIDTH;
    let factors = [30.39, -21.72, 10.55, -0.231, 1.12];
    let factor = factors.iter().fold(0.0, |sum, f| sum * part + f);
    let mut inputs = inputs();
    inputs.push(Input::new("width", WIDTH, "mm"));
    Problem {
        id: "edge-crack",
        title: "Plate with a crack from its side",
        physics: Physics::Fracture,
        about: "A pulled plate with a crack from one side, free to bend; sliders on both flat sides, held at a small piece of the other side.",
        source: Source::ClosedForm("Gross and Srawley's plate, in Tada's handbook"),
        inputs,
        checks: vec![Check::theory("K1", UNIT, endless(LENGTH) * factor, 0.025)],
        status: Status::Solved(Method {
            sizes: &[1.0, 0.7],
            judged_from: 0,
            solve: |size| {
                let part = plate(&held_at_side(WIDTH, 2.0 * HALF_LENGTH))?;
                let r = pulled(&part, WIDTH / 4.0)?.crack(from_side()?, size)?;
                Ok(run(&r, vec![mean(&r, |p| p.k[0])]))
            },
        }),
    }
}

pub(super) fn slanted() -> Problem {
    let k = 0.5 * endless(SHORT);
    Problem {
        id: "slanted-crack",
        title: "Plate with a leaning crack",
        physics: Physics::Fracture,
        about: "A wide plate pulled along its length with a crack through its middle at 45 degrees to the pull; sliders on both flat sides, held at a small piece of one side.",
        source: Source::ClosedForm("an endless plate"),
        inputs: slanted_inputs(),
        checks: vec![
            Check::theory("K1", UNIT, k, 0.03),
            Check::theory("K2, without its sign", UNIT, k, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[0.25, 0.18],
            judged_from: 0,
            solve: slanted_solved,
        }),
    }
}

pub(super) fn slanted_inputs() -> Vec<Input> {
    with_steel(vec![
        Input::new("half the sides", WIDE, "mm"),
        Input::new("half the crack", SHORT, "mm"),
        Input::new("thickness", SHORT, "mm"),
        Input::new("tension", TENSION, "MPa"),
    ])
}

fn slanted_solved(size: f64) -> Result<Run, VerifyError> {
    let r = leaning(leaning_crack()?, size)?;
    let values = vec![mean(&r, |p| p.k[0]), mean(&r, |p| p.k[1].abs())];
    Ok(run(&r, values))
}

pub(super) fn leaning_crack() -> Result<Contour, VerifyError> {
    let along = DVec3::new(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0);
    let ends = [DVec2::new(-SHORT, -SHORT), DVec2::new(SHORT, 2.0 * SHORT)];
    let middle = DVec3::new(WIDE, WIDE, 0.0);
    Ok(Contour::rectangle(middle, along, DVec3::Z, ends)?)
}

/// The wide plate with a crack that began as the leaning one.
pub(super) fn leaning(crack: Contour, size: f64) -> Result<CrackResult, VerifyError> {
    let part = Part::extruded(&held_at_side(2.0 * WIDE, 2.0 * WIDE), SHORT)?;
    pulled(&part, WIDE / 5.0)?.crack(crack, size)
}

fn plate(profile: &[kangal_kernel::profile::Curve2]) -> Result<Part, VerifyError> {
    Part::extruded(profile, THICKNESS)
}

/// A rectangle whose side at `x` starts with a small piece, curve 1.
pub(super) fn held_at_side(x: f64, y: f64) -> Vec<kangal_kernel::profile::Curve2> {
    polygon(&[[0.0, 0.0], [x, 0.0], [x, 0.05 * y], [x, y], [0.0, y]])
}

/// The plate of [`held_at_side`] in tension: the forces are in balance, so
/// the small piece carries nothing.
fn pulled(part: &Part, size: f64) -> Result<Case<'_>, VerifyError> {
    Ok(Case::new(part, size)
        .slide(&[part.start()?, part.end()?])
        .clamp(&[part.side(1)?])
        .pressure(part.side(0)?, -TENSION)
        .pressure(part.side(3)?, -TENSION))
}

/// From the side at x = 0 half way up.
fn from_side() -> Result<Contour, VerifyError> {
    let from = DVec2::new(-LENGTH, -THICKNESS);
    let to = DVec2::new(LENGTH, 2.0 * THICKNESS);
    let start = DVec3::new(0.0, HALF_LENGTH, 0.0);
    Ok(Contour::rectangle(start, DVec3::X, DVec3::Z, [from, to])?)
}
