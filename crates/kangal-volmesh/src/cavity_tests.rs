// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `cavity`.

use super::*;

/// The second way alone gives a valid triangulation, for points in a tet,
/// on a face and on an edge.
#[test]
fn the_tets_holding_a_point_can_always_be_replaced() {
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::ONE);
    // Corners, a point inside, one on a diagonal of the box (an edge), then
    // points on faces and edges made by those.
    let pts = [
        DVec3::new(0.2, 0.3, 0.4),
        DVec3::splat(0.5),
        DVec3::splat(0.75),
        DVec3::new(0.5, 0.5, 0.75),
        DVec3::new(0.5, 0.25, 0.5),
    ];
    for p in pts {
        let t = d.locate(p, NONE).unwrap();
        let cav = d.holders(p, t).unwrap();
        let v = d.add_point(p);
        d.commit(v, &cav);
        d.validate(false);
    }
    // Every point is still a vertex.
    for v in 8..13 {
        assert!(!d.star(v).is_empty());
    }
}

/// After such insertions the tets are not Delaunay; the usual way must
/// neither lose a vertex nor break the triangulation on them.
#[test]
fn the_usual_way_keeps_every_vertex_of_a_triangulation_that_is_not_delaunay() {
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::ONE);
    let point = |i: u32| {
        let t = f64::from(i);
        DVec3::new(
            (t * 0.618).fract(),
            (t * 0.414).fract(),
            (t * 0.732).fract(),
        )
    };
    for i in 0..60 {
        let p = point(i);
        let t = d.locate(p, NONE).unwrap();
        let cav = if i % 2 == 0 {
            d.holders(p, t).unwrap()
        } else {
            d.cavity(p, t).unwrap()
        };
        let v = d.add_point(p);
        d.commit(v, &cav);
    }
    d.validate(false);
    for v in 8..68 {
        assert!(!d.star(v).is_empty(), "vertex {v} was lost");
    }
}
