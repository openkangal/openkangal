// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip of two metals that gets warm.
//!
//! Timoshenko (1925) for layers of equal thickness: the curvature is
//! `24 e / (h (14 + n + 1 / n))`, `e` the difference of the free strains, `h`
//! the whole thickness and `n` the ratio of the moduli. Read away from the
//! clamped end, where the strip cannot get wider.

use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{POISSON, YOUNG};
use crate::fit::least_squares;
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::{FaceJoint, Load, StartGap};
use kangal_analysis::{Hold, Material};

const LENGTH: f64 = 60.0;
const WIDTH: f64 = 4.0;
/// Of one layer.
const LAYER: f64 = 2.0;
const SOFT: f64 = 70_000.0;
const EXPANSIONS: [f64; 2] = [1.2e-5, 2.4e-5];
const RISE: f64 = 100.0;

pub fn problem() -> Problem {
    let n = YOUNG / SOFT;
    let strain = RISE * (EXPANSIONS[1] - EXPANSIONS[0]);
    let curvature = 24.0 * strain / (2.0 * LAYER * (14.0 + n + 1.0 / n));
    Problem {
        id: "bimetal-strip",
        title: "Heated strip of two metals",
        physics: Physics::ThermalStress,
        about:
            "Two bonded layers with meshes that do not match, clamped at one end, warmed evenly.",
        source: Source::ClosedForm("Timoshenko's bimetal strip"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("thickness of a layer", LAYER, "mm"),
            Input::new("Young's modulus of the lower layer", YOUNG, "MPa"),
            Input::new("Young's modulus of the upper layer", SOFT, "MPa"),
            Input::new("Poisson's ratio of both", POISSON, ""),
            Input::new("expansion of the lower layer", EXPANSIONS[0], "1/K"),
            Input::new("expansion of the upper layer", EXPANSIONS[1], "1/K"),
            Input::new("rise of temperature", RISE, "K"),
        ],
        // The warmer side is the upper one: the strip bends down.
        checks: vec![Check::theory("curvature", "1/mm", -curvature, 0.02)],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.2],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let lower = Part::extruded(&rectangle(LENGTH, WIDTH), LAYER)?;
    let upper = Part::slab(&rectangle(LENGTH, WIDTH), LAYER, 2.0 * LAYER)?;
    let soft = Material {
        young: SOFT,
        ..STEEL
    };
    let mut a = Assembly::default();
    a.body("Lower", &lower, STEEL, size);
    a.body("Upper", &upper, soft, 0.9 * size);
    for (body, expansion) in a.inner.bodies.iter_mut().zip(EXPANSIONS) {
        body.expansion = Some(expansion);
    }
    a.join(
        [on(0, lower.end()?), on(1, upper.start()?)],
        FaceJoint::Bonded,
        StartGap::Closed,
    );
    a.hold(
        Hold::Clamp,
        vec![on(0, lower.side(3)?), on(1, upper.side(3)?)],
    );
    let warm = Load::Heat {
        rise: RISE,
        bodies: Vec::new(),
    };
    let (_, f) = a.solve(&[warm])?;
    let line = f
        .nodes
        .iter()
        .zip(&f.displacement)
        .filter(|(p, _)| p.x > 0.2 * LENGTH && p.x < 0.9 * LENGTH && p.z.abs() < 1e-9);
    let rows: Vec<_> = line.map(|(p, u)| ([1.0, p.x, p.x * p.x], u.z)).collect();
    let [_, _, square] =
        least_squares(&rows).ok_or(VerifyError::NothingToMeasure("the lower side"))?;
    Ok(f.run(vec![2.0 * square]))
}
