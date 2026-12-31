// SPDX-License-Identifier: AGPL-3.0-or-later
//! A copper rod is shot at a rigid wall without friction (the test of
//! G. I. Taylor, 1948): it flows at its foot and stays shorter. No formula
//! gives its shape; many programs have computed this one, so it is held
//! against what they published for 80 µs. A quarter of the rod is computed.
//!
//! | Source | final length, mm | radius at the foot, mm |
//! |--------|------------------|------------------------|
//! | Pantalé 2005, table 2, 10 x 100 and 25 x 250 elements | 21.35, 21.33 | 7.08, 7.11 |
//! | Liu, there, 5 x 50 elements | 21.42 | 7.15 |
//! | Aguirre 2014, bricks and pressure shared at nodes | | 6.95, 6.99 |
//! | Cardiff 2017, volumes | | 6.98 |
//! | tutorial of solids4foam, 5760 cells | | 7.14 |
//!
//! Pantalé: Advances in Engineering Software 36 (2005), open as HAL
//! hal-03599761; its table 1 has the material. The radii of the last three
//! are read in the tutorial "Impact of cylinder against a rigid wall" of
//! solids4foam, not in the papers. Its value for linear tetrahedra that lock,
//! 5.55 mm, is left out.
//!
//! The reference is the middle of the published values. Accepted is what lies
//! no further outside them than they lie apart.

use crate::impact::{balance, follow, measured, quarter_rod};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::nonlinear::{Hardening, Law};
use kangal_impact::{Body, Floor, Settings, Study};

const LENGTH: f64 = 32.4;
const RADIUS: f64 = 3.2;
/// mm/s.
const SPEED: f64 = 227_000.0;
const DENSITY: f64 = 8.93e-9;
const YOUNG: f64 = 117_000.0;
const POISSON: f64 = 0.35;
const YIELD: f64 = 400.0;
const HARDENING: f64 = 100.0;
/// s.
const END: f64 = 8e-5;

/// The least and the largest published values, mm.
const LENGTHS: [f64; 2] = [21.33, 21.42];
const RADII: [f64; 2] = [6.95, 7.15];

/// The middle of published values; accepted is their width beyond them.
fn published(what: &'static str, [least, most]: [f64; 2]) -> Check {
    let middle = 0.5 * (least + most);
    Check::theory(what, "mm", middle, 1.5 * (most - least) / middle)
}

pub fn problem() -> Problem {
    Problem {
        id: "bar-on-wall",
        title: "Rod shot at a wall",
        physics: Physics::Impact,
        about: "A copper rod hits a rigid wall and flows at its foot.",
        source: Source::Benchmark("Pantalé 2005, table 2; solids4foam, impactBar"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("radius", RADIUS, "mm"),
            Input::new("speed", SPEED, "mm/s"),
            Input::new("Young's modulus", YOUNG, "MPa"),
            Input::new("Poisson's ratio", POISSON, ""),
            Input::new("yield stress", YIELD, "MPa"),
            Input::new("hardening per plastic strain", HARDENING, "MPa"),
            Input::new("density", DENSITY, "t/mm³"),
        ],
        checks: vec![
            published("final length", LENGTHS),
            published("final radius at the wall", RADII),
            Check::theory("energy found over that brought in", "", 1.0, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[1.07, 0.8, 0.533],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    const FAR: f64 = 10.0;
    let curve = vec![[0.0, YIELD], [FAR, YIELD + FAR * HARDENING]];
    let law = Law::Plastic {
        young: YOUNG,
        poisson: POISSON,
        hardening: Hardening::table(curve, Default::default()),
    };
    let rod = Body::new("Rod", quarter_rod(RADIUS, LENGTH, size), law, DENSITY);
    let mut settings = Settings::until(END);
    settings.frames = 1;
    let mut study = Study::new(vec![rod.moving([0.0, 0.0, -SPEED])], settings);
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        friction: 0.0,
    });
    study.hold_set(0, "x0", [true, false, false]);
    study.hold_set(0, "y0", [false, true, false]);
    let out = follow(&study)?;
    let moved = &out.frames[out.frames.len() - 1].bodies[0].displacement;
    let nodes = study.bodies[0].mesh.nodes.iter().zip(moved.chunks_exact(3));
    let (mut length, mut radius) = (0.0f64, 0.0f64);
    for (x, u) in nodes {
        length = length.max(x[2] + u[2]);
        radius = radius.max((x[0] + u[0]).hypot(x[1] + u[1]));
    }
    Ok(measured(&study, vec![length, radius, balance(&out)]))
}
