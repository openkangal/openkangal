// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangles of one face, asked what of it is near a place and which way
//! it looks (docs/design/connections.md, "Any other faces"). It spares the
//! exact distance, which is dear on a free-form face such as the flank of a
//! thread.

use crate::body::{Bounds, Corners};
use glam::DVec3;
use kangal_geom::bvh::Bvh;

/// How far a face may lie off one of its triangles, as a part of the longest
/// side. An arc cut into 64 a circle: 0.012.
const BULGE: f64 = 0.05;

/// How far the normal of a face may be from that of its triangle there: 15
/// degrees.
const TURN: f64 = 0.262;

pub(crate) struct Skin {
    tree: Bvh,
    normals: Vec<DVec3>,
}

impl Skin {
    pub fn new(tris: &[Corners]) -> Skin {
        let around = |t: &Corners| -> Bounds {
            let [a, b, c] = *t;
            let side = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let grow = DVec3::splat(BULGE * side);
            (a.min(b).min(c) - grow, a.max(b).max(c) + grow)
        };
        let boxes: Vec<Bounds> = tris.iter().map(around).collect();
        let normal = |t: &Corners| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        Skin {
            tree: Bvh::new(&boxes),
            normals: tris.iter().map(normal).collect(),
        }
    }

    /// Can the face be within `reach` of `p` where its normal is at least
    /// `apart` radians from `n`? What is false is so for sure.
    pub fn may_face(&self, p: DVec3, reach: f64, n: DVec3, apart: f64) -> bool {
        let most = (apart - TURN).cos();
        let r = DVec3::splat(reach);
        let near = self.tree.overlapping(p - r, p + r);
        // A sliver has no normal: it may look any way.
        near.into_iter().any(|k| {
            let own = self.normals[k];
            own == DVec3::ZERO || own.dot(n) <= most
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn a_face_is_asked_by_place_and_by_the_way_it_looks() {
        let flat = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let skin = Skin::new(&[flat]);
        let above = DVec3::new(0.2, 0.2, 0.5);
        let apart = 5.0 * PI / 6.0;
        assert!(skin.may_face(above, 0.6, -DVec3::Z, apart));
        assert!(!skin.may_face(above, 0.6, DVec3::Z, apart));
        assert!(!skin.may_face(above, 0.6, DVec3::X, apart));
        assert!(!skin.may_face(above, 0.3, -DVec3::Z, apart), "too far");
    }
}
