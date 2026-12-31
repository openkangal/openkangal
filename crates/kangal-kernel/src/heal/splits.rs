// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps along part of an edge (docs/design/join.md): where the corner of one
//! face lies beside the middle of another face's edge and an edge runs on
//! from it along that one, the longer edge is cut there, so that the
//! stretches beside each other can be made one.

use super::SAMPLES;
use crate::brep::{Edge, EdgeId, FaceId, Solid, VertexId};
use crate::sew::snap::nearest_on;
use crate::sew::split_edge;
use glam::DVec3;

/// An edge must run along the other for this many merging distances beyond
/// the corner (or to its own end).
const RUN: f64 = 10.0;

/// A box round `edge`, wide enough for what bulges between its samples.
fn reach(edge: &Edge) -> (DVec3, DVec3) {
    let at = |k: usize| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / SAMPLES as f64);
    let points: Vec<DVec3> = (0..=SAMPLES).map(at).collect();
    let step = points
        .windows(2)
        .map(|w| w[0].distance(w[1]))
        .fold(0.0, f64::max);
    let lo = points.iter().copied().fold(points[0], DVec3::min);
    let hi = points.iter().copied().fold(points[0], DVec3::max);
    (lo - step, hi + step)
}

/// Does `edge`, from its end at `p` on, stay within `d` of `other`?
fn runs_along(edge: &Edge, from_start: bool, other: &Edge, d: f64) -> bool {
    let at = |x: f64| {
        let x = if from_start { x } else { 1.0 - x };
        edge.eval(edge.t0 + (edge.t1 - edge.t0) * x)
    };
    let p = at(0.0);
    let mut x = 1.0 / SAMPLES as f64;
    // The sample is brought within reach of the corner first.
    while p.distance(at(x)) > 2.0 * RUN * d && x > 1e-9 {
        x *= 0.5;
    }
    let q = at(x);
    let foot = nearest_on(other, q);
    let ends = [other.eval(other.t0), other.eval(other.t1)];
    // Past the end of the other edge it says nothing.
    foot.distance(q) <= d && ends.iter().all(|e| e.distance(foot) > 1e-3 * d)
}

/// Cuts the free edges of `s` where the corner of another face lies beside
/// them within `d` and an edge goes on along them. `origins` gains an entry
/// for every new edge: that of the edge cut.
pub(super) fn split(s: &mut Solid, origins: &mut Vec<(usize, EdgeId)>, d: f64) {
    let free = s.free_edges();
    let face_of: Vec<Option<FaceId>> = free
        .iter()
        .map(|&e| s.edge_faces(e).first().copied())
        .collect();
    let boxes: Vec<(DVec3, DVec3)> = free.iter().map(|&e| reach(&s.edges[e])).collect();
    // The ends of free edges, with the face they belong to.
    let corners: Vec<(DVec3, EdgeId, bool, Option<FaceId>)> = free
        .iter()
        .zip(&face_of)
        .flat_map(|(&e, &f)| {
            let edge = &s.edges[e];
            [
                (s.vertices[edge.start], e, true, f),
                (s.vertices[edge.end], e, false, f),
            ]
        })
        .collect();
    let mut cuts: Vec<(EdgeId, Vec<(f64, DVec3)>)> = Vec::new();
    for ((&e, &f), &(lo, hi)) in free.iter().zip(&face_of).zip(&boxes) {
        let edge = &s.edges[e];
        let ends = [s.vertices[edge.start], s.vertices[edge.end]];
        let mut at: Vec<(f64, DVec3)> = Vec::new();
        for &(p, other, from_start, g) in &corners {
            if g == f || p.cmplt(lo - d).any() || p.cmpgt(hi + d).any() {
                continue;
            }
            if ends.iter().any(|q| q.distance(p) <= d) {
                continue;
            }
            let t = edge.curve.project_in(p, edge.t0, edge.t1);
            let q = edge.eval(t);
            let inside = t > edge.t0 && t < edge.t1 && ends.iter().all(|x| x.distance(q) > d);
            if !inside || q.distance(p) > d {
                continue;
            }
            if runs_along(&s.edges[other], from_start, edge, d) {
                at.push((t, q));
            }
        }
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.dedup_by(|a, b| a.1.distance(b.1) <= d);
        if !at.is_empty() {
            cuts.push((e, at));
        }
    }
    for (e, at) in cuts {
        // From the far end: the edge itself keeps what lies before the cut.
        for (t, q) in at.into_iter().rev() {
            let v: VertexId = s.vertices.len();
            s.vertices.push(q);
            split_edge(s, origins, e, t, v);
        }
    }
}
