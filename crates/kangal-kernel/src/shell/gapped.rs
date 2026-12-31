// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offsets of solids with edges that have a gap (docs/design/shell.md,
//! "Edges with a gap").
//!
//! The faces beside such an edge ([`crate::brep::Edge::gap`]) do not meet in
//! it, so neither do their offsets, and where they run into each other smoothly
//! the line in which they do meet may be far away or nowhere. The new edge is
//! laid between the offsets as the old one lies between the faces: every point
//! of it is moved to where both are nearest, along the directions the faces
//! determine and not along the one they leave open. Its gap is measured
//! afterwards. [`Slack`] says how far off that may be; for a solid without gaps
//! it is the same everywhere.

use super::offset::CLOSE;
use crate::brep::{Edge, EdgeId, Solid, VertexId};
use crate::bspline::BsplineCurve;
use crate::curve::Curve;
use crate::intersect::signed_distance;
use crate::surface::Surface;
use crate::tol;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// How many gaps a new vertex may lie off its faces: the old one lies one off
/// its edge and that one off the face; the rest is what bending adds.
const GAPS: f64 = 2.5;
/// What a new gap is given over the distance measured.
const SPARE: f64 = 1.25;
/// Places along an edge at which its distance is measured, those of the
/// checker of solids among them.
const STEPS: usize = 32;
/// Below this part of the largest eigenvalue a direction counts as open: two
/// normals about 0.03 rad apart. Farther apart, a gap moves the vertex by
/// some thirty times itself at most.
const OPEN: f64 = 2e-4;
/// Steps of the search for a point of an edge: always as many, so that
/// neighbouring points come out beside each other.
const ROUNDS: usize = 8;

/// How far off their faces the vertices and edges of an offset may lie.
pub(super) struct Slack {
    vertices: Vec<f64>,
    edges: Vec<f64>,
}

impl Slack {
    pub fn of(solid: &Solid) -> Slack {
        let mut vertices = vec![CLOSE; solid.vertices.len()];
        let open = |e: &&Edge| e.gap > 0.0;
        for e in solid.edges.iter().filter(open) {
            for v in [e.start, e.end] {
                vertices[v] = vertices[v].max(CLOSE + GAPS * e.reach());
            }
        }
        let of_edge = |e: &Edge| {
            let own = if e.gap > 0.0 { GAPS * e.reach() } else { 0.0 };
            (CLOSE + own).max(vertices[e.start]).max(vertices[e.end])
        };
        let edges = solid.edges.iter().map(of_edge).collect();
        Slack { vertices, edges }
    }

    pub fn vertex(&self, v: VertexId) -> f64 {
        self.vertices[v]
    }

    pub fn edge(&self, e: EdgeId) -> f64 {
        self.edges[e]
    }

    /// Whether edge `e` may keep a gap.
    pub fn is_open(&self, e: EdgeId) -> bool {
        self.edges[e] > CLOSE
    }
}

/// The step that takes a point onto the planes `(normal, distance)`, damped
/// in the direction they leave open: along it the answer goes to nothing
/// evenly, without a jump.
pub(super) fn damped(rows: &[(DVec3, f64)]) -> DVec3 {
    let (mut m, mut b) = (DMat3::ZERO, DVec3::ZERO);
    for &(g, r) in rows {
        m += DMat3::from_cols(g * g.x, g * g.y, g * g.z);
        b += g * r;
    }
    let (values, vectors) = super::offset::eigen_sym(m);
    let most = values.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    if most <= 0.0 {
        return DVec3::ZERO;
    }
    let least = OPEN * most;
    (0..3)
        .map(|k| {
            let v = values[k];
            vectors[k] * (vectors[k].dot(b) * v / (v * v + least * least))
        })
        .sum()
}

/// `p` moved to where all of `surfaces` are nearest.
pub(super) fn between(surfaces: &[&Surface], mut p: DVec3) -> DVec3 {
    for _ in 0..ROUNDS {
        let rows: Vec<(DVec3, f64)> = (surfaces.iter())
            .map(|s| (s.normal(s.project(p)), signed_distance(s, p)))
            .collect();
        p -= damped(&rows);
    }
    p
}

/// The largest distance of `curve` over `range` from the points `ends` at its
/// ends and from both surfaces.
pub(super) fn off(
    curve: &Curve,
    range: [f64; 2],
    ends: [DVec3; 2],
    surfaces: [&Surface; 2],
) -> f64 {
    let at = |k: usize| curve.eval(range[0] + (range[1] - range[0]) * k as f64 / STEPS as f64);
    let apart = at(0).distance(ends[0]).max(at(STEPS).distance(ends[1]));
    (0..=STEPS).fold(apart, |most, k| {
        let p = at(k);
        let d = surfaces.map(|s| signed_distance(s, p).abs());
        // NaN is no distance to be content with.
        if d.iter().any(|d| d.is_nan()) {
            f64::INFINITY
        } else {
            most.max(d[0]).max(d[1])
        }
    })
}

/// The gap of an edge that lies `off` its faces.
pub(super) fn gap(off: f64) -> f64 {
    if off > tol::LINEAR {
        SPARE * off
    } else {
        0.0
    }
}

/// The offset of `edge`, whose faces lay on `old` and moved by `along` to
/// `new`: a curve between the new surfaces from `ends[0]` to `ends[1]`,
/// fitted within a tenth of `slack`. `None` where there is none within it.
pub(super) fn laid_between(
    edge: &Edge,
    old: [&Surface; 2],
    new: [&Surface; 2],
    along: [f64; 2],
    ends: [DVec3; 2],
    slack: f64,
) -> Option<(Curve, [f64; 2])> {
    let moved = |x: f64| {
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * x);
        let row = |k: usize| (old[k].normal(old[k].project(p)), along[k]);
        p + damped(&[row(0), row(1)])
    };
    let closed = edge.is_closed();
    // The new edge is longer or shorter than the old one where the faces at
    // its ends lean: its points are spread from the one new end to the other.
    let drawn = |by: [DVec3; 2], x: f64| by[0].lerp(by[1], if closed { 0.0 } else { x });
    let first = [ends[0] - moved(0.0), ends[1] - moved(1.0)];
    let onto = |x: f64| between(&new, moved(x) + drawn(first, x));
    let last = [ends[0] - onto(0.0), ends[1] - onto(1.0)];
    let f = |x: f64| onto(x) + drawn(last, x);
    let tolerance = (0.1 * slack).max(0.25 * tol::LINEAR);
    let fit = BsplineCurve::approximate(f, 0.0, 1.0, closed, 3, tolerance).ok()?;
    let range = fit.curve.domain();
    let curve = Curve::Bspline(Arc::new(fit.curve));
    (off(&curve, range, ends, new) <= slack).then_some((curve, range))
}
