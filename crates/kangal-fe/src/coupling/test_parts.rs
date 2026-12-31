// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes for the tests of the connections. Design:
//! `docs/design/mesh-connections.md`.

use super::vec3::{cross, sub, V3};
use crate::{Material, Problem, Solution};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{ElementBlock, ElementType, Mesh, TET_FACES};

pub const SOFT: Material = Material { e: 1000.0, nu: 0.3 };

/// A block of `n` cells between two corners with the side sets
/// `x0 x1 y0 y1 z0 z1`.
pub fn block(lo: V3, hi: V3, n: [usize; 3], quadratic: bool) -> Mesh {
    let [x, y, z] = [0, 1, 2].map(|k| linspace(lo[k], hi[k], n[k]));
    finish(box_tet4(&x, &y, &z), lo, hi, quadratic)
}

/// A square tube along z: outer half width 10, a square hole of half
/// width 4. `fine` adds a row of cells in the wall. The nodes on the axis
/// stay in the mesh without an element.
pub fn tube(z0: f64, z1: f64, fine: bool, quadratic: bool) -> Mesh {
    let across: &[f64] = if fine {
        &[-10.0, -7.0, -4.0, 0.0, 4.0, 7.0, 10.0]
    } else {
        &[-10.0, -4.0, 0.0, 4.0, 10.0]
    };
    let mut mesh = box_tet4(across, across, &linspace(z0, z1, 2));
    let mut conn = Vec::new();
    for e in 0..mesh.blocks[0].len() {
        let c = mesh.blocks[0].element(e);
        let middle = |k: usize| c.iter().map(|&n| mesh.nodes[n as usize][k]).sum::<f64>() / 4.0;
        if middle(0).abs() > 4.0 || middle(1).abs() > 4.0 {
            conn.extend_from_slice(c);
        }
    }
    mesh.blocks[0] = ElementBlock {
        ty: ElementType::Tet4,
        conn,
    };
    finish(mesh, [-10.0, -10.0, z0], [10.0, 10.0, z1], quadratic)
}

fn finish(mut mesh: Mesh, lo: V3, hi: V3, quadratic: bool) -> Mesh {
    for k in 0..3 {
        for (end, at) in [("0", lo[k]), ("1", hi[k])] {
            let name = format!("{}{end}", ["x", "y", "z"][k]);
            side_set(&mut mesh, &name, |p| (p[k] - at).abs() < 1e-9);
        }
    }
    if quadratic {
        mesh = mesh.to_tet10();
    }
    mesh
}

/// Names the boundary faces whose corners all satisfy `on`.
pub fn side_set(mesh: &mut Mesh, name: &str, on: impl Fn(V3) -> bool) {
    let mut set = Vec::new();
    for (e, f) in mesh.boundary_faces(0) {
        let c = mesh.blocks[0].element(e);
        if TET_FACES[f].iter().all(|&i| on(mesh.nodes[c[i] as usize])) {
            set.push((e as u32, f as u8));
        }
    }
    mesh.side_sets.insert(name.to_string(), set);
}

/// Holds the normal displacement of the faces `x0`, `y0`.
pub fn symmetry(problem: &mut Problem, mesh: &Mesh) {
    problem
        .restrain_set(mesh, "x0", [true, false, false], 0.0)
        .unwrap();
    problem
        .restrain_set(mesh, "y0", [false, true, false], 0.0)
        .unwrap();
}

/// Force and moment about the origin of the reactions of a body.
pub fn reaction(mesh: &Mesh, solution: &Solution) -> (V3, V3) {
    let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
    for (p, r) in mesh.nodes.iter().zip(solution.reaction.chunks(3)) {
        let r = [r[0], r[1], r[2]];
        let m = cross(*p, r);
        for k in 0..3 {
            force[k] += r[k];
            moment[k] += m[k];
        }
    }
    (force, moment)
}

/// Asserts `|a - b| <= tol` for each component.
#[track_caller]
pub fn close(a: V3, b: V3, tol: f64) {
    let d = sub(a, b);
    assert!(d.iter().all(|x| x.abs() <= tol), "{a:?} is not {b:?}");
}
