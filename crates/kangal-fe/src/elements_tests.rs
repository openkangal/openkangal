// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bricks with 20 nodes: 8 points between neighbours, all 27 when alone or in a row.

use super::*;
use crate::element::stiffness_in;
use crate::Material;
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_linsolve::{Cholesky, Coo};

const STEEL: Material = Material { e: 1000.0, nu: 0.3 };

/// `count` bricks in a row.
fn row(count: usize) -> Mesh {
    plate(count, 1)
}

/// One layer of `long` times `wide` bricks.
fn plate(long: usize, wide: usize) -> Mesh {
    let sides = |count: usize| linspace(0.0, count as f64, count);
    let all = box_mixed(&sides(long), &sides(wide), &sides(1), |_| Cell::Brick);
    all.to_parabolic()
}

/// Can the row be solved with nothing held but the six rigid motions?
fn holds(mesh: &Mesh, alone: impl Fn(usize) -> bool) -> bool {
    let at = |p: [f64; 3]| {
        let near = |x: &[f64; 3]| (0..3).all(|k| (x[k] - p[k]).abs() < 1e-9);
        mesh.nodes.iter().position(near).unwrap()
    };
    let [a, b, c] = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(at);
    let held = [3 * a, 3 * a + 1, 3 * a + 2, 3 * b + 1, 3 * b + 2, 3 * c + 2];
    let size = 3 * mesh.nodes.len();
    let mut number = vec![None; size];
    let free = (0..size).filter(|i| !held.contains(i));
    free.enumerate().for_each(|(to, i)| number[i] = Some(to));
    let mut k = Coo::new(size - 6, size - 6);
    for (e, ty, conn) in mesh.elements() {
        let d = STEEL.d_matrix();
        let own = stiffness_in(ty, &mesh.nodes, conn, &d, alone(e)).unwrap();
        let of = |i: usize| number[3 * conn[i / 3] as usize + i % 3];
        for (i, line) in own.chunks_exact(3 * conn.len()).enumerate() {
            for (j, v) in line.iter().enumerate() {
                if let (Some(i), Some(j)) = (of(i), of(j)) {
                    k.push(i, j, *v);
                }
            }
        }
    }
    let Ok(factor) = Cholesky::factor(&k.to_csr()) else {
        return false;
    };
    // A form without energy that rounding lets through moves without end.
    let push: Vec<f64> = (0..size - 6).map(|i| (i as f64).sin()).collect();
    let u = factor.solve(&push).unwrap();
    kangal_field::largest(u.iter().map(|v| v.abs())) < 1e3
}

#[test]
fn only_neighbours_along_two_directions_save_points() {
    for (mesh, count) in [(row(1), 27), (row(3), 27), (plate(3, 2), 8)] {
        let points = Points::of(&mesh);
        for e in 0..mesh.element_count() {
            assert_eq!(points.rule(e, ElementType::Hex20).len(), count);
        }
    }
}

/// Two bodies in one mesh that do not touch are looked at one by one.
#[test]
fn a_lone_brick_beside_a_plate_is_found() {
    let (mut mesh, other) = (row(1), plate(2, 2));
    let first = mesh.nodes.len() as u32;
    let apart = other.nodes.iter().map(|p| [p[0] + 5.0, p[1], p[2]]);
    mesh.nodes.extend(apart);
    let conn = other.blocks[0].conn.iter().map(|n| n + first);
    mesh.blocks[0].conn.extend(conn);
    let points = Points::of(&mesh);
    assert_eq!([0, 1, 4].map(|e| points.alone(e)), [true, false, false]);
}

/// The forms without energy of bricks with 8 points: they are there in a lone
/// one and in a row, and all 27 points hold them, as neighbours along two
/// directions do.
#[test]
fn bricks_have_only_rigid_motions() {
    let (one, two, four) = (row(1), row(2), plate(2, 2));
    for mesh in [&one, &two] {
        assert!(!holds(mesh, |_| false), "8 points leave false forms");
    }
    for mesh in [&one, &two, &four] {
        let points = Points::of(mesh);
        assert!(holds(mesh, |e| points.alone(e)));
    }
}
