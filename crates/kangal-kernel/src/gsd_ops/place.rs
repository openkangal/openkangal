// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places that stand for a piece of a sheet or curve: a point of it to show
//! and click it by, and how far a point is from it.

use crate::boolean::chart::{interior_uv, metric, FaceChart, Where};
use crate::brep::{Edge, Solid};
use glam::DVec3;

/// A point well inside the widest face of a sheet, or in the middle of the
/// middle edge of a curve. `None` for a body without either.
pub fn point_inside(body: &Solid) -> Option<DVec3> {
    let wide = |f: &usize| {
        let box_ = body.faces[*f].loops.iter().flatten().flat_map(|ce| {
            let e = &body.edges[ce.edge];
            [e.eval(e.t0), e.eval(0.5 * (e.t0 + e.t1))]
        });
        let ends = box_.fold(None, |b: Option<(DVec3, DVec3)>, p| match b {
            None => Some((p, p)),
            Some((lo, hi)) => Some((lo.min(p), hi.max(p))),
        });
        ends.map_or(0.0, |(lo, hi)| hi.distance(lo))
    };
    let mut faces: Vec<usize> = (0..body.faces.len()).collect();
    faces.sort_by(|a, b| wide(b).total_cmp(&wide(a)));
    let inside = faces.into_iter().find_map(|f| {
        let face = &body.faces[f];
        let chart = FaceChart::shared(&body.vertices, &body.edges, face).ok()?;
        let scale = metric(&face.surface, 0.5 * (chart.lo + chart.hi));
        Some(face.surface.eval(interior_uv(&chart.polys, scale)?))
    });
    inside.or_else(|| {
        let edge = body.edges.get(body.edges.len() / 2)?;
        Some(edge.eval(0.5 * (edge.t0 + edge.t1)))
    })
}

/// The distance of `p` from the nearest point of a sheet or curve.
pub fn gap_to(body: &Solid, p: DVec3) -> f64 {
    let to_edge = |e: &Edge| e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p);
    if body.faces.is_empty() {
        return body.edges.iter().map(to_edge).fold(f64::INFINITY, f64::min);
    }
    let to_face = body.faces.iter().map(|face| {
        let chart = FaceChart::shared(&body.vertices, &body.edges, face).ok();
        let (_, foot) = face.surface.closest(p);
        if foot.is_finite() && chart.is_some_and(|c| c.contains(foot) != Where::Out) {
            return foot.distance(p);
        }
        let edges = face.loops.iter().flatten().map(|ce| &body.edges[ce.edge]);
        edges.map(to_edge).fold(f64::INFINITY, f64::min)
    });
    to_face.fold(f64::INFINITY, f64::min)
}
