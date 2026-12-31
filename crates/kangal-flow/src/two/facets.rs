// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface as flat pieces, for pictures and for its height.

use super::front::{Plane, NONE};
use super::state::{Room, State};
use glam::DVec3;

/// Shares nearer to nothing or all than this make no picture.
const SEEN: f64 = 0.02;

/// A flat piece of the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Facet {
    /// Its corners in turn, m.
    pub corners: Vec<DVec3>,
    /// Unit, out of the liquid.
    pub normal: DVec3,
    /// The cell of liquid it belongs to.
    pub cell: u32,
}

pub(super) fn facets(room: &Room, s: &State) -> Vec<Facet> {
    let cells = &room.cells;
    let mut out = Vec::new();
    for (c, plane) in s.planes.iter().enumerate() {
        let Some(p) = plane.filter(|_| s.share[c] > SEEN && s.share[c] < 1.0 - SEEN) else {
            continue;
        };
        let corners = cut(&p, room.boxes.size[c]);
        if corners.len() > 2 {
            out.push(Facet {
                corners: corners.iter().map(|q| *q + cells.centre[c]).collect(),
                normal: p.normal,
                cell: c as u32,
            });
        }
    }
    // Between a full cell and an empty one the face itself is the surface.
    for (f, a, b, _) in cells.inner() {
        let full = |c: usize| s.share[c] >= 1.0 - SEEN.max(NONE);
        let empty = |c: usize| s.share[c] <= SEEN.max(NONE);
        let turned = full(b) && empty(a);
        if !(turned || full(a) && empty(b)) {
            continue;
        }
        let across = &room.boxes.face[f];
        let middle = cells.centre[a] + cells.faces[f].start;
        let [u, v] = [0, 1].map(|k| across.ways[k] * (0.5 * across.widths[k]));
        out.push(Facet {
            corners: vec![
                middle - u - v,
                middle + u - v,
                middle + u + v,
                middle - u + v,
            ],
            normal: if turned { -across.unit } else { across.unit },
            cell: if turned { b } else { a } as u32,
        });
    }
    out
}

/// The corners of the plane in a box about the middle, in turn.
fn cut(plane: &Plane, size: DVec3) -> Vec<DVec3> {
    let (u, v) = plane.normal.any_orthonormal_pair();
    let far = size.length();
    let middle = plane.normal * plane.ahead;
    let mut ring: Vec<DVec3> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(a, b)| middle + (u * a + v * b) * far)
        .into();
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let over = |p: &DVec3| p[axis] * sign - 0.5 * size[axis];
            let mut next = Vec::with_capacity(ring.len() + 1);
            for (i, p) in ring.iter().enumerate() {
                let q = &ring[(i + 1) % ring.len()];
                let (a, b) = (over(p), over(q));
                if a <= 0.0 {
                    next.push(*p);
                }
                if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                    next.push(*p + (*q - *p) * (a / (a - b)));
                }
            }
            ring = next;
        }
    }
    ring
}
