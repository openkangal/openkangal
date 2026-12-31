// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coincident pieces drawn once: the outline of a rounded block over its
//! back edge, the back edges of a box behind the front ones.
//!
//! Pieces are taken in order of preference: visible before hidden (a
//! hidden line under a visible one is not drawn), then those with a source
//! (dimensions follow them), then sharp edges, outlines, smooth edges.
//! Each piece loses what earlier ones already cover: lines are trimmed by
//! collinear lines, other pieces are dropped when one earlier piece covers
//! all their points.

use super::{EdgeKind, ProjectedEdge};
use crate::draw2d::Prim;
use glam::DVec2;
use std::f64::consts::TAU;

pub(super) fn merge(edges: Vec<ProjectedEdge>, tol: f64) -> Vec<ProjectedEdge> {
    if edges.len() < 2 {
        return edges;
    }
    let rank = |e: &ProjectedEdge| {
        let kind = match e.kind {
            EdgeKind::Sharp => 0,
            EdgeKind::Silhouette => 1,
            EdgeKind::Smooth => 2,
        };
        (!e.visible, e.source.is_none(), kind)
    };
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by_key(|&i| rank(&edges[i]));
    let boxes: Vec<(DVec2, DVec2)> = edges.iter().map(|e| bounds(&e.prim)).collect();
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for b in &boxes {
        lo = lo.min(b.0);
        hi = hi.max(b.1);
    }
    let n = 64usize;
    let size = ((hi - lo) / n as f64).max(DVec2::splat(1e-9));
    let cell = |p: DVec2| {
        let c = ((p - lo) / size).floor();
        (
            (c.x.max(0.0) as usize).min(n - 1),
            (c.y.max(0.0) as usize).min(n - 1),
        )
    };
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); n * n];
    let mut kept: Vec<ProjectedEdge> = Vec::new();
    for i in order {
        let e = &edges[i];
        let (blo, bhi) = (
            boxes[i].0 - DVec2::splat(tol),
            boxes[i].1 + DVec2::splat(tol),
        );
        let (x0, y0) = cell(blo);
        let (x1, y1) = cell(bhi);
        let mut near: Vec<usize> = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                near.extend(&grid[x * n + y]);
            }
        }
        near.sort_unstable();
        near.dedup();
        let pieces: Vec<Prim> = match e.prim {
            Prim::Line { a, b } => trim(a, b, near.iter().map(|&k| &kept[k].prim), tol),
            ref p => {
                let pts = points(p);
                let covered = near.iter().any(|&k| {
                    let q = &kept[k].prim;
                    pts.iter().all(|&x| distance(q, x) <= tol)
                });
                if covered {
                    Vec::new()
                } else {
                    vec![p.clone()]
                }
            }
        };
        for prim in pieces {
            let (plo, phi) = bounds(&prim);
            let (x0, y0) = cell(plo);
            let (x1, y1) = cell(phi);
            let k = kept.len();
            for x in x0..=x1 {
                for y in y0..=y1 {
                    grid[x * n + y].push(k);
                }
            }
            kept.push(ProjectedEdge { prim, ..e.clone() });
        }
    }
    kept
}

/// What is left of the line `ab` once the collinear lines among `others`
/// are taken off it.
fn trim<'a>(a: DVec2, b: DVec2, others: impl Iterator<Item = &'a Prim>, tol: f64) -> Vec<Prim> {
    let len = a.distance(b);
    if len <= tol {
        return Vec::new();
    }
    let dir = (b - a) / len;
    let mut left = vec![(0.0, len)];
    for o in others {
        let Prim::Line { a: c, b: d } = *o else {
            continue;
        };
        let off = |p: DVec2| (p - a).perp_dot(dir).abs();
        if off(c) > tol || off(d) > tol {
            continue;
        }
        // The cover is the overlap itself, not widened: a line that only
        // meets this one end to end (a hidden edge running on from a
        // visible one) takes nothing off it. Slivers left by ends that
        // differ by rounding go by the length filter below.
        let (s, t) = ((c - a).dot(dir), (d - a).dot(dir));
        let (s, t) = (s.min(t), s.max(t));
        left = left
            .into_iter()
            .flat_map(|(u, v)| {
                if t <= u || s >= v {
                    vec![(u, v)]
                } else {
                    let mut r = Vec::new();
                    if s > u {
                        r.push((u, s));
                    }
                    if t < v {
                        r.push((t, v));
                    }
                    r
                }
            })
            .filter(|(u, v)| v - u > 2.0 * tol)
            .collect();
        if left.is_empty() {
            break;
        }
    }
    left.into_iter()
        .map(|(u, v)| Prim::Line {
            a: a + dir * u.max(0.0),
            b: a + dir * v.min(len),
        })
        .collect()
}

fn points(p: &Prim) -> Vec<DVec2> {
    match p {
        Prim::Line { a, b } => vec![*a, b.lerp(*a, 0.5), *b],
        Prim::Polyline { points, .. } => points.clone(),
        Prim::Circle { center, radius } => (0..16)
            .map(|k| *center + DVec2::from_angle(TAU * k as f64 / 16.0) * *radius)
            .collect(),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let span = (end - start).rem_euclid(TAU);
            (0..=8)
                .map(|k| *center + DVec2::from_angle(start + span * k as f64 / 8.0) * *radius)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn bounds(p: &Prim) -> (DVec2, DVec2) {
    match p {
        Prim::Circle { center, radius } | Prim::Arc { center, radius, .. } => (
            *center - DVec2::splat(*radius),
            *center + DVec2::splat(*radius),
        ),
        _ => points(p).iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), &q| (lo.min(q), hi.max(q)),
        ),
    }
}

fn segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let l = ab.length_squared();
    let f = if l > 0.0 {
        ((p - a).dot(ab) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * f)
}

/// Distance from `x` to the primitive (lines, arcs, circles, polylines).
fn distance(p: &Prim, x: DVec2) -> f64 {
    match p {
        Prim::Line { a, b } => segment(x, *a, *b),
        Prim::Circle { center, radius } => (x.distance(*center) - radius).abs(),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let v = x - *center;
            let span = (end - start).rem_euclid(TAU);
            let at = (v.y.atan2(v.x) - start).rem_euclid(TAU);
            if at <= span + 1e-12 {
                (v.length() - radius).abs()
            } else {
                let e = |t: f64| *center + DVec2::from_angle(t) * *radius;
                x.distance(e(*start)).min(x.distance(e(*end)))
            }
        }
        Prim::Polyline { points, closed } => {
            let mut d = points
                .windows(2)
                .map(|w| segment(x, w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            if *closed && points.len() > 2 {
                d = d.min(segment(x, points[points.len() - 1], points[0]));
            }
            d
        }
        _ => f64::INFINITY,
    }
}
