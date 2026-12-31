// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles joined to squares.

use super::*;

fn net(points: &[[f64; 2]], triangles: &[[u32; 3]]) -> SurfaceMesh {
    SurfaceMesh {
        points: points.iter().map(|p| DVec3::new(p[0], p[1], 0.0)).collect(),
        triangles: triangles.to_vec(),
        ..SurfaceMesh::default()
    }
}

#[test]
fn two_halves_of_a_square_are_joined_and_a_needle_is_not() {
    let square = net(
        &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        &[[0, 1, 2], [0, 2, 3]],
    );
    let cells = paired(&square);
    assert_eq!(cells.len(), 1);
    // Anticlockwise still.
    let first = cells[0].iter().position(|v| *v == 0).unwrap();
    let from_zero: Vec<u32> = (0..4).map(|k| cells[0][(first + k) % 4]).collect();
    assert_eq!(from_zero, [0, 1, 2, 3]);
    let slanted = net(
        &[[0.0, 0.0], [1.0, 0.0], [3.0, 1.0], [2.0, 1.0]],
        &[[0, 1, 2], [0, 2, 3]],
    );
    assert_eq!(paired(&slanted).len(), 2);
}

/// Of a row of triangles each is taken once.
#[test]
fn no_triangle_is_in_two_squares() {
    let strip = net(
        &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 2.0]],
        &[[0, 1, 2], [1, 3, 2], [2, 3, 4]],
    );
    let cells = paired(&strip);
    let corners: usize = cells.iter().map(Vec::len).sum();
    assert_eq!((cells.len(), corners), (2, 7));
}
