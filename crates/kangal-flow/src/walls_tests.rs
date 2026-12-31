// SPDX-License-Identifier: AGPL-3.0-or-later
use super::{Block, Triangles};
use crate::Walls;
use glam::DVec3;

/// A box as twelve triangles with points of their own.
pub(crate) fn box_triangles(b: &Block) -> (Vec<DVec3>, Vec<[u32; 3]>, Vec<u32>) {
    let (mut points, mut triangles, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for side in 0..6 {
        let (axis, high) = (side / 2, side % 2 == 1);
        let at = |i: usize, j: usize| {
            let mut p = b.low;
            p[axis] = if high { b.high[axis] } else { b.low[axis] };
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            p[u] = [b.low[u], b.high[u]][i];
            p[v] = [b.low[v], b.high[v]][j];
            p
        };
        let n = points.len() as u32;
        points.extend([at(0, 0), at(1, 0), at(1, 1), at(0, 1)]);
        for t in [[0, 1, 2], [0, 2, 3]] {
            let mut t = t.map(|i| n + i);
            if !high {
                t.swap(1, 2);
            }
            triangles.push(t);
            faces.push(b.face + side as u32);
        }
    }
    (points, triangles, faces)
}

#[test]
fn triangles_tell_the_side_everywhere_around_a_box() {
    let b = Block {
        low: DVec3::new(-1.0, 0.0, 2.0),
        high: DVec3::new(1.0, 3.0, 2.5),
        face: 7,
    };
    let (p, t, f) = box_triangles(&b);
    let walls = Triangles::new(&p, &t, &f, false).unwrap();
    for i in 0..4000 {
        // Places that fill the room evenly, without chance.
        let part = |g: f64| (0.5 + i as f64 * g).fract();
        let q = DVec3::new(part(0.8191725), part(0.6710436), part(0.5497005));
        let q = DVec3::new(-2.0, -1.0, 1.0) + q * DVec3::new(4.0, 5.0, 2.5);
        let (one, two) = (walls.nearest(q), b.nearest(q));
        assert!((one.distance - two.distance).abs() < 1e-12, "{q}");
        assert!((one.point - two.point).length() < 1e-12 || two.distance < 0.0);
    }
}

#[test]
fn triangles_without_sense_are_refused() {
    assert!(Triangles::new(&[DVec3::ZERO], &[[0, 0, 1]], &[1], false).is_err());
    assert!(Triangles::new(&[], &[], &[], false).is_err());
}
