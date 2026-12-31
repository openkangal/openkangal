// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the nearest point on flat and curved triangles.

use crate::nearest::{on_triangle, CurvedTriangle};
use crate::shape::length;
use crate::sub;

fn close(a: &[f64; 3], b: &[f64; 3], tol: f64) {
    assert!(length(sub(*a, *b)) <= tol, "{a:?} is not {b:?}");
}

#[test]
fn flat_triangle_inside_edge_and_corner() {
    let t = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
    close(&on_triangle([1.0, 2.0, 5.0], &t), &[0.25, 0.25, 0.5], 1e-14);
    // Below the edge 01 and beyond the long edge.
    close(
        &on_triangle([1.0, -3.0, 2.0], &t),
        &[0.75, 0.25, 0.0],
        1e-14,
    );
    close(&on_triangle([4.0, 4.0, 1.0], &t), &[0.0, 0.5, 0.5], 1e-14);
    close(&on_triangle([-3.0, -1.0, 0.0], &t), &[1.0, 0.0, 0.0], 1e-14);
    // A triangle without area is its longest side.
    let flat = [[0.0; 3], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    close(
        &on_triangle([1.5, 1.0, 0.0], &flat),
        &[0.25, 0.75, 0.0],
        1e-14,
    );
}

/// The surface `z = -0.2 x²`, which six nodes represent exactly.
fn arch() -> CurvedTriangle {
    let at = |x: f64, y: f64| [x, y, -0.2 * x * x];
    CurvedTriangle {
        c: [at(-1.0, 0.0), at(1.0, 0.0), at(0.0, 2.0)],
        m: [at(0.0, 0.0), at(0.5, 1.0), at(-0.5, 1.0)],
    }
}

#[test]
fn curved_triangle_on_its_ridge() {
    let l = arch().nearest([0.0, 0.7, 1.0]);
    close(&l, &[0.325, 0.325, 0.35], 1e-6);
}

#[test]
fn curved_triangle_along_a_normal() {
    let t = arch();
    let (x, y) = (0.3, 0.5);
    let foot = [x, y, -0.2 * x * x];
    let n = [0.4 * x, 0.0, 1.0];
    let p: [f64; 3] = std::array::from_fn(|k| foot[k] + 0.5 * n[k] / length(n));
    let q = t.position(&t.nearest(p));
    close(&q, &foot, 1e-6);
    assert!((length(sub(p, q)) - 0.5).abs() < 1e-12);
}
