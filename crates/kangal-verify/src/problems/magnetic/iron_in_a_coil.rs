// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rod of soft iron in a long coil. The field in the rod is `H = N I / h`
//! whatever the iron does, so its flux density is the one of the B-H curve.

use crate::geometry::{circle, polygon, Part};
use crate::magnetic::{mean_flux_z, run_of, MagneticField, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, WallEdge, Way};
use std::f64::consts::{PI, TAU};

const ROD: f64 = 5.0;
const BORE: f64 = 6.0;
const OUTSIDE: f64 = 8.0;
const HEIGHT: f64 = 3.0;
const TURNS: f64 = 10.0;
/// `[A/m, T]`, some points of the plates of TEAM problem 13.
const CURVE: [[f64; 2]; 9] = [
    [120.0, 0.1],
    [201.0, 0.3],
    [250.0, 0.6],
    [330.0, 1.0],
    [500.0, 1.3],
    [890.0, 1.5],
    [1940.0, 1.6],
    [4370.0, 1.7],
    [8655.0, 1.8],
];
/// The point of the curve the coil is set to.
const AT: [f64; 2] = CURVE[5];

pub fn problem() -> Problem {
    let field = AT[0] * 1e-3;
    let current = field * HEIGHT / TURNS;
    let wall = OUTSIDE - BORE;
    let rod = AT[1] * 1e-6 * PI * ROD * ROD;
    let beside = BORE * BORE - ROD * ROD + wall * (4.0 * BORE + wall) / 6.0;
    let linkage = TURNS * (rod + MU_0 * field * PI * beside);
    Problem {
        id: "iron-in-a-coil",
        title: "Iron rod in a long coil",
        physics: Physics::Magnetic,
        about: "A slice of a rod of soft iron in an endless coil, set to a point of its B-H curve where it is nearly full.",
        source: Source::ClosedForm("the law of Ampere, and the curve itself"),
        inputs: vec![
            Input::new("radius of the rod", ROD, "mm"),
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("outer radius", OUTSIDE, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("current", current, "A"),
            Input::new("turns", TURNS, ""),
        ],
        checks: vec![
            Check::exact("flux density in the rod", "T", AT[1], 0.005),
            Check::exact("flux through the turns", "mWb", 1e3 * linkage, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.2, 0.8],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let rod = Part::extruded(&[circle(0.0, 0.0, ROD)], HEIGHT)?;
    let wall = [
        [BORE, 0.0],
        [OUTSIDE, 0.0],
        [OUTSIDE, HEIGHT],
        [BORE, HEIGHT],
    ];
    let coil = Part::turned(&polygon(&wall), TAU)?;
    let mut points = vec![[0.0, 0.0]];
    points.extend(CURVE.map(|[h, b]| [h * 1e-3, b * 1e-6]));
    let mut c = MagneticField::new([Cut::Not, Cut::Not, Cut::Both], WallEdge::Across);
    c.body(&rod, MagneticLaw::Curve(points), None, size);
    c.body(&coil, MagneticLaw::Straight(1.0), None, size);
    let wound = MagneticGives::Coil {
        current: AT[0] * 1e-3 * HEIGHT / TURNS,
        turns: TURNS,
        way: Way::Wound,
        filled: 1.0,
    };
    c.give(1, coil.side(1)?, wound);
    let r = c.field()?;
    // The direction of the axis of a round face is up or down.
    let flux = mean_flux_z(&r, 0).abs();
    let values = vec![1e6 * flux, 1e3 * r.windings[0].linkage];
    Ok(run_of(&r, values))
}
