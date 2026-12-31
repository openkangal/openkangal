// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tapered, swept panel held at one side and pushed along the other (R. D.
//! Cook, J. Struct. Div. ASCE 100 (1974)): bending and shear at once in elements
//! that are not square. No closed form; the value is that of very fine meshes in
//! plane stress.

use crate::engine::Case;
use crate::geometry::{polygon, Part};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;

const WIDTH: f64 = 48.0;
const LEFT: f64 = 44.0;
const RIGHT: f64 = 16.0;
const THICK: f64 = 1.0;
const YOUNG: f64 = 1.0;
const POISSON: f64 = 1.0 / 3.0;
/// Along the right side, N.
const FORCE: f64 = 1.0;

pub fn problem() -> Problem {
    Problem {
        id: "skew-panel",
        title: "Tapered and swept panel",
        physics: Physics::Static,
        about: "A panel of 48 mm, 44 mm high at the held side and 16 mm at the other, which is pushed along itself.",
        source: Source::Benchmark("Cook's panel, plane stress, value of fine meshes"),
        inputs: vec![
            Input::new("Young's modulus", YOUNG, "MPa"),
            Input::new("Poisson's ratio", POISSON, ""),
            Input::new("width", WIDTH, "mm"),
            Input::new("thickness", THICK, "mm"),
            Input::new("force", FORCE, "N"),
        ],
        checks: vec![Check::theory("way of the pushed side", "mm", 23.96, 0.01)],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let corners = [
        [0.0, 0.0],
        [WIDTH, LEFT],
        [WIDTH, LEFT + RIGHT],
        [0.0, LEFT],
    ];
    let part = Part::extruded(&polygon(&corners), THICK)?;
    let (_, f) = Case::new(&part, size)
        .material(YOUNG, POISSON)
        .clamp(&[part.side(3)?])
        .force(part.side(1)?, DVec3::Y * FORCE)
        .solve()?;
    let middle = LEFT + 0.5 * RIGHT;
    let at = |p: DVec3| near(p.x, WIDTH) && (p.y - middle).abs() < 0.3 * RIGHT;
    let way = mean(&f, "the pushed side", at, |i| f.displacement[i].y)?;
    Ok(f.run(vec![way]))
}
