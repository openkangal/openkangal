// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which nodes are below a face.

use super::*;

/// The depth of `p`, whose skin looks down, below a square of 2 by 2 that
/// looks up at z = 0.
fn depth(p: V3) -> Option<f64> {
    let corners = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let x = |n: u32| corners[n as usize];
    let facets = [[0, 1, 2], [0, 2, 3]].into_iter();
    let met = meet(p, [0.0, 0.0, -1.0], facets, &x, 1.0)?;
    assert!(met.under.normal[2] > 0.9, "{:?}", met.under.normal);
    Some(met.under.depth)
}

#[test]
fn a_node_below_a_face_is_met_at_its_depth() {
    for p in [[1.5, 0.5, -0.01], [1.0, 1.0, -0.01], [1.0, 0.0, -0.01]] {
        assert!((depth(p).unwrap() - 0.01).abs() < 1e-12);
    }
    assert!(depth([1.0, 0.5, 0.01]).is_none());
}

/// It is a hundred times further from the edge than it is deep.
#[test]
fn a_node_beside_the_edge_of_a_face_is_not_below_it() {
    assert!(depth([-0.1, 1.0, -0.001]).is_none());
    assert!(depth([-0.1, -0.1, -0.001]).is_none());
    // Edges that lie on each other but for rounding still meet.
    assert!(depth([-1e-9, 1.0, -0.001]).is_some());
}

/// On a corner where facets meet, each of them gives the same spring, however
/// light its other corners are.
#[test]
fn a_node_on_a_corner_has_one_spring() {
    // The node is number 0, the corners are 1 to 5.
    let mass = [2.0, 3.0, 0.1, 5.0, 0.01, 7.0];
    let of = |facet, weights| {
        let meeting = Meeting {
            facet,
            weights,
            under: Under::default(),
        };
        together(&mass, 0, &meeting)
    };
    let one = of([1, 2, 3], [1.0, 0.0, 0.0]);
    assert!((one - 2.0 * 3.0 / 5.0).abs() < 1e-12, "{one}");
    assert_eq!(one, of([5, 1, 4], [0.0, 1.0, 0.0]));
}
