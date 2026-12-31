// SPDX-License-Identifier: AGPL-3.0-or-later
//! A half ellipse at the face of a plate in tension, against the equation of
//! J. C. Newman and I. S. Raju (NASA TM-85793, 1984), which says of itself
//! that it is within 5 % of their results.

use super::super::with_steel;
use super::plates::held_at_side;
use super::{run, TENSION, UNIT};
use crate::engine::Case;
use crate::geometry::Part;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_crack::{hand, Contour, Crack, Shape, Stress, Wall};
use std::f64::consts::FRAC_PI_2;

const DEPTH: f64 = 2.0;
/// Half of it.
const LENGTH: f64 = 4.0;
const THICKNESS: f64 = 8.0;
const WIDTH: f64 = 40.0;
const HEIGHT: f64 = 60.0;
/// Where it is looked at beside the deepest point: this angle of the
/// ellipse from the face.
const BESIDE: f64 = 0.5;

fn formula(angle: f64) -> f64 {
    let crack = Crack::new(Shape::Surface, DEPTH, LENGTH);
    let wall = Wall {
        thickness: THICKNESS,
        width: WIDTH,
        hole: 0.0,
    };
    // One that is no case of the formula is no number: the tests of the list
    // find it.
    hand::stress_intensity(&crack, &wall, &Stress::even(TENSION), angle).unwrap_or(f64::NAN)
}

pub(super) fn problem() -> Problem {
    Problem {
        id: "half-ellipse",
        title: "Half ellipse at a face",
        physics: Physics::Fracture,
        about: "A pulled plate with a crack in one face, half as deep as half its length; held at a small piece of one side.",
        source: Source::ClosedForm("Newman and Raju"),
        inputs: with_steel(vec![
            Input::new("depth", DEPTH, "mm"),
            Input::new("half length", LENGTH, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("tension", TENSION, "MPa"),
        ]),
        checks: vec![
            Check::theory("K1 at the deepest point", UNIT, formula(FRAC_PI_2), 0.05),
            Check::theory("K1 beside the face", UNIT, formula(BESIDE), 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[0.5, 0.35],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&held_at_side(WIDTH, HEIGHT), THICKNESS)?;
    let case = Case::new(&part, 5.0)
        .clamp(&[part.side(1)?])
        .pressure(part.side(0)?, -TENSION)
        .pressure(part.side(3)?, -TENSION);
    let middle = DVec3::new(0.5 * WIDTH + 0.13, 0.5 * HEIGHT + 0.21, 0.0);
    let half = DVec2::new(LENGTH, DEPTH);
    let r = case.crack(Contour::ellipse(middle, DVec3::X, DVec3::Z, half)?, size)?;
    let next_to = |angle: f64| {
        let at = middle + LENGTH * angle.cos() * DVec3::X + DEPTH * angle.sin() * DVec3::Z;
        let all = r.front.iter().flat_map(|l| &l.points);
        let near = all.min_by(|a, b| {
            let far = |p: DVec3| p.distance_squared(at);
            far(a.place).total_cmp(&far(b.place))
        });
        near.map(|p| p.k[0])
            .ok_or(VerifyError::NothingToMeasure("the front of the crack"))
    };
    Ok(run(&r, vec![next_to(FRAC_PI_2)?, next_to(BESIDE)?]))
}
