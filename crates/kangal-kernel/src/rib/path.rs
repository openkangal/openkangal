// SPDX-License-Identifier: AGPL-3.0-or-later
//! A center curve from the edges of a solid: the picked edge and the edges
//! that carry it on with a continuous tangent, as far as exactly one does
//! at each end (docs/design/rib_slot.md §2).

use super::{CenterCurve, PathSeg, SweepError, TANGENT};
use crate::brep::{EdgeId, Solid, VertexId};
use crate::bspline::Bspline;
use crate::curve::Curve;
use glam::DVec3;
use std::sync::Arc;

/// The unit tangent of edge `e` travelled forward or backward, at its start
/// (`at_end` false) or end as travelled.
fn travel_tangent(s: &Solid, e: EdgeId, forward: bool, at_end: bool) -> DVec3 {
    let edge = &s.edges[e];
    let t = if forward == at_end { edge.t1 } else { edge.t0 };
    let d = edge.curve.d1(t).normalize_or_zero();
    if forward {
        d
    } else {
        -d
    }
}

/// The start and end vertices of edge `e` as travelled.
fn travel_ends(s: &Solid, e: EdgeId, forward: bool) -> (VertexId, VertexId) {
    let edge = &s.edges[e];
    if forward {
        (edge.start, edge.end)
    } else {
        (edge.end, edge.start)
    }
}

/// The one edge (not in `used`) that leaves vertex `v` along the unit
/// direction `dir`, turned from it by `most` at the most, and whether it is
/// travelled forward.
fn next(s: &Solid, v: VertexId, dir: DVec3, used: &[EdgeId], most: f64) -> Option<(EdgeId, bool)> {
    let mut found = None;
    for (e, edge) in s.edges.iter().enumerate() {
        if edge.seam || used.contains(&e) {
            continue;
        }
        for forward in [true, false] {
            if travel_ends(s, e, forward).0 != v {
                continue;
            }
            if travel_tangent(s, e, forward, false).angle_between(dir) <= most {
                if found.is_some() {
                    return None;
                }
                found = Some((e, forward));
            }
        }
    }
    found
}

/// Edge `e` travelled forward or backward as a segment of a center curve.
fn segment(s: &Solid, e: EdgeId, forward: bool) -> Result<PathSeg, SweepError> {
    let edge = &s.edges[e];
    let (t0, t1) = (edge.t0, edge.t1);
    let curve = match &edge.curve {
        Curve::Line(_) => {
            let (a, b) = (edge.eval(t0), edge.eval(t1));
            return Ok(if forward {
                PathSeg::Line { a, b }
            } else {
                PathSeg::Line { a: b, b: a }
            });
        }
        Curve::Circle(c) => {
            let axis = c.normal().normalize();
            return Ok(if forward {
                PathSeg::Arc {
                    center: c.center,
                    axis,
                    start: edge.eval(t0),
                    angle: t1 - t0,
                }
            } else {
                PathSeg::Arc {
                    center: c.center,
                    axis: -axis,
                    start: edge.eval(t1),
                    angle: t1 - t0,
                }
            });
        }
        Curve::Ellipse(el) => Bspline::ellipse_arc(el.center, el.x * el.a, el.y * el.b, t0, t1)
            .map_err(|_| SweepError::Unsupported("an elliptic edge"))?,
        Curve::Spline(sp) => {
            let f = sp.frame;
            let lifted = sp.curve.lift(|p| f.origin + f.x * p.x + f.y * p.y);
            trimmed(lifted, t0, t1)?
        }
        Curve::Bspline(b) => trimmed((**b).clone(), t0, t1)?,
        Curve::Intersection(_) => {
            return Err(SweepError::Unsupported(
                "an intersection edge as a center curve",
            ))
        }
    };
    let curve = if forward { curve } else { curve.reversed() };
    Ok(PathSeg::Curve(Arc::new(curve)))
}

/// `c` cut to `[t0, t1]` when that is less than its whole range.
fn trimmed(
    c: crate::bspline::BsplineCurve,
    t0: f64,
    t1: f64,
) -> Result<crate::bspline::BsplineCurve, SweepError> {
    let [a, b] = c.domain();
    if (t0 - a).abs() <= 1e-12 && (t1 - b).abs() <= 1e-12 {
        return Ok(c);
    }
    c.segment(t0, t1)
        .map_err(|_| SweepError::Unsupported("a part of a spline edge"))
}

/// The center curve through edge `edge` of `solid`: the edge, carried on at
/// both ends by the edges that continue it with the same tangent (as long
/// as exactly one does), closed when the chain comes back to its start.
pub fn edge_path(solid: &Solid, edge: EdgeId) -> Result<CenterCurve, SweepError> {
    path_from(solid, edge, TANGENT)
}

/// [`edge_path`] of a wire, going on over its corners too.
pub fn wire_path(solid: &Solid, edge: EdgeId) -> Result<CenterCurve, SweepError> {
    path_from(solid, edge, 2.0 * std::f64::consts::PI)
}

fn path_from(solid: &Solid, edge: EdgeId, most: f64) -> Result<CenterCurve, SweepError> {
    if edge >= solid.edges.len() || solid.edges[edge].seam {
        return Err(SweepError::BadInput("not an edge of the solid"));
    }
    let mut chain: Vec<(EdgeId, bool)> = vec![(edge, true)];
    let mut used = vec![edge];
    let closed_edge = solid.edges[edge].is_closed();
    let mut closed = closed_edge;
    if !closed {
        // Forward from the end.
        loop {
            let &(e, fwd) = chain.last().expect("an edge");
            let v = travel_ends(solid, e, fwd).1;
            let first_start = travel_ends(solid, chain[0].0, chain[0].1).0;
            let dir = travel_tangent(solid, e, fwd, true);
            if v == first_start
                && travel_tangent(solid, chain[0].0, chain[0].1, false).angle_between(dir) <= most
            {
                closed = true;
                break;
            }
            match next(solid, v, dir, &used, most) {
                Some(n) => {
                    used.push(n.0);
                    chain.push(n);
                }
                None => break,
            }
        }
    }
    if !closed {
        // Backward from the start.
        loop {
            let (e, fwd) = chain[0];
            let v = travel_ends(solid, e, fwd).0;
            let dir = -travel_tangent(solid, e, fwd, false);
            match next(solid, v, dir, &used, most) {
                Some((n, nf)) => {
                    used.push(n);
                    chain.insert(0, (n, !nf));
                }
                None => break,
            }
        }
    }
    let segs = chain
        .iter()
        .map(|&(e, fwd)| segment(solid, e, fwd))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(CenterCurve { segs, closed })
}
