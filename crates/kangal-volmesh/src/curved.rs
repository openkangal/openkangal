// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tet10 mid-side nodes on the exact geometry. Design:
//! `docs/design/simulation-core.md`.
//!
//! A mid-side node of a segment goes to the curve at the parameter midpoint,
//! one of a skin edge to its face's surface, any other to the chord
//! midpoint. Curving can fold an element where curvature is high compared
//! with the element size: [`crate::untangle`] puts those right.

use crate::delaunay::NONE;
use crate::mesher::Mesher;
use crate::NodeOn;
use glam::DVec3;

impl Mesher<'_> {
    /// The mid-side node of edge `key` (vertex ids) on the exact geometry.
    pub(crate) fn mid_point(&self, key: (u32, u32), mid: DVec3) -> (DVec3, NodeOn) {
        let len = self.pt(key.0).distance(self.pt(key.1));
        if let Some(&s) = self.seg_key.get(&key) {
            let seg = self.segs[s as usize];
            let p = self.along_segment(&seg, 0.5 * (seg.t[0] + seg.t[1]));
            if p.is_finite() && p.distance(mid) < 0.5 * len {
                return (p, NodeOn::Edge(seg.edge as usize));
            }
            return (mid, NodeOn::Edge(seg.edge as usize));
        }
        if let Some(subs) = self.edges.get(&key) {
            if subs[0] != NONE {
                let f = self.subs[subs[0] as usize].face;
                let bend = self.bend(key);
                let on = if bend == DVec3::ZERO {
                    let ends = [self.pt(key.0), self.pt(key.1)];
                    self.project_middle(f, ends, 0.5 * len)
                } else {
                    self.project_face(f, mid + bend, 0.5 * len)
                };
                let [a, b] = self.off_face(f, [key.0, key.1]);
                return (on + (a + b) * 0.5, NodeOn::Face(f as usize));
            }
        }
        (mid + self.bend(key), NodeOn::Interior)
    }

    /// How far the edge of a face that `key` follows is bent, in the middle.
    fn bend(&self, key: (u32, u32)) -> DVec3 {
        let Some(&top) = self.follows.get(&key) else {
            return DVec3::ZERO;
        };
        let mid = (self.pt(top.0) + self.pt(top.1)) * 0.5;
        self.mid_point(top, mid).0 - mid
    }
}
