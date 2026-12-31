// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first frequency of a slender bar bonded from two pieces.
//!
//! Euler and Bernoulli: `f = 1.8751² / (2 pi) sqrt(E I / (rho A L⁴))`. The
//! two pieces are joined across the bar and have meshes that do not match;
//! the joint must not show.

use super::with_steel;
use crate::assembly::{on, run_of, Assembly, STEEL};
use crate::engine::{DENSITY, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::{FaceJoint, StartGap};
use kangal_analysis::Hold;
use std::f64::consts::PI;

const LENGTH: f64 = 200.0;
const SIDE: f64 = 10.0;
/// Where the pieces meet.
const SEAM: f64 = 80.0;

pub fn problem() -> Problem {
    let first = 1.875_104f64.powi(2) / (2.0 * PI)
        * (YOUNG * SIDE * SIDE / 12.0 / (DENSITY * LENGTH.powi(4))).sqrt();
    Problem {
        id: "cantilever-frequency",
        title: "First frequency of a cantilever",
        physics: Physics::Frequency,
        about: "A slender square bar bonded from two pieces, clamped at one end.",
        source: Source::ClosedForm("Euler-Bernoulli beam"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("place of the joint", SEAM, "mm"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![Check::theory("first frequency", "Hz", first, 0.01)],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // Standing: the length along z.
    let square = rectangle(SIDE, SIDE);
    let root = Part::slab(&square, 0.0, SEAM)?;
    let tip = Part::slab(&square, SEAM, LENGTH)?;
    let mut a = Assembly::default();
    a.body("Root", &root, STEEL, size);
    a.body("Tip", &tip, STEEL, 0.8 * size);
    let seam = [on(0, root.end()?), on(1, tip.start()?)];
    a.join(seam, FaceJoint::Bonded, StartGap::Closed);
    a.hold(Hold::Clamp, vec![on(0, root.start()?)]);
    let modes = a.modes(1)?;
    Ok(run_of(&modes, vec![modes.field.modes[0].frequency]))
}
