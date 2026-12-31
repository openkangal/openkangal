// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solution on voxels read at points of the surface, for a picture.

use glam::DVec3;
use kangal_topology::elastic::{Displacements, Matrix6, Model, Solver};
use kangal_voxel::Dense;

/// The displacement (mm) and the stress (MPa: xx, yy, zz, yz, xz, xy) at each
/// point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtPoints {
    pub displacement: Vec<DVec3>,
    pub stress: Vec<[f64; 6]>,
}

/// Reads `u`, a solution of `solver`, at `points` on the surface of the part
/// `density`; only voxels at least half full are asked.
pub fn at_points(
    model: &Model,
    solver: &Solver,
    u: &Displacements,
    density: &Dense<f32>,
    material: Matrix6,
    points: &[DVec3],
) -> AtPoints {
    let full = |e: usize| density.values()[e] >= 0.5;
    let stresses = solver.stresses(u, |e| full(e).then_some(material));
    let frame = density.frame();
    let mut out = AtPoints::default();
    for p in points {
        let near = around(frame, *p, full);
        let (mut moved, mut stress, mut whole) = (DVec3::ZERO, [0.0; 6], 0.0);
        for (e, part) in near {
            whole += part;
            for (o, s) in stress.iter_mut().zip(&stresses.values[e]) {
                *o += part * f64::from(*s);
            }
            moved += part * inside(model, solver, u, e, *p);
        }
        if whole > 0.0 {
            moved /= whole;
            stress = stress.map(|s| s / whole);
        }
        out.displacement.push(moved);
        out.stress.push(stress);
    }
    out
}

/// The voxels `takes` accepts around `p`, the near ones with the most weight.
fn around(
    frame: &kangal_voxel::Frame,
    p: DVec3,
    takes: impl Fn(usize) -> bool,
) -> Vec<(usize, f64)> {
    let at = frame.local(p);
    let middle = at.round();
    let mut out = Vec::new();
    for n in 0..27 {
        let step = DVec3::new((n % 3) as f64, (n / 3 % 3) as f64, (n / 9) as f64) - DVec3::ONE;
        let c = middle + step;
        let dims = frame.dims.map(|d| d as f64);
        if c.to_array()
            .iter()
            .zip(dims)
            .any(|(v, d)| *v < 0.0 || *v >= d)
        {
            continue;
        }
        let e = frame.index(c.to_array().map(|v| v as usize));
        // Farther than the corner of the block it counts nothing.
        let part = 1.0 - (c - at).length() / 2.6;
        if part > 0.0 && takes(e) {
            out.push((e, part));
        }
    }
    out
}

/// The displacement of voxel `e` carried on to `p`, up to half a voxel past
/// its sides.
fn inside(model: &Model, solver: &Solver, u: &Displacements, e: usize, p: DVec3) -> DVec3 {
    let frame = &model.frame;
    let r = (p - frame.centre(frame.cube(e))) / frame.cell + DVec3::splat(0.5);
    let r = r.clamp(DVec3::splat(-0.5), DVec3::splat(1.5));
    let corners = model.corner_nodes(e).into_iter().enumerate();
    corners
        .map(|(a, node)| {
            let along = |bit: usize, v: f64| if a >> bit & 1 == 1 { v } else { 1.0 - v };
            let part = along(0, r.x) * along(1, r.y) * along(2, r.z);
            solver.at_node(u, node) * part
        })
        .sum()
}
