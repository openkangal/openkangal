// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points of a face keep clear of its curved edges. A piece of an edge is a
//! chord; where the curve bulges into the face, a point put between chord
//! and curve lies outside the face as soon as the piece is split on the
//! exact curve. The triangles there turn over and the boundary recovery
//! splits them for ever. So such a piece is split first (as Ruppert 1995
//! does with every piece a new point comes too close to).
//!
//! Design: `docs/design/mesher-robustness.md`, "Points beside curved edges".

use crate::mesher::Mesher;
use crate::skin::ekey;
use glam::DVec3;
use kangal_geom::curve::Curve;

/// A point keeps this many times the height of the bulge from the chord.
const CLEAR: f64 = 1.5;
/// Pieces shorter than this part of the element size are not split.
const SHORTEST: f64 = 0.01;
/// Triangles looked at around the place of a new point.
const AROUND: usize = 24;

impl Mesher<'_> {
    /// The piece of an edge whose bulge would hold `p`, a new point on skin
    /// edge `(a, b)`.
    pub(crate) fn bulge_at(&self, a: u32, b: u32, p: DVec3) -> Option<u32> {
        let mut near = self.subs_of_edge(a, b);
        let mut next = 0;
        while let Some(&s) = near.get(next) {
            next += 1;
            let v = self.subs[s as usize].v;
            for i in 0..3 {
                let (x, y) = (v[i], v[(i + 1) % 3]);
                if let Some(&piece) = self.seg_key.get(&ekey(x, y)) {
                    if self.bulge_holds(piece, p) {
                        return Some(piece);
                    }
                } else if near.len() < AROUND {
                    for o in self.subs_of_edge(x, y) {
                        if !near.contains(&o) {
                            near.push(o);
                        }
                    }
                }
            }
        }
        None
    }

    fn bulge_holds(&self, piece: u32, p: DVec3) -> bool {
        let seg = self.segs[piece as usize];
        let edge = &self.solid.edges[seg.edge as usize];
        if seg.fixed || matches!(edge.curve, Curve::Line(_)) {
            return false;
        }
        let [a, b] = seg.v.map(|v| self.pt(v));
        let middle = (a + b) * 0.5;
        let bulge = self.along_segment(&seg, 0.5 * (seg.t[0] + seg.t[1])) - middle;
        let (high, long) = (bulge.length(), a.distance(b));
        // A point on the curve itself would have the pieces split for ever.
        if high <= 1e-6 * long || long <= SHORTEST * self.opts.size {
            return false;
        }
        in_bulge(p - middle, (b - a) / long, long, bulge / high, high)
    }
}

/// Is `p`, seen from the middle of a chord `long` along `along`, between it
/// and a curve that rises `high` over it in direction `up`? On a curved face
/// a point beside that plane is clear as well.
fn in_bulge(p: DVec3, along: DVec3, long: f64, up: DVec3, high: f64) -> bool {
    let (x, y) = (p.dot(along), p.dot(up));
    let aside = (p - along * x - up * y).length();
    let near = CLEAR * high;
    (-1e-9 * high..near).contains(&y) && x.abs() < 0.5 * long && aside < near
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_points_between_chord_and_curve_are_in_the_way() {
        let of = |x, y, z| in_bulge(DVec3::new(x, y, z), DVec3::X, 10.0, DVec3::Y, 1.0);
        assert!(of(0.0, 0.5, 0.0) && of(3.0, 1.2, 0.0) && of(0.0, 0.0, 0.0));
        // Beyond the curve, on the other side, past the ends, up a wall.
        assert!(!of(0.0, 1.6, 0.0) && !of(0.0, -0.1, 0.0));
        assert!(!of(5.5, 0.5, 0.0) && !of(0.0, 0.5, 4.0));
    }
}
