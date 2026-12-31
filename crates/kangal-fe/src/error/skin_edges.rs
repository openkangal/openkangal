// SPDX-License-Identifier: AGPL-3.0-or-later
//! The edges of the skin of a volume mesh with the angle of the material at
//! them, read off its faces alone. A parabolic face counts with its curve, so
//! a hole has no sharp edge however few elements go round it.

use super::{cross, dot, sub};
use std::collections::BTreeMap;

/// A face of an element on the skin, seen from outside against the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinFace {
    pub corners: [u32; 3],
    /// Of a parabolic element: the nodes in the middle of its edges, from
    /// the first corner to the second and on.
    pub middles: Option<[u32; 3]>,
}

/// An edge at which two faces of the skin meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinEdge {
    pub nodes: [u32; 2],
    /// The angle of the material: 180 on a flat surface, more in an inner
    /// corner.
    pub degrees: f64,
    /// The faces, by their place in the list.
    pub faces: [usize; 2],
}

/// A face at one of its edges.
pub(super) struct Side {
    pub(super) face: usize,
    normal: [f64; 3],
    /// From the edge into the face.
    into: [f64; 3],
}

pub(super) type Edges = BTreeMap<[u32; 2], Vec<Side>>;

pub(super) fn sides(nodes: &[[f64; 3]], faces: &[SkinFace]) -> Edges {
    let mut out = Edges::new();
    for (face, f) in faces.iter().enumerate() {
        let x = f.corners.map(|n| nodes[n as usize]);
        let middle = |k: usize| match f.middles {
            Some(m) => nodes[m[k] as usize],
            None => {
                let (p, q) = (x[k], x[(k + 1) % 3]);
                [0, 1, 2].map(|i| 0.5 * (p[i] + q[i]))
            }
        };
        for k in 0..3 {
            let (next, last) = ((k + 1) % 3, (k + 2) % 3);
            // Tangents of the parabolic face in the middle of this edge:
            // along it, and from it towards the third corner.
            let along = sub(x[next], x[k]);
            let (ab, bc, ca) = (middle(k), middle(next), middle(last));
            let slant = [0, 1, 2].map(|i| 2.0 * (bc[i] + ca[i] - ab[i]) - x[k][i] - x[last][i]);
            let into = [0, 1, 2].map(|i| slant[i] - 0.5 * along[i]);
            let (i, j) = (f.corners[k], f.corners[next]);
            out.entry([i.min(j), i.max(j)]).or_default().push(Side {
                face,
                normal: cross(along, slant),
                into,
            });
        }
    }
    out
}

/// The angle of the material between two faces, degrees; `None` when one of
/// them has no area.
pub(super) fn degrees(p: &Side, q: &Side) -> Option<f64> {
    let size = (dot(p.normal, p.normal) * dot(q.normal, q.normal)).sqrt();
    if !(size > 0.0) {
        return None;
    }
    let cos = (dot(p.normal, q.normal) / size).clamp(-1.0, 1.0);
    let turn = cos.acos().to_degrees();
    // In an inner corner the second face rises above the first.
    let rises = dot(q.normal, p.into) > 0.0;
    Some(if rises { 180.0 + turn } else { 180.0 - turn })
}

/// The edges of a skin at which just two faces meet.
pub fn skin_edges(nodes: &[[f64; 3]], faces: &[SkinFace]) -> Vec<SkinEdge> {
    let edge = |(nodes, sides): ([u32; 2], Vec<Side>)| {
        let [p, q] = sides.as_slice() else {
            return None;
        };
        Some(SkinEdge {
            nodes,
            degrees: degrees(p, q)?,
            faces: [p.face, q.face],
        })
    };
    sides(nodes, faces).into_iter().filter_map(edge).collect()
}
