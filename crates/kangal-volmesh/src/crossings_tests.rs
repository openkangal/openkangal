// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const FLAT: [[f64; 3]; 3] = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]];

fn triangle(p: [[f64; 3]; 3]) -> [DVec3; 3] {
    p.map(DVec3::from)
}

#[test]
fn triangles_that_go_through_each_other_cross() {
    let flat = triangle(FLAT);
    let through = triangle([[1.0, 1.0, -1.0], [1.0, 1.0, 1.0], [9.0, 9.0, 0.0]]);
    assert!(cross(&flat, &through) && cross(&through, &flat));
    // One corner in common, the side across goes through.
    let fan = triangle([[0.0, 0.0, 0.0], [2.0, 1.0, 1.0], [1.0, 2.0, -1.0]]);
    assert!(cross(&flat, &fan));
}

#[test]
fn neighbours_and_triangles_apart_do_not() {
    let flat = triangle(FLAT);
    for other in [
        // A common side, a common corner, above, beside.
        [[4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 2.0]],
        [[0.0, 0.0, 0.0], [-1.0, 0.0, 1.0], [0.0, -1.0, -1.0]],
        [[0.0, 0.0, 1.0], [4.0, 0.0, 1.0], [0.0, 4.0, 1.0]],
        [[5.0, 5.0, -1.0], [5.0, 5.0, 1.0], [9.0, 9.0, 0.0]],
    ] {
        assert!(!cross(&flat, &triangle(other)), "{other:?}");
    }
}
