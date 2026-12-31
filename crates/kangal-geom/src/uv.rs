// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge sampling and face loops in the parameter plane
//! (docs/design/kernel.md §5).
//!
//! A loop is mapped into the `(u, v)` plane of its face's surface by
//! projecting the points of its edges and **unwrapping** periodic parameters
//! continuously along the loop (each `u` is taken modulo the period nearest to
//! the previous one). Seam edges then land on both sides of the domain by
//! themselves, because the loop reaches them from the left or from the right.
//!
//! Poles (sphere poles, cone apex) have no `u`. A loop passing through a pole
//! gets two parameter points there, `(u_in, v_pole)` and `(u_out, v_pole)`,
//! joined by a segment along the pole line. Its direction follows from the
//! loop convention (material on the left): seen in the parameter plane of a
//! face that is not reversed, the loop walks the pole line towards `+u` at a
//! pole at the low end of `v` and towards `-u` at the high end (the other way
//! for reversed faces); `u_out` is the representative of the outgoing
//! parameter that walks that way by more than 0 and at most one period.

use crate::along::Along;
use crate::boolean::chart::on_side;
use crate::brep::{CoEdge, Edge, Face, Solid};
use crate::curve::{nearest_periodic, Curve};
use crate::surface::{PoleSide, Surface};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// A point of a loop in the parameter plane and in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvPoint {
    pub uv: DVec2,
    pub p: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UvError {
    /// The loop has no point that is not a pole.
    OnlyPoles,
    /// Two different poles follow each other.
    AdjacentPoles,
    /// The loop does not close in the parameter plane (it winds around a
    /// periodic direction without a seam, or around a pole without reaching it).
    NotClosed,
}

/// Number of segments for a periodic curve span `span` at `segments` per turn.
pub fn segments_for(span: f64, segments: usize) -> usize {
    ((segments as f64 * span / TAU - 1e-9).ceil() as usize).max(1)
}

/// Fewest segments of a curved edge piece, however short its turn.
const MIN_PIECE_SEGMENTS: usize = 4;

/// Number of segments for a piece of a curved edge (circle, ellipse) of turn
/// `span` at `segments` per turn, and at least [`MIN_PIECE_SEGMENTS`]. A
/// piece sampled by turn angle alone becomes its chord when short, and the
/// chord of an arc that bounds a sliver (a tool entering a face by less than
/// the arc's sagitta, booleans.md §15) is the sliver's other side: the two
/// coincide in the parameter plane and the face walk, the parity tests and
/// the loop orientation cannot tell the sliver from nothing. With `k`
/// segments the polyline is off the arc by at most `1/k²` of the arc's
/// sagitta, however thin the sliver.
pub fn piece_segments(span: f64, segments: usize) -> usize {
    segments_for(span, segments).max(MIN_PIECE_SEGMENTS)
}

/// Points along an edge from its start vertex to its end vertex, both
/// included and exactly equal to the vertex positions. Lines give their two
/// ends; circles and ellipses `segments` points per full turn.
pub fn sample_edge(solid: &Solid, e: &Edge, segments: usize) -> Vec<DVec3> {
    let (start, end) = (solid.vertices[e.start], solid.vertices[e.end]);
    let span = e.t1 - e.t0;
    let mut pts = match &e.curve {
        Curve::Line(_) => vec![start],
        // On both surfaces at every sample (refined skeleton), so both faces
        // of the edge share exact points.
        Curve::Intersection(m) => std::iter::once(start)
            .chain(m.sample_points(e.t0, e.t1, segments).iter().copied())
            .collect(),
        Curve::Circle(c) => {
            // Rotate the start point about the circle normal, so the samples
            // are anchored on the actual vertex.
            let n = piece_segments(span, segments);
            let u = start - c.center;
            let w = c.normal().cross(u);
            std::iter::once(start)
                .chain((1..n).map(|k| {
                    let t = k as f64 / n as f64 * span;
                    c.center + u * t.cos() + w * t.sin()
                }))
                .collect()
        }
        Curve::Ellipse(_) => {
            let n = piece_segments(span, segments);
            std::iter::once(start)
                .chain((1..n).map(|k| e.eval(e.t0 + k as f64 / n as f64 * span)))
                .collect()
        }
        // Knots and turn-angle steps of the 2D curve: deterministic, so the
        // two caps of an extrusion and its side face share their samples.
        Curve::Spline(s) => {
            let ts = s.sample_params(e.t0, e.t1, segments);
            std::iter::once(start)
                .chain(ts[1..ts.len() - 1].iter().map(|&t| s.eval(t)))
                .collect()
        }
        Curve::Bspline(b) => {
            let ts = crate::sweep::sample_params(b, e.t0, e.t1, segments);
            // Where the curve barely moves (a fillet's contact pausing on a
            // corner edge), its tangent is noise and the turn-angle steps
            // bunch up: samples closer than this to the previous one or to
            // the end are left out (the faces on both sides share the rest).
            let gap = 100.0 * tol::LINEAR;
            // So are samples crowding where a fitted curve needed many knots
            // (a contact passing from a line into an arc): next to each
            // other they span triangles too flat to cut off a polygon.
            let crowd = 1e4 * tol::LINEAR;
            let flat = |a: DVec3, p: DVec3, c: DVec3| {
                p.distance(a) <= crowd && (p - a).cross(c - p).length() <= 1e-8
            };
            let mut pts = vec![start];
            for (i, &t) in ts.iter().enumerate().take(ts.len() - 1).skip(1) {
                let p = b.eval(t);
                let last = pts[pts.len() - 1];
                if p.distance(last) > gap
                    && p.distance(end) > gap
                    && !flat(last, p, b.eval(ts[i + 1]))
                {
                    pts.push(p);
                }
            }
            pts
        }
    };
    drop_lost(e, &mut pts, end);
    pts.push(end);
    pts
}

/// Leaves out the points of `pts`, the first at the start vertex of `e`, that
/// are lost beside its vertices ([`Edge::lost_at`]).
pub(crate) fn drop_lost(e: &Edge, pts: &mut Vec<DVec3>, end: DVec3) {
    if e.gap > 0.0 {
        let start = pts[0];
        let mut first = true;
        pts.retain(|&p| std::mem::take(&mut first) || !(e.lost_at(start, p) || e.lost_at(end, p)));
    }
}

/// [`sample_edge`] for every edge of the solid; edges of a face
/// that lie close get samples beside each other ([`crate::close_edges`]).
pub fn edge_samples(solid: &Solid, segments: usize) -> Vec<Vec<DVec3>> {
    let slow = |e: &&Edge| matches!(e.curve, Curve::Intersection(_));
    let slow = solid.edges.iter().filter(slow).take(4).count() > 3;
    let mut samples = crate::parallel::map_if(slow, solid.edges.len(), |e| {
        sample_edge(solid, &solid.edges[e], segments)
    });
    crate::close_edges::part_in_faces(solid, &mut samples);
    samples
}

/// The points of a loop in space, in loop direction; every co-edge
/// contributes its samples without its end point.
pub fn loop_points(lp: &[CoEdge], samples: &[Vec<DVec3>]) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for ce in lp {
        let s = &samples[ce.edge];
        if ce.reversed {
            pts.extend(s.iter().rev().take(s.len() - 1));
        } else {
            pts.extend(&s[..s.len() - 1]);
        }
    }
    pts
}

/// The loop `lp` of `face` as a closed polygon in the parameter plane (the
/// closing point is not repeated). Points keep the exact sample positions, so
/// faces sharing an edge share their boundary points.
pub fn loop_uv(
    face: &Face,
    lp: &[CoEdge],
    samples: &[Vec<DVec3>],
) -> Result<Vec<UvPoint>, UvError> {
    points_uv(&face.surface, face.reversed, &loop_points(lp, samples))
}

/// [`loop_uv`] for a closed polygon of points on `surface`.
pub fn points_uv(
    surface: &Surface,
    reversed: bool,
    pts: &[DVec3],
) -> Result<Vec<UvPoint>, UvError> {
    let n = pts.len();
    let domain = surface.domain();
    let poles: Vec<_> = pts
        .iter()
        .map(|&p| surface.pole_at(p, tol::LINEAR))
        .collect();
    let first = (0..n)
        .find(|&i| poles[i].is_none())
        .ok_or(UvError::OnlyPoles)?;
    let mut out = Vec::with_capacity(n + 4);
    let mut prev: Option<DVec2> = None;
    let mut pending: Option<(f64, PoleSide, DVec3)> = None;
    let mut start = DVec2::ZERO;
    let mut run = Along::new(surface);
    for k in 0..=n {
        let i = (first + k) % n;
        if k < n {
            if let Some(pole) = poles[i] {
                match pending {
                    Some((v, _, _)) if v != pole.v => return Err(UvError::AdjacentPoles),
                    Some(_) => {}
                    None => pending = Some((pole.v, pole.side, pts[i])),
                }
                continue;
            }
        }
        let mut uv = on_side(surface, pts[i], run.project(pts[i]));
        if let Some(prev) = prev {
            match (pending, domain.u_period) {
                (Some((_, side, _)), Some(period)) => {
                    let mut s = if side == PoleSide::Min { 1.0 } else { -1.0 };
                    if reversed {
                        s = -s;
                    }
                    let mut d = (s * (uv.x - prev.x)).rem_euclid(period);
                    if d <= tol::PARAM {
                        d = period;
                    }
                    uv.x = prev.x + s * d;
                }
                (None, Some(period)) => uv.x = nearest_periodic(uv.x, prev.x, period),
                _ => {}
            }
            if let Some(period) = domain.v_period {
                uv.y = nearest_periodic(uv.y, prev.y, period);
            }
        }
        if let Some((v, _, p)) = pending.take() {
            let prev = prev.expect("the first point is not a pole");
            out.push(UvPoint {
                uv: DVec2::new(prev.x, v),
                p,
            });
            out.push(UvPoint {
                uv: DVec2::new(uv.x, v),
                p,
            });
        }
        if k == n {
            if (uv - start).abs().max_element() > tol::CLOSE {
                return Err(UvError::NotClosed);
            }
        } else {
            if k == 0 {
                start = uv;
            }
            out.push(UvPoint { uv, p: pts[i] });
        }
        prev = Some(uv);
    }
    Ok(out)
}

/// Shift every inner loop (`loops[1..]`) by whole periods into the window of
/// the outer loop `loops[0]`. Loops are mapped independently, so on a
/// periodic surface a hole can land one period away from the outer loop
/// around it (e.g. the outer loop of a sphere face with a hole spans
/// `u ∈ [−2π, 0]`, the hole `[0, 2π)`). Each hole goes to the period where a
/// point of it is inside the outer polygon, else nearest its centre.
pub fn align_holes(surface: &Surface, loops: &mut [Vec<UvPoint>]) {
    let dom = surface.domain();
    if loops.len() < 2 || (dom.u_period.is_none() && dom.v_period.is_none()) {
        return;
    }
    let outer: Vec<DVec2> = loops[0].iter().map(|q| q.uv).collect();
    let centre = |l: &[DVec2]| {
        let (lo, hi) = l
            .iter()
            .fold((l[0], l[0]), |(lo, hi), &q| (lo.min(q), hi.max(q)));
        (lo + hi) / 2.0
    };
    let oc = centre(&outer);
    let steps = |p: Option<f64>| -> Vec<f64> {
        p.map_or(vec![0.0], |p| (-2..=2).map(|k| k as f64 * p).collect())
    };
    for hole in loops.iter_mut().skip(1) {
        if hole.len() < 2 {
            continue;
        }
        let pts: Vec<DVec2> = hole.iter().map(|q| q.uv).collect();
        let probe = (pts[0] + pts[1]) / 2.0;
        let hc = centre(&pts);
        let mut best: Option<(bool, f64, DVec2)> = None;
        for du in steps(dom.u_period) {
            for dv in steps(dom.v_period) {
                let d = DVec2::new(du, dv);
                let inside = crate::profile::contains(&outer, probe + d);
                let dist = (hc + d).distance(oc);
                let better = match best {
                    None => true,
                    Some((bi, bd, _)) => (inside && !bi) || (inside == bi && dist < bd),
                };
                if better {
                    best = Some((inside, dist, d));
                }
            }
        }
        if let Some((_, _, d)) = best {
            for q in hole.iter_mut() {
                q.uv += d;
            }
        }
    }
}

/// Signed area of a parameter-plane polygon (positive counter-clockwise).
pub fn signed_area(points: &[UvPoint]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| points[i].uv.perp_dot(points[(i + 1) % n].uv))
        .sum::<f64>()
        / 2.0
}
