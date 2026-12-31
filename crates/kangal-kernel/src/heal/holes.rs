// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces with holes that have to change (docs/design/join.md): the outline
//! is filled as that of any other face, and the edges of the holes are laid
//! onto the new surface. The faces beside those edges follow.

use super::{holds, samples, through};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::Curve;
use crate::sew::JoinError;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::sync::Arc;

/// The most points a hole's edge is laid through.
const MOST: usize = 2048;

/// Lays the edges of the holes of face `f` onto `surface`. `twin` gives the
/// edge that runs where another one does (a gap closed) and whether it runs
/// the other way; `still` marks the edges that must not move, `origins` the
/// elements they come from. Returns the faces to look at again.
pub(super) fn follow(
    s: &mut Solid,
    f: FaceId,
    surface: &Surface,
    twin: &[Option<(EdgeId, bool)>],
    still: &[bool],
    origins: &[(usize, EdgeId)],
) -> Result<Vec<FaceId>, JoinError> {
    let off = |p: DVec3| surface.distance(p) > tol::LINEAR;
    let mut edges: Vec<EdgeId> = (s.faces[f].loops.iter().skip(1).flatten())
        .map(|ce| ce.edge)
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges.retain(|&e| samples(&s.edges[e]).into_iter().any(off));
    if edges.is_empty() {
        return Ok(Vec::new());
    }
    let unhealable = || JoinError::Unhealable { gap: 0.0 };
    let frozen = |e: EdgeId| JoinError::Frozen {
        index: origins[e].0,
    };
    let old = s.clone();
    // The corners first, then the edges between them.
    for &e in &edges {
        for v in [old.edges[e].start, old.edges[e].end] {
            s.vertices[v] = surface.closest(old.vertices[v]).1;
        }
    }
    let mut touched = vec![false; s.edges.len()];
    for &e in &edges {
        if touched[e] {
            continue;
        }
        if let Some(x) = [Some(e), twin[e].map(|t| t.0)]
            .into_iter()
            .flatten()
            .find(|&x| still[x])
        {
            return Err(frozen(x));
        }
        let edge = &old.edges[e];
        let (p0, p1) = (s.vertices[edge.start], s.vertices[edge.end]);
        let (curve, range) = laid(edge, surface, p0, p1).ok_or_else(unhealable)?;
        if let Some((o, back)) = twin[e] {
            let (c, r) = if back {
                curve.reversed_over(range)
            } else {
                (curve.clone(), range)
            };
            let other = &mut s.edges[o];
            (other.curve, other.t0, other.t1) = (c, r[0], r[1]);
            touched[o] = true;
        }
        let edge = &mut s.edges[e];
        (edge.curve, edge.t0, edge.t1) = (curve, range[0], range[1]);
        touched[e] = true;
    }
    // Every other edge that ends at a moved corner goes with it.
    for e in 0..s.edges.len() {
        let edge = &old.edges[e];
        let d0 = s.vertices[edge.start] - old.vertices[edge.start];
        let d1 = s.vertices[edge.end] - old.vertices[edge.end];
        if touched[e] || (d0.length() <= tol::LINEAR && d1.length() <= tol::LINEAR) {
            continue;
        }
        if still[e] {
            return Err(frozen(e));
        }
        let (curve, range) = super::bent(edge, d0, d1)?;
        let edge = &mut s.edges[e];
        (edge.curve, edge.t0, edge.t1) = (curve, range[0], range[1]);
        touched[e] = true;
    }
    let mut again: Vec<FaceId> = (0..s.edges.len())
        .filter(|&e| touched[e])
        .flat_map(|e| s.edge_faces(e))
        .filter(|&g| g != f && !holds(s, g, &s.faces[g].surface))
        .collect();
    again.sort_unstable();
    again.dedup();
    Ok(again)
}

/// `edge` laid onto `surface` between `p0` and `p1`.
fn laid(
    edge: &crate::brep::Edge,
    surface: &Surface,
    p0: DVec3,
    p1: DVec3,
) -> Option<(Curve, [f64; 2])> {
    let foot = |x: f64| {
        surface
            .closest(edge.eval(edge.t0 + (edge.t1 - edge.t0) * x))
            .1
    };
    let on = |c: &Curve, r: [f64; 2], n: usize| {
        (0..n).all(|k| {
            let x = (k as f64 + 0.5) / n as f64;
            surface.distance(c.eval(r[0] + (r[1] - r[0]) * x)) <= 0.5 * tol::LINEAR
        })
    };
    if matches!(edge.curve, Curve::Line(_)) {
        let (c, r) = through(&[p0, p1], p0, p1, true).ok()?;
        if on(&c, r, super::SAMPLES) {
            return Some((c, r));
        }
    }
    let ring = edge.start == edge.end;
    let mut n = super::SAMPLES;
    while n <= MOST {
        let mut points: Vec<DVec3> = (0..=n).map(|k| foot(k as f64 / n as f64)).collect();
        points[0] = p0;
        points[n] = p1;
        if ring {
            points.pop();
        }
        let options = Interpolation {
            closed: ring,
            ..Interpolation::default()
        };
        let c = BsplineCurve::interpolate(&points, &options).ok()?;
        let r = c.domain();
        let c = Curve::Bspline(Arc::new(c));
        if on(&c, r, n) {
            return Some((c, r));
        }
        n *= 2;
    }
    None
}
