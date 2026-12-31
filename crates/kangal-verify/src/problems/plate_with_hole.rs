// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wide strip with a hole in tension: the stress concentration with the
//! correction for its finite width.
//!
//! Howland's solution for a strip of width `W` with a central hole of
//! diameter `d`, in the fit of Peterson's charts for the stress at the hole
//! over the stress far away, with `q = 1 - d / W`:
//!
//! `K = 0.284 + 2 / q - 0.600 q + 1.32 q²`
//!
//! 3.149 for `d / W = 0.2` (Howland's table: 3.14; 3 for an endless plate).
//!
//! The formula is for a plane problem. Both flat sides slide here (plane
//! strain): loads on the edges only, balanced on every edge, give the same
//! stresses in the plane as plane stress, without the variation through the
//! thickness a free plate has. One quarter, by symmetry.

use super::with_steel;
use crate::engine::Case;
use crate::geometry::{line, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec2;
use kangal_kernel::profile::Curve2;

const HOLE_RADIUS: f64 = 5.0;
const HALF_WIDTH: f64 = 25.0;
const HALF_LENGTH: f64 = 60.0;
const THICKNESS: f64 = 4.0;
const TENSION: f64 = 100.0;

/// The largest stress over the stress far away, for the hole's part `ratio`
/// of the width.
pub(super) fn concentration(ratio: f64) -> f64 {
    let q = 1.0 - ratio;
    0.284 + 2.0 / q - 0.600 * q + 1.32 * q * q
}

pub fn problem() -> Problem {
    Problem {
        id: "plate-with-hole",
        title: "Strip with a hole in tension",
        physics: Physics::Static,
        about: "A quarter of a strip with a central round hole, pulled along its length; sliders on the planes of symmetry and on both flat sides. The elements at the hole have a quarter of the size.",
        source: Source::ClosedForm("Howland's strip, in the fit of Peterson's charts"),
        inputs: with_steel(vec![
            Input::new("radius of the hole", HOLE_RADIUS, "mm"),
            Input::new("half width", HALF_WIDTH, "mm"),
            Input::new("half length", HALF_LENGTH, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("tension", TENSION, "MPa"),
        ]),
        checks: vec![Check::theory(
            "largest stress over the tension",
            "",
            concentration(HOLE_RADIUS / HALF_WIDTH),
            0.03,
        )],
        status: Status::Solved(Method {
            sizes: &[4.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let corners = [
        [HOLE_RADIUS, 0.0],
        [HALF_LENGTH, 0.0],
        [HALF_LENGTH, HALF_WIDTH],
        [0.0, HALF_WIDTH],
        [0.0, HOLE_RADIUS],
    ]
    .map(DVec2::from);
    let mut profile: Vec<Curve2> = corners.windows(2).map(|w| line(w[0], w[1])).collect();
    profile.push(Curve2::Arc {
        center: DVec2::ZERO,
        start: corners[0],
        end: corners[4],
    });
    let part = Part::extruded(&profile, THICKNESS)?;
    let (_, f) = Case::new(&part, size)
        .finer(part.side(4)?, size / 4.0)
        .slide(&[part.side(0)?, part.side(3)?, part.start()?, part.end()?])
        .pressure(part.side(1)?, -TENSION)
        .solve()?;
    Ok(f.run(vec![mean(
        &f,
        "the edge of the hole across the tension",
        |p| near(p.x, 0.0) && near(p.y, HOLE_RADIUS),
        |i| f.stress[i][0] / TENSION,
    )?]))
}
