// SPDX-License-Identifier: AGPL-3.0-or-later
//! NAFEMS LE10, a quarter of a thick plate between two ellipses: the inner one
//! with half axes 2 and 1 m, the outer one 3.25 and 2.75 m, 0.6 m thick, a
//! pressure of 1 MPa on top. The planes of symmetry slide, the outer face
//! cannot move sideways, and only its middle line is held up and down.
//!
//! A support on a line gives way without end as the elements get smaller, so
//! the stress does not settle on any mesh. An independent program with the
//! same parabolic elements in two layers gave -5.32, -5.38, -5.47 and -5.53
//! MPa with 6, 8, 12 and 16 cells between the ellipses. The target of the
//! benchmark is that of a coarse regular grid, and so are the grids here; a
//! finer one is no better.

use super::with_steel;
use crate::engine::{solve as solve_fe, POISSON, YOUNG};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_fe::{Load, Material, Restraint};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{Mesh, TET_FACES};
use std::f64::consts::FRAC_PI_2;

const INNER: [f64; 2] = [2_000.0, 1_000.0];
const OUTER: [f64; 2] = [3_250.0, 2_750.0];
const THICK: f64 = 600.0;
const PRESSURE: f64 = 1.0;
const LAYERS: usize = 2;

pub fn problem() -> Problem {
    Problem {
        id: "nafems-le10",
        title: "Thick elliptic plate under pressure",
        physics: Physics::Static,
        about: "NAFEMS LE10: a quarter of a thick elliptic plate with an elliptic hole, pressure on top, held along the middle line of its outer face. Two layers of elements; the support on a line gives way more on finer grids, so the stress does not settle and only these grids are held against the target.",
        source: Source::Benchmark("NAFEMS LE10"),
        inputs: with_steel(vec![
            Input::new("half axis of the hole along x", INNER[0], "mm"),
            Input::new("half axis of the hole along y", INNER[1], "mm"),
            Input::new("half axis of the plate along x", OUTER[0], "mm"),
            Input::new("half axis of the plate along y", OUTER[1], "mm"),
            Input::new("thickness", THICK, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
        ]),
        checks: vec![Check::theory("stress yy at point D", "MPa", -5.38, 0.02)],
        status: Status::Solved(Method {
            // 6 and 8 cells between the ellipses.
            sizes: &[1_250.0 / 6.0, 156.25],
            judged_from: 0,
            solve,
        }),
    }
}

/// The unit cube (between the ellipses, around, up) as the plate.
fn placed([across, around, up]: [f64; 3]) -> [f64; 3] {
    let (sin, cos) = (around * FRAC_PI_2).sin_cos();
    let axis = |k: usize| INNER[k] + across * (OUTER[k] - INNER[k]);
    [axis(0) * cos, axis(1) * sin, THICK * up]
}

/// Cells of `size` between the ellipses, half as many again around.
fn grid(size: f64) -> Mesh {
    let across = ((OUTER[0] - INNER[0]) / size).round().max(1.0) as usize;
    let cells = [across, 3 * across / 2, LAYERS];
    let [x, y, z] = cells.map(|n| linspace(0.0, 1.0, n));
    box_tet4(&x, &y, &z).to_tet10()
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let unit = grid(size);
    let steel = Material {
        e: YOUNG,
        nu: POISSON,
    };
    let mut problem = kangal_fe::Problem::new(steel);
    let mut hold = |node: u32, dof: u8| {
        problem.restraints.push(Restraint {
            node,
            dof,
            value: 0.0,
        });
    };
    for (n, p) in (0u32..).zip(&unit.nodes) {
        let rim = near(p[0], 1.0);
        if rim || near(p[1], 1.0) {
            hold(n, 0);
        }
        if rim || near(p[1], 0.0) {
            hold(n, 1);
        }
        if rim && near(p[2], 0.5) {
            hold(n, 2);
        }
    }
    let top = |&(e, f): &(usize, usize)| {
        let c = unit.blocks[0].element(e);
        (TET_FACES[f].iter()).all(|&i| near(unit.nodes[c[i] as usize][2], 1.0))
    };
    for (element, face) in unit.boundary_faces(0).into_iter().filter(top) {
        problem.loads.push(Load::Pressure {
            element,
            face,
            pressure: PRESSURE,
        });
    }
    let mut mesh = unit.clone();
    mesh.map_nodes(placed);
    let (f, _) = solve_fe(&mesh, &problem)?;
    let d = DVec3::new(INNER[0], 0.0, THICK);
    let stress = mean(&f, "point D", |p| p.distance(d) < 1e-6, |i| f.stress[i][1])?;
    Ok(f.run(vec![stress]))
}
