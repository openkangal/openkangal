// SPDX-License-Identifier: AGPL-3.0-or-later
//! The patch test: fields every element must reproduce, on a distorted mesh.
//!
//! All surface nodes are moved by a linear field; the inside must follow it
//! and the stress must be constant, `s = l tr(e) 1 + 2 m e` with Lamé's
//! constants. A second field is a small turn and a shift, which must leave no
//! stress. Any element shape must do this to rounding, or refinement does
//! not lead to the right answer.
//!
//! The mesh is a grid of cells split into tetrahedra. Its inner nodes are
//! pushed by up to 0.15 of a cell in each direction (the edge matrix of such
//! a tetrahedron stays diagonally dominant, so none turns over), and for the
//! parabolic elements the whole box is then bent by a quadratic map, which
//! gives truly curved elements. The mesh is made here, not by the mesher,
//! because the point is its bad shape.

use super::with_steel;
use crate::engine::{solve as solve_fe, POISSON, YOUNG};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DMat3, DVec3};
use kangal_fe::{Material, Restraint};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use std::collections::BTreeSet;

const BOX: [f64; 3] = [20.0, 15.0, 10.0];
/// The largest component of the displacement gradient.
const STRAIN: f64 = 1e-3;
/// Only rounding is allowed.
const EXACT: f64 = 1e-9;

pub fn problem() -> Problem {
    Problem {
        id: "patch-test",
        title: "Patch test on a distorted mesh",
        physics: Physics::Static,
        about: "The surface nodes of a box with irregular elements are moved by a linear field, then by a rigid motion. Errors are parts of the largest displacement or stress; the parabolic elements are curved.",
        source: Source::ClosedForm("a linear field has constant stress, a rigid motion none"),
        inputs: with_steel(vec![
            Input::new("length", BOX[0], "mm"),
            Input::new("width", BOX[1], "mm"),
            Input::new("height", BOX[2], "mm"),
            Input::new("largest strain", STRAIN, ""),
        ]),
        checks: vec![
            Check::zero("linear elements: displacement off the field", EXACT),
            Check::zero("linear elements: stress off the constant", EXACT),
            Check::zero("linear elements: stress of a rigid motion", EXACT),
            Check::zero("parabolic elements: displacement off the field", EXACT),
            Check::zero("parabolic elements: stress off the constant", EXACT),
            Check::zero("parabolic elements: stress of a rigid motion", EXACT),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let linear = distorted(size);
    let mut parabolic = linear.to_tet10();
    parabolic.map_nodes(bend);
    let mut values = patch(&linear)?;
    values.extend(patch(&parabolic)?);
    Ok(Run {
        elements: parabolic.blocks[0].len(),
        nodes: parabolic.nodes.len(),
        values,
    })
}

/// The box in cells of about `size`, its inner nodes pushed about.
pub(super) fn distorted(size: f64) -> Mesh {
    let [xs, ys, zs] = BOX.map(|l| linspace(0.0, l, (l / size).round().max(1.0) as usize));
    let mut mesh = box_tet4(&xs, &ys, &zs);
    let outer = surface(&mesh);
    let cell = DVec3::new(xs[1], ys[1], zs[1]);
    for (i, p) in mesh.nodes.iter_mut().enumerate() {
        if outer.contains(&(i as u32)) {
            continue;
        }
        // Three sequences without a pattern, each in -1..1.
        let push = DVec3::new(0.754_877_67, 0.569_840_29, 0.430_159_71)
            .to_array()
            .map(|k| 2.0 * (k * (i as f64 + 1.0)).fract() - 1.0);
        *p = (DVec3::from(*p) + 0.15 * cell * DVec3::from(push)).to_array();
    }
    mesh
}

/// A quadratic map that curves every edge a little.
pub(super) fn bend([x, y, z]: [f64; 3]) -> [f64; 3] {
    let c = 0.05 / BOX[0];
    [x + c * y * z, y + c * x * z, z + c * x * y]
}

fn surface(mesh: &Mesh) -> BTreeSet<u32> {
    mesh.node_sets.values().flatten().copied().collect()
}

/// The errors of the linear field in displacement and stress, and the stress
/// of the rigid motion.
fn patch(mesh: &Mesh) -> Result<Vec<f64>, VerifyError> {
    // Columns: the change of the displacement along x, y and z.
    let gradient = STRAIN
        * DMat3::from_cols(
            DVec3::new(1.0, 0.3, -0.2),
            DVec3::new(0.4, -0.5, 0.1),
            DVec3::new(-0.6, 0.2, 0.7),
        );
    let strain = 0.5 * (gradient + gradient.transpose());
    let trace = strain.x_axis.x + strain.y_axis.y + strain.z_axis.z;
    let shear = YOUNG / (2.0 * (1.0 + POISSON));
    let lame = YOUNG * POISSON / ((1.0 + POISSON) * (1.0 - 2.0 * POISSON));
    let s = lame * trace * DMat3::IDENTITY + 2.0 * shear * strain;
    let want = [
        s.x_axis.x, s.y_axis.y, s.z_axis.z, s.y_axis.z, s.x_axis.z, s.x_axis.y,
    ];
    let scale = want.iter().fold(0.0f64, |m, v| m.max(v.abs()));

    let (nodes, u, stress) = moved(mesh, |p| gradient * p)?;
    let largest = (nodes.iter()).fold(0.0f64, |m, p| m.max((gradient * *p).length()));
    let off_field = (nodes.iter().zip(&u)).fold(0.0f64, |m, (p, u)| {
        m.max(u.distance(gradient * *p) / largest)
    });

    let turn = STRAIN * DVec3::new(0.5, -0.3, 0.8);
    let shift = DVec3::new(0.01, 0.02, -0.03);
    let (_, _, rigid) = moved(mesh, |p| shift + turn.cross(p))?;
    Ok(vec![
        off_field,
        largest_difference(&stress, &want) / scale,
        largest_difference(&rigid, &[0.0; 6]) / scale,
    ])
}

type Moved = (Vec<DVec3>, Vec<DVec3>, Vec<[f64; 6]>);

/// Nodes, displacements and stresses when the surface follows `field`.
fn moved(mesh: &Mesh, field: impl Fn(DVec3) -> DVec3) -> Result<Moved, VerifyError> {
    let mut problem = kangal_fe::Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    for node in surface(mesh) {
        let value = field(DVec3::from(mesh.nodes[node as usize]));
        for dof in 0..3u8 {
            problem.restraints.push(Restraint {
                node,
                dof,
                value: value[dof as usize],
            });
        }
    }
    let (f, _) = solve_fe(mesh, &problem)?;
    Ok((f.nodes, f.displacement, f.stress))
}

fn largest_difference(stress: &[[f64; 6]], from: &[f64; 6]) -> f64 {
    (stress.iter())
        .flat_map(|s| s.iter().zip(from).map(|(a, b)| (a - b).abs()))
        .fold(0.0, f64::max)
}
