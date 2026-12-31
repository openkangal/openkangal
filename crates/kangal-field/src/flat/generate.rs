// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even meshes of simple slices, so that engines can be checked on known
//! problems.

use super::FlatMesh;

/// A grid between rising coordinates, two triangles in each cell, with the
/// lines `x0 x1 y0 y1` on its sides. `body` tells the body of the cell at
/// `[i, j]`.
pub fn rectangle(xs: &[f64], ys: &[f64], body: impl Fn([usize; 2]) -> u32) -> FlatMesh {
    let (nx, ny) = (xs.len(), ys.len());
    let id = |i: usize, j: usize| (i + nx * j) as u32;
    let points: Vec<_> = (ys.iter())
        .flat_map(|y| xs.iter().map(move |x| [*x, *y]))
        .collect();
    let (mut corners, mut bodies) = (Vec::new(), Vec::new());
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let [a, b, c, d] = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
            // The cuts take turns, so that no direction is preferred.
            if (i + j) % 2 == 0 {
                corners.extend([[a, b, c], [a, c, d]]);
            } else {
                corners.extend([[a, b, d], [b, c, d]]);
            }
            bodies.extend([body([i, j]); 2]);
        }
    }
    let up = |i: usize| (0..ny).map(|j| id(i, j)).collect();
    let along = |j: usize| (0..nx).map(|i| id(i, j)).collect();
    let lines = [
        ("x0".to_string(), up(0)),
        ("x1".to_string(), up(nx - 1)),
        ("y0".to_string(), along(0)),
        ("y1".to_string(), along(ny - 1)),
    ];
    FlatMesh::new(&points, &corners, &bodies, &lines).expect("a grid is a good mesh")
}
