// SPDX-License-Identifier: AGPL-3.0-or-later
//! The compact specimen of ASTM E399, on which toughness is measured, with
//!
//! `K = P / (B √W) (2 + α) (0.886 + 4.64 α - 13.32 α² + 14.72 α³ - 5.6 α⁴) /
//! (1 - α)^1.5`, `α = a / W`, within 0.5 % (J. E. Srawley 1976).
//!
//! Two pins pull at round holes; the crack starts at the side beside them,
//! which stands for the notch as well.

use super::super::with_steel;
use super::{mean, run, UNIT};
use crate::engine::Case;
use crate::geometry::{circle, polygon, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_crack::Contour;

/// From the line of the pins to the back, mm.
const W: f64 = 40.0;
const B: f64 = 4.0;
/// From the same line to the front.
const CRACK: f64 = 20.0;
/// N.
const FORCE: f64 = 1000.0;
/// Above and below the crack.
const PIN: f64 = 0.275 * W;
const FRONT: f64 = -0.25 * W;

fn stress_intensity() -> f64 {
    let a = CRACK / W;
    let factors = [-5.6, 14.72, -13.32, 4.64, 0.886];
    let sum = factors.iter().fold(0.0, |sum, f| sum * a + f);
    FORCE / (B * W.sqrt()) * (2.0 + a) * sum / (1.0 - a).powf(1.5)
}

pub(super) fn problem() -> Problem {
    Problem {
        id: "compact-specimen",
        title: "Compact specimen",
        physics: Physics::Fracture,
        about: "A block pulled open by two pins, with a crack between them half way through; sliders on both flat sides, held at a small piece of its back.",
        source: Source::ClosedForm("ASTM E399 (Srawley)"),
        inputs: with_steel(vec![
            Input::new("width from the pins", W, "mm"),
            Input::new("thickness", B, "mm"),
            Input::new("crack from the pins", CRACK, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![Check::theory("K1", UNIT, stress_intensity(), 0.03)],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.4],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let high = 0.6 * W;
    let mut profile = polygon(&[
        [FRONT, -high],
        [W, -high],
        [W, -0.9 * high],
        [W, high],
        [FRONT, high],
    ]);
    let radius = 0.125 * W;
    profile.push(circle(0.0, PIN, radius));
    profile.push(circle(0.0, -PIN, radius));
    let part = Part::extruded(&profile, B)?;
    let pull = |up: f64| (DVec3::Y * up * FORCE, DVec3::Y * up * PIN);
    let (up, down) = (pull(1.0), pull(-1.0));
    let case = Case::new(&part, W / 8.0)
        .slide(&[part.start()?, part.end()?])
        .clamp(&[part.side(1)?])
        .pin(part.side(5)?, up.0, up.1)
        .pin(part.side(6)?, down.0, down.1);
    let from = DVec2::new(2.0 * FRONT, -B);
    let contour = Contour::rectangle(
        DVec3::ZERO,
        DVec3::X,
        DVec3::Z,
        [from, DVec2::new(CRACK, 2.0 * B)],
    )?;
    let r = case.crack(contour, size)?;
    Ok(run(&r, vec![mean(&r, |p| p.k[0])]))
}
