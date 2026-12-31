// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pure 2D geometry of the Sketcher's Modify tools: intersections of lines,
//! circles and arcs, parameters along them, cutting them into pieces, fillet
//! circles, and the point transformations (mirror, rotate, scale) of a curve.
//!
//! Lines are segments (parameter `t` in `[0, 1]`, unbounded outside), circles
//! and arcs are parametrised by the counter-clockwise angle: for an arc from
//! its start, for a circle from the +x axis. Ellipses and elliptic arcs are
//! parametrised by the eccentric angle: for an arc from its start, for a
//! whole ellipse from the end of its first semi-axis. Nothing here knows
//! about sketches.

use glam::DVec2;
mod extend;
mod free;
mod offset_chain;
mod rails;
mod touch;

use crate::curve_offset::FreeCurve;
pub use extend::{extended, meets_run_on, Extended};
use kangal_kernel::profile::{arc_sweep, Curve2};
pub use offset_chain::{offset_chain, offset_chain_rounded, ChainError};
use std::f64::consts::{PI, TAU};
pub use touch::touching_points;

/// Points closer than this (mm) are the same point.
pub const EPS: f64 = 1.0e-7;

/// Which end of a line or arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// Centre and radius of the circle of a circle or an arc.
pub fn circle_of(curve: &Curve2) -> Option<(DVec2, f64)> {
    match *curve {
        Curve2::Circle { center, radius } => Some((center, radius)),
        Curve2::Arc { center, start, .. } => Some((center, start.distance(center))),
        _ => None,
    }
}

fn line_line(p: DVec2, q: DVec2, r: DVec2, s: DVec2) -> Vec<DVec2> {
    let (d1, d2) = (q - p, s - r);
    let den = d1.perp_dot(d2);
    if den.abs() <= 1.0e-12 * d1.length() * d2.length() || den == 0.0 {
        return Vec::new();
    }
    let t = (r - p).perp_dot(d2) / den;
    vec![p + d1 * t]
}

fn line_circle(p: DVec2, q: DVec2, c: DVec2, r: f64) -> Vec<DVec2> {
    let d = q - p;
    if d.length() <= 0.0 {
        return Vec::new();
    }
    let d = d.normalize();
    let along = (c - p).dot(d);
    let h = (c - p).perp_dot(d).abs();
    let foot = p + d * along;
    if h > r + EPS {
        Vec::new()
    } else if (h - r).abs() <= EPS || r * r - h * h <= 0.0 {
        vec![foot]
    } else {
        let w = (r * r - h * h).sqrt();
        vec![foot - d * w, foot + d * w]
    }
}

fn circle_circle(c1: DVec2, r1: f64, c2: DVec2, r2: f64) -> Vec<DVec2> {
    let d = c1.distance(c2);
    if d < EPS || d > r1 + r2 + EPS || d < (r1 - r2).abs() - EPS {
        return Vec::new();
    }
    let a = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let u = (c2 - c1) / d;
    let mid = c1 + u * a;
    if h < EPS {
        vec![mid]
    } else {
        vec![mid + u.perp() * h, mid - u.perp() * h]
    }
}

/// Where the carriers meet: the infinite line through a line, the full circle
/// of a circle or an arc. Parallel lines and equal concentric circles meet
/// nowhere (they overlap or never touch); a tangency gives one point.
pub fn carrier_intersections(a: &Curve2, b: &Curve2) -> Vec<DVec2> {
    if let Some(hits) = ellipse_carrier_intersections(a, b) {
        return hits;
    }
    match (a.clone(), b.clone()) {
        (Curve2::Line { a: p, b: q }, Curve2::Line { a: r, b: s }) => line_line(p, q, r, s),
        (Curve2::Line { a: p, b: q }, other) | (other, Curve2::Line { a: p, b: q }) => {
            match circle_of(&other) {
                Some((c, r)) => line_circle(p, q, c, r),
                None => Vec::new(),
            }
        }
        (x, y) => match (circle_of(&x), circle_of(&y)) {
            (Some((c1, r1)), Some((c2, r2))) => circle_circle(c1, r1, c2, r2),
            _ => Vec::new(),
        },
    }
}

/// The B-spline carrier of a curve that is no line or circle: a spline
/// itself, or the whole ellipse of an ellipse or elliptic arc (from its first
/// semi-axis end round to it).
fn free_carrier(curve: &Curve2) -> Option<kangal_kernel::bspline::BsplineCurve2> {
    match curve {
        Curve2::Spline { .. } => curve.spline_curve(),
        _ => curve.ellipse_frame()?.nurbs(0.0, TAU),
    }
}

/// Where the carriers meet when one of them is an ellipse or spline (exact
/// B-spline intersections); `None` when neither is one.
fn ellipse_carrier_intersections(a: &Curve2, b: &Curve2) -> Option<Vec<DVec2>> {
    let (e, other) = match (free_carrier(a), free_carrier(b)) {
        (Some(e), _) => (e, b),
        (None, Some(e)) => (e, a),
        _ => return None,
    };
    let hits = match *other {
        Curve2::Line { a: p, b: q } => e.intersect_line(p, q - p),
        Curve2::Circle { .. } | Curve2::Arc { .. } => {
            let (c, r) = circle_of(other)?;
            e.intersect_circle(c, r)
        }
        Curve2::Ellipse { .. } | Curve2::Spline { .. } => e.intersect(&free_carrier(other)?),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for h in hits {
        if let kangal_kernel::bspline::Hit2::Point { p, .. } = h {
            push_distinct(&mut out, p);
        }
    }
    Some(out)
}

/// The counter-clockwise angle from the direction of `from` to that of `to`
/// around `center`, in `[0, 2π)`.
pub fn ccw(center: DVec2, from: DVec2, to: DVec2) -> f64 {
    arc_sweep(center, from, to)
}

/// The parameter of the point of the carrier nearest to `p`: `t` on a line
/// (0 at the start, 1 at the end), the angle in `[0, 2π)` from the start of an
/// arc (points just before the start are slightly negative), the angle from
/// +x on a circle.
pub fn param(curve: &Curve2, p: DVec2) -> f64 {
    match *curve {
        Curve2::Line { a, b } => {
            let d = b - a;
            (p - a).dot(d) / d.length_squared().max(1.0e-300)
        }
        Curve2::Circle { center, .. } => (p - center).to_angle().rem_euclid(TAU),
        Curve2::Arc { center, start, .. } => {
            let u = ccw(center, start, p);
            let r = start.distance(center).max(1.0e-300);
            if u > TAU - EPS / r {
                u - TAU
            } else {
                u
            }
        }
        Curve2::Point { .. } => 0.0,
        Curve2::Spline { .. } => free::param(curve, p),
        Curve2::Ellipse { arc, .. } => {
            let Some(f) = curve.ellipse_frame() else {
                return 0.0;
            };
            let t = f.angle(p);
            match (arc, curve.ellipse_range()) {
                (None, _) => t.rem_euclid(TAU),
                (Some(_), Some((_, t0, _))) => {
                    let u = (t - t0).rem_euclid(TAU);
                    if u > TAU - EPS / f.a.min(f.b) {
                        u - TAU
                    } else {
                        u
                    }
                }
                _ => 0.0,
            }
        }
    }
}

/// The length of the parameter range of the curve (1, the sweep, a full turn).
pub fn param_span(curve: &Curve2) -> f64 {
    match *curve {
        Curve2::Line { .. } => 1.0,
        Curve2::Circle { .. } => TAU,
        Curve2::Arc { center, start, end } => arc_sweep(center, start, end),
        Curve2::Point { .. } => 0.0,
        Curve2::Spline { .. } => free::span(curve),
        Curve2::Ellipse { .. } => curve.ellipse_range().map_or(0.0, |(_, t0, t1)| t1 - t0),
    }
}

/// The parameter tolerance equal to [`EPS`] in length.
fn param_eps(curve: &Curve2) -> f64 {
    match *curve {
        Curve2::Line { a, b } => EPS / a.distance(b).max(1.0e-300),
        Curve2::Circle { radius, .. } => EPS / radius.max(1.0e-300),
        Curve2::Arc { center, start, .. } => EPS / start.distance(center).max(1.0e-300),
        Curve2::Point { .. } => 1.0,
        // Parameters of a spline are chord lengths.
        Curve2::Spline { .. } => 1.0e-7,
        Curve2::Ellipse { .. } => match curve.ellipse_frame() {
            Some(f) => EPS / f.a.min(f.b),
            None => 1.0,
        },
    }
}

/// Is the curve closed on itself (a circle, a whole ellipse, a closed
/// spline), its parameter wrapping after [`param_span`]?
fn is_round(curve: &Curve2) -> bool {
    curve.is_closed_curve()
}

/// The point of the carrier at parameter `u` (see [`param`]).
pub fn point_at(curve: &Curve2, u: f64) -> DVec2 {
    match *curve {
        Curve2::Line { a, b } => a + (b - a) * u,
        Curve2::Circle { center, radius } => center + DVec2::from_angle(u) * radius,
        Curve2::Arc { center, start, .. } => center + DVec2::from_angle(u).rotate(start - center),
        Curve2::Point { p } => p,
        Curve2::Spline { .. } => free::point_at(curve, u),
        Curve2::Ellipse { center, .. } => match curve.ellipse_range() {
            Some((f, t0, _)) => f.at(t0 + u),
            None => center,
        },
    }
}

/// Does the point (on the carrier) lie on the curve itself, ends included?
pub fn contains(curve: &Curve2, p: DVec2) -> bool {
    let e = param_eps(curve);
    match curve {
        Curve2::Line { .. } => {
            let t = param(curve, p);
            t >= -e && t <= 1.0 + e
        }
        Curve2::Arc { .. } | Curve2::Ellipse { arc: Some(_), .. } => {
            let u = param(curve, p);
            u >= -e && u <= param_span(curve) + e
        }
        Curve2::Circle { .. } | Curve2::Ellipse { arc: None, .. } => true,
        Curve2::Spline { .. } => distance(curve, p) <= 1.0e-7,
        Curve2::Point { .. } => false,
    }
}

fn push_distinct(out: &mut Vec<DVec2>, p: DVec2) {
    if !out.iter().any(|q| q.distance(p) < EPS) {
        out.push(p);
    }
}

/// Where two curves meet, ends included (a point on an end counts). Curves
/// that overlap along an interval meet nowhere here.
pub fn intersections(a: &Curve2, b: &Curve2) -> Vec<DVec2> {
    let mut out = Vec::new();
    for p in carrier_intersections(a, b) {
        if contains(a, p) && contains(b, p) {
            push_distinct(&mut out, p);
        }
    }
    out
}

/// The point of the curve nearest to `p`.
pub fn nearest_point(curve: &Curve2, p: DVec2) -> DVec2 {
    match *curve {
        Curve2::Line { .. } => point_at(curve, param(curve, p).clamp(0.0, 1.0)),
        Curve2::Circle { center, radius } => {
            let d = p - center;
            if d.length() < 1.0e-300 {
                center + DVec2::X * radius
            } else {
                center + d.normalize() * radius
            }
        }
        Curve2::Arc { center, start, end } => {
            let u = param(curve, p);
            if contains(curve, p) || u.is_nan() {
                let d = p - center;
                let r = start.distance(center);
                if d.length() < 1.0e-300 {
                    start
                } else {
                    center + d.normalize() * r
                }
            } else if p.distance(start) <= p.distance(end) {
                start
            } else {
                end
            }
        }
        Curve2::Point { p: q } => q,
        Curve2::Spline { ref points, .. } => match curve.spline_curve() {
            Some(c) => c.closest(p).1,
            None => points.first().copied().unwrap_or(p),
        },
        Curve2::Ellipse { center, arc, .. } => {
            let Some(f) = curve.ellipse_frame() else {
                return center;
            };
            let q = f.nearest(p);
            match arc {
                Some([s, e]) if !contains(curve, q) => {
                    if p.distance(s) <= p.distance(e) {
                        s
                    } else {
                        e
                    }
                }
                _ => q,
            }
        }
    }
}

/// How far `p` is from the curve.
pub fn distance(curve: &Curve2, p: DVec2) -> f64 {
    nearest_point(curve, p).distance(p)
}

/// The sorted interior parameters at which `cuts` (points on the curve) cut
/// it: not at an end of a line or arc, distinct, and for a circle all of them.
pub fn cut_params(curve: &Curve2, cuts: &[DVec2]) -> Vec<f64> {
    let e = param_eps(curve);
    let span = param_span(curve);
    let mut us: Vec<f64> = cuts
        .iter()
        .map(|&p| param(curve, p))
        .map(|u| {
            if is_round(curve) {
                u.rem_euclid(span)
            } else {
                u
            }
        })
        .filter(|&u| is_round(curve) || (u > e && u < span - e))
        .collect();
    us.sort_by(f64::total_cmp);
    us.dedup_by(|a, b| (*a - *b).abs() <= e);
    // A circle's parameter wraps: the first and last may be the same point.
    if is_round(curve) && us.len() > 1 {
        if let (Some(&first), Some(&last)) = (us.first(), us.last()) {
            if (first + span - last).abs() <= e {
                us.pop();
            }
        }
    }
    us
}

/// The piece of the curve from parameter `u0` to `u1` (counter-clockwise on a
/// circle, which may wrap past a full turn).
fn sub_curve(curve: &Curve2, u0: f64, u1: f64) -> Curve2 {
    match *curve {
        Curve2::Line { .. } => Curve2::Line {
            a: point_at(curve, u0),
            b: point_at(curve, u1),
        },
        Curve2::Circle { center, .. } | Curve2::Arc { center, .. } => Curve2::Arc {
            center,
            start: point_at(curve, u0),
            end: point_at(curve, u1),
        },
        Curve2::Point { p } => Curve2::Point { p },
        Curve2::Spline { .. } => free::piece(curve, u0, u1),
        Curve2::Ellipse {
            center,
            major,
            minor,
            ..
        } => Curve2::Ellipse {
            center,
            major,
            minor,
            arc: Some([point_at(curve, u0), point_at(curve, u1)]),
        },
    }
}

/// The pieces the curve is cut into at `cuts`, in order along it (from the
/// first cut on a circle, which needs two cuts to fall apart). The curve
/// itself when nothing cuts it.
pub fn split(curve: &Curve2, cuts: &[DVec2]) -> Vec<Curve2> {
    let us = cut_params(curve, cuts);
    match curve {
        c if c.is_closed_curve() => {
            if us.len() < 2 {
                return vec![curve.clone()];
            }
            (0..us.len())
                .map(|i| {
                    let next = us[(i + 1) % us.len()];
                    sub_curve(
                        curve,
                        us[i],
                        if i + 1 == us.len() {
                            next + param_span(curve)
                        } else {
                            next
                        },
                    )
                })
                .collect()
        }
        Curve2::Point { .. } => vec![curve.clone()],
        Curve2::Spline { .. } => free::pieces(curve, &us),
        _ => {
            // The original ends stay exactly as they were.
            let (first, last) = match *curve {
                Curve2::Line { a, b } => (a, b),
                Curve2::Arc { start, end, .. } => (start, end),
                Curve2::Ellipse {
                    arc: Some([s, e]), ..
                } => (s, e),
                _ => unreachable!("handled above"),
            };
            let mut pts = vec![first];
            pts.extend(us.iter().map(|&u| point_at(curve, u)));
            pts.push(last);
            pts.windows(2)
                .map(|w| match *curve {
                    Curve2::Line { .. } => Curve2::Line { a: w[0], b: w[1] },
                    Curve2::Arc { center, .. } => Curve2::Arc {
                        center,
                        start: w[0],
                        end: w[1],
                    },
                    Curve2::Ellipse {
                        center,
                        major,
                        minor,
                        ..
                    } => Curve2::Ellipse {
                        center,
                        major,
                        minor,
                        arc: Some([w[0], w[1]]),
                    },
                    _ => unreachable!("handled above"),
                })
                .collect()
        }
    }
}

/// The index, in [`split`]'s result, of the piece that the point of the curve
/// nearest to `p` lies on.
pub fn piece_at(curve: &Curve2, cuts: &[DVec2], p: DVec2) -> usize {
    let us = cut_params(curve, cuts);
    let u = param(curve, nearest_point(curve, p));
    match curve {
        c if c.is_closed_curve() => {
            let u = u.rem_euclid(param_span(curve));
            if us.len() < 2 {
                return 0;
            }
            // Before the first cut and after the last one is the wrapping piece.
            us.iter().rposition(|&c| c <= u).unwrap_or(us.len() - 1)
        }
        _ => us.iter().filter(|&&c| c < u).count(),
    }
}

/// The curve with the point `p` (on its carrier) as its new `end` and the
/// other end kept; an arc keeps its centre and gets `p` on its circle.
pub fn with_end(curve: &Curve2, which: End, p: DVec2) -> Option<Curve2> {
    match (curve.clone(), which) {
        (Curve2::Line { a, .. }, End::End) => Some(Curve2::Line { a, b: p }),
        (Curve2::Line { b, .. }, End::Start) => Some(Curve2::Line { a: p, b }),
        (Curve2::Arc { center, start, end }, w) => {
            let r = start.distance(center);
            let on = center + (p - center).try_normalize()? * r;
            Some(match w {
                End::End => Curve2::Arc {
                    center,
                    start,
                    end: on,
                },
                End::Start => Curve2::Arc {
                    center,
                    start: on,
                    end,
                },
            })
        }
        (
            Curve2::Ellipse {
                center,
                major,
                minor,
                arc: Some([s, e]),
            },
            w,
        ) => {
            let f = curve.ellipse_frame()?;
            let on = f.at(f.angle(p));
            let arc = match w {
                End::End => [s, on],
                End::Start => [on, e],
            };
            Some(Curve2::Ellipse {
                center,
                major,
                minor,
                arc: Some(arc),
            })
        }
        _ => None,
    }
}

/// When a corner `i` between two curves is cut back to the point `t` of this
/// curve, which end survives: the one on the far side of `t` as seen from `i`.
/// `None` when `t` is `i`, or the curve does not reach beyond `t` (the cut
/// would leave nothing).
pub fn survivor(curve: &Curve2, i: DVec2, t: DVec2) -> Option<End> {
    let e = param_eps(curve);
    match curve {
        // It has no end to cut back: it stays whole, whatever is said here.
        Curve2::Circle { .. } => Some(End::End),
        Curve2::Line { .. } => {
            let (ti, tt) = (param(curve, i), param(curve, t));
            if (tt - ti).abs() <= e {
                return None;
            }
            if tt > ti {
                (1.0 - tt > e).then_some(End::End)
            } else {
                (tt > e).then_some(End::Start)
            }
        }
        Curve2::Arc { .. } => {
            let span = param_span(curve);
            let ui = param(curve, i).rem_euclid(TAU);
            let ut = param(curve, t).rem_euclid(TAU);
            // The way from i to t around the circle (the short way).
            let mut d = (ut - ui).rem_euclid(TAU);
            if d > PI {
                d -= TAU;
            }
            if d.abs() <= e {
                return None;
            }
            if d > 0.0 {
                // Counter-clockwise: the end survives if it lies beyond t.
                let to_end = (span - ui).rem_euclid(TAU);
                (to_end > d + e).then_some(End::End)
            } else {
                let to_start = ui.rem_euclid(TAU);
                (to_start > -d + e).then_some(End::Start)
            }
        }
        _ => None,
    }
}

/// The point of the carrier of `curve` where a circle centred at `c` touches
/// it (the foot of the perpendicular, or the point towards `c`).
pub fn tangent_point(curve: &Curve2, c: DVec2) -> Option<DVec2> {
    match *curve {
        Curve2::Line { a, b } => {
            let d = (b - a).try_normalize()?;
            Some(a + d * (c - a).dot(d))
        }
        _ => {
            let (center, r) = circle_of(curve)?;
            Some(center + (c - center).try_normalize()? * r)
        }
    }
}

/// The curves that the centre of a circle of radius `r` tangent to `curve`
/// moves on: the two parallels of a line, the circles of radius `R ± r`.
fn offsets(curve: &Curve2, r: f64) -> Vec<Curve2> {
    match *curve {
        Curve2::Line { a, b } => match (b - a).try_normalize() {
            Some(d) => {
                let n = d.perp() * r;
                vec![
                    Curve2::Line { a: a + n, b: b + n },
                    Curve2::Line { a: a - n, b: b - n },
                ]
            }
            None => Vec::new(),
        },
        _ => match circle_of(curve) {
            Some((center, big)) => {
                let mut out = vec![Curve2::Circle {
                    center,
                    radius: big + r,
                }];
                if (big - r).abs() > EPS {
                    out.push(Curve2::Circle {
                        center,
                        radius: (big - r).abs(),
                    });
                }
                out
            }
            None => Vec::new(),
        },
    }
}

/// The centres of the circles of radius `r` tangent to both carriers.
pub fn fillet_centres(a: &Curve2, b: &Curve2, r: f64) -> Vec<DVec2> {
    let mut out = Vec::new();
    for oa in offsets(a, r) {
        for ob in offsets(b, r) {
            for p in carrier_intersections(&oa, &ob) {
                push_distinct(&mut out, p);
            }
        }
    }
    out
}

/// The unit direction of a line.
pub fn direction(curve: &Curve2) -> Option<DVec2> {
    match *curve {
        Curve2::Line { a, b } => (b - a).try_normalize(),
        _ => None,
    }
}

/// A fillet of radius `r` between two curves, in the corner nearest to
/// `near`: the centre and the points where the circle touches each curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fillet {
    pub center: DVec2,
    pub t1: DVec2,
    pub t2: DVec2,
    /// The end each curve keeps; the other end is cut back to its `t`.
    pub keep1: End,
    pub keep2: End,
}

/// Every fillet of radius `r` that can be made between `a` and `b` (the curves
/// are cut back, or extended, to the touching points; the corner is where
/// their carriers meet nearest the fillet circle).
pub fn fillets(a: &Curve2, b: &Curve2, r: f64) -> Vec<Fillet> {
    if r <= EPS {
        return Vec::new();
    }
    let mut meet = carrier_intersections(a, b);
    // A circle need not reach the other curve: the "corner" is then where
    // that curve comes nearest to it.
    if meet.is_empty() {
        let whole = |c: &Curve2| match *c {
            Curve2::Circle { center, .. } => Some(center),
            _ => None,
        };
        let nearest = whole(b)
            .and_then(|c| tangent_point(a, c))
            .or_else(|| whole(a).and_then(|c| tangent_point(b, c)));
        meet.extend(nearest);
    }
    let mut out = Vec::new();
    for c in fillet_centres(a, b, r) {
        let Some(corner) = meet
            .iter()
            .copied()
            .min_by(|p, q| p.distance(c).total_cmp(&q.distance(c)))
        else {
            continue;
        };
        let (Some(t1), Some(t2)) = (tangent_point(a, c), tangent_point(b, c)) else {
            continue;
        };
        let (Some(keep1), Some(keep2)) = (survivor(a, corner, t1), survivor(b, corner, t2)) else {
            continue;
        };
        out.push(Fillet {
            center: c,
            t1,
            t2,
            keep1,
            keep2,
        });
    }
    out
}

/// The fillet nearest to `cursor` among those of radius `r`.
pub fn fillet_near(a: &Curve2, b: &Curve2, r: f64, cursor: DVec2) -> Option<Fillet> {
    fillets(a, b, r).into_iter().min_by(|p, q| {
        p.center
            .distance(cursor)
            .total_cmp(&q.center.distance(cursor))
    })
}

/// The radius at which the fillet circle's centre comes nearest to `cursor`,
/// and that fillet (the radius a click at `cursor` gives when none was typed).
pub fn fillet_toward(a: &Curve2, b: &Curve2, cursor: DVec2) -> Option<(f64, Fillet)> {
    let cost = |r: f64| fillet_near(a, b, r, cursor).map(|f| f.center.distance(cursor));
    // Scan on a logarithmic scale, then refine around the best sample.
    let (lo, hi) = (1.0e-3_f64.ln(), 1.0e5_f64.ln());
    let steps = 240;
    let mut best: Option<(usize, f64)> = None;
    for k in 0..=steps {
        let r = (lo + (hi - lo) * k as f64 / steps as f64).exp();
        if let Some(c) = cost(r) {
            if best.is_none_or(|(_, bc)| c < bc) {
                best = Some((k, c));
            }
        }
    }
    let (k, _) = best?;
    let at = |k: f64| (lo + (hi - lo) * k / steps as f64).exp();
    let (mut x0, mut x1) = (at(k as f64 - 1.0).max(1.0e-3), at(k as f64 + 1.0));
    let phi = 0.618_033_988_749_895;
    for _ in 0..60 {
        let (m0, m1) = (x1 - phi * (x1 - x0), x0 + phi * (x1 - x0));
        let (c0, c1) = (cost(m0).unwrap_or(f64::MAX), cost(m1).unwrap_or(f64::MAX));
        if c0 < c1 {
            x1 = m1;
        } else {
            x0 = m0;
        }
    }
    let r = 0.5 * (x0 + x1);
    fillet_near(a, b, r, cursor).map(|f| (r, f))
}

/// The arc a fillet makes: from `t1` to `t2` the short way round the centre,
/// and whether `t1` is its start.
pub fn fillet_arc(f: &Fillet) -> (Curve2, bool) {
    let (u, v) = (f.t1 - f.center, f.t2 - f.center);
    if u.perp_dot(v) >= 0.0 {
        (
            Curve2::Arc {
                center: f.center,
                start: f.t1,
                end: f.t2,
            },
            true,
        )
    } else {
        (
            Curve2::Arc {
                center: f.center,
                start: f.t2,
                end: f.t1,
            },
            false,
        )
    }
}

/// The points that `curve` is made of, transformed: for arcs the order of the
/// ends is kept counter-clockwise when `flips` (a reflection) reverses turning.
pub fn map_curve(curve: &Curve2, f: impl Fn(DVec2) -> DVec2, flips: bool) -> Curve2 {
    match *curve {
        Curve2::Line { a, b } => Curve2::Line { a: f(a), b: f(b) },
        Curve2::Circle { center, radius } => {
            // The radius from a point on the circle, so any similarity works.
            let c = f(center);
            Curve2::Circle {
                center: c,
                radius: f(center + DVec2::X * radius).distance(c),
            }
        }
        Curve2::Arc { center, start, end } => {
            let (c, s, e) = (f(center), f(start), f(end));
            if flips {
                Curve2::Arc {
                    center: c,
                    start: e,
                    end: s,
                }
            } else {
                Curve2::Arc {
                    center: c,
                    start: s,
                    end: e,
                }
            }
        }
        Curve2::Point { p } => Curve2::Point { p: f(p) },
        Curve2::Ellipse {
            center,
            major,
            minor,
            arc,
        } => {
            // A similarity: the first axis maps to the first axis, the
            // second semi-axis scales with it. A reflection keeps the
            // (symmetric) ellipse; an arc's ends swap to stay
            // counter-clockwise.
            let c = f(center);
            let m = f(center + major) - c;
            let k = m.length() / major.length().max(1.0e-300);
            Curve2::Ellipse {
                center: c,
                major: m,
                minor: minor * k,
                arc: arc.map(|[s, e]| if flips { [f(e), f(s)] } else { [f(s), f(e)] }),
            }
        }
        Curve2::Spline {
            ref points,
            closed,
            start_tangent,
            end_tangent,
            ref shape,
        } => {
            // End tangents are directions at the end points.
            let at = |k: usize, t: Option<DVec2>| {
                let p = *points.get(k)?;
                t.map(|d| f(p + d) - f(p))
            };
            Curve2::Spline {
                points: points.iter().map(|&p| f(p)).collect(),
                closed,
                start_tangent: at(0, start_tangent),
                end_tangent: at(points.len().saturating_sub(1), end_tangent),
                shape: shape.mapped(points, f),
            }
        }
    }
}

/// `p` reflected in the line through `origin` with unit direction `dir`.
pub fn reflect(p: DVec2, origin: DVec2, dir: DVec2) -> DVec2 {
    let d = p - origin;
    let along = dir * d.dot(dir);
    origin + 2.0 * along - d
}

/// The curve moved `distance` to its left (for a line, a parallel; for a
/// circle or arc, concentric, larger when the offset is to the outside).
/// `outside` says on which side of a circle the offset goes. `None` when it
/// would collapse.
pub fn offset_curve(curve: &Curve2, distance: f64, outside: bool) -> Option<Curve2> {
    match *curve {
        Curve2::Line { a, b } => {
            let n = (b - a).try_normalize()?.perp() * distance;
            Some(Curve2::Line { a: a + n, b: b + n })
        }
        Curve2::Circle { center, radius } => {
            let r = if outside {
                radius + distance.abs()
            } else {
                radius - distance.abs()
            };
            (r > EPS).then_some(Curve2::Circle { center, radius: r })
        }
        Curve2::Arc { center, start, end } => {
            let r0 = start.distance(center);
            let r = if outside {
                r0 + distance.abs()
            } else {
                r0 - distance.abs()
            };
            if r <= EPS {
                return None;
            }
            let k = r / r0;
            Some(Curve2::Arc {
                center,
                start: center + (start - center) * k,
                end: center + (end - center) * k,
            })
        }
        // Splines and ellipses: `curve_offset`.
        Curve2::Point { .. } | Curve2::Spline { .. } | Curve2::Ellipse { .. } => None,
    }
}

// ---- chains of connected lines and arcs (Offset with propagation) ---------------

/// The ends of a line or arc as (start, end); `None` for circles and points.
pub fn ends(curve: &Curve2) -> Option<(DVec2, DVec2)> {
    match *curve {
        Curve2::Line { a, b } => Some((a, b)),
        Curve2::Arc { start, end, .. } => Some((start, end)),
        Curve2::Ellipse { arc: Some(a), .. } => Some((a[0], a[1])),
        Curve2::Spline {
            ref points,
            closed: false,
            ..
        } if points.len() > 1 => Some((points[0], points[points.len() - 1])),
        _ => None,
    }
}

/// The start and end of `curve` as travelled: reversed, they swap.
fn travel_ends(curve: &Curve2, reversed: bool) -> Option<(DVec2, DVec2)> {
    ends(curve).map(|(a, b)| if reversed { (b, a) } else { (a, b) })
}

/// The unit direction of travel of an open curve at its travelled start
/// (`at_end` false) or end. An arc is turned counter-clockwise unless
/// reversed.
pub fn travel_dir(curve: &Curve2, reversed: bool, at_end: bool) -> Option<DVec2> {
    let sign = if reversed { -1.0 } else { 1.0 };
    match *curve {
        Curve2::Line { a, b } => Some((b - a).try_normalize()? * sign),
        Curve2::Arc { center, start, end } => {
            // The element's own end that this travelled end is.
            let p = if at_end != reversed { end } else { start };
            Some((p - center).try_normalize()?.perp() * sign)
        }
        Curve2::Spline { closed: false, .. } | Curve2::Ellipse { arc: Some(_), .. } => {
            let free = FreeCurve::of(curve)?;
            let [a, b] = free.domain();
            let t = if at_end != reversed { b } else { a };
            free.tangent(t).try_normalize().map(|d| d * sign)
        }
        _ => None,
    }
}

/// The elements connected to one another, in the order they are travelled: the
/// index of each curve and whether it is travelled from its end to its start.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub order: Vec<(usize, bool)>,
    /// The last element ends where the first begins.
    pub closed: bool,
}

/// Extends the tail of `chain` while exactly one unused element continues it
/// (and, with `tangent_only`, continues it tangent). Returns whether it came
/// back to the first element.
fn grow(curves: &[Curve2], chain: &mut Vec<(usize, bool)>, tangent_only: bool) -> bool {
    loop {
        let Some(&(i, rev)) = chain.last() else {
            return false;
        };
        let (Some((_, e)), Some(dir)) = (
            travel_ends(&curves[i], rev),
            travel_dir(&curves[i], rev, true),
        ) else {
            return false;
        };
        let mut found: Vec<(usize, bool)> = Vec::new();
        for (j, c) in curves.iter().enumerate() {
            let Some((a, b)) = ends(c) else { continue };
            for (rj, at) in [(false, a), (true, b)] {
                if j == i || at.distance(e) > EPS {
                    continue;
                }
                if tangent_only
                    && travel_dir(c, rj, false).is_none_or(|d| (d - dir).length() > 1.0e-6)
                {
                    continue;
                }
                found.push((j, rj));
            }
        }
        if chain.len() >= 2 && found.contains(&chain[0]) {
            return true;
        }
        found.retain(|(j, _)| !chain.iter().any(|(k, _)| k == j));
        match found[..] {
            [next] => chain.push(next),
            _ => return false,
        }
    }
}

/// The chain through `curves[start]`: the lines and arcs reached from its ends
/// through points they share (with `tangent_only`, only where the direction
/// goes on without a kink). It stops at a point where the way on is not
/// unique. `start` is travelled forward.
pub fn chain_from(curves: &[Curve2], start: usize, tangent_only: bool) -> Chain {
    let mut order = vec![(start, false)];
    if ends(&curves[start]).is_none() {
        return Chain {
            order,
            closed: false,
        };
    }
    let closed = grow(curves, &mut order, tangent_only);
    if !closed {
        // The other way: travel the chain backwards, extend its tail, and turn
        // it round again.
        let flip = |o: &mut Vec<(usize, bool)>| {
            o.reverse();
            for (_, r) in o.iter_mut() {
                *r = !*r;
            }
        };
        flip(&mut order);
        grow(curves, &mut order, tangent_only);
        flip(&mut order);
    }
    Chain { order, closed }
}

/// Does travelling `a` then `b` (each possibly backwards) go on without a
/// kink where `a` ends and `b` begins?
pub fn is_smooth(a: &Curve2, a_rev: bool, b: &Curve2, b_rev: bool) -> bool {
    match (travel_dir(a, a_rev, true), travel_dir(b, b_rev, false)) {
        (Some(x), Some(y)) => (x - y).length() < 1.0e-6,
        _ => false,
    }
}

/// The points where the lines through `p` touch the circle `(c, r)`: none
/// when `p` lies inside it, one when `p` is on it.
pub fn tangent_points_from(p: DVec2, c: DVec2, r: f64) -> Vec<DVec2> {
    let d = p.distance(c);
    if r <= 0.0 || d < r - EPS {
        return Vec::new();
    }
    if d <= r + EPS {
        return vec![p];
    }
    let u = (p - c) / d;
    let a = (r / d).acos();
    [a, -a]
        .into_iter()
        .map(|t| c + DVec2::from_angle(t).rotate(u) * r)
        .collect()
}

/// The lines that touch both circles, as their two points of contact (on the
/// first circle, on the second): up to two outer and two inner tangents.
pub fn common_tangents(c1: DVec2, r1: f64, c2: DVec2, r2: f64) -> Vec<(DVec2, DVec2)> {
    let w = c2 - c1;
    let d = w.length();
    let mut out = Vec::new();
    if d <= EPS || r1 <= 0.0 || r2 <= 0.0 {
        return out;
    }
    // A unit normal n with n·(c2 − c1) = s2·r2 − s1·r1 gives the line
    // n·x = n·c1 − s1·r1, which touches circle i at c_i − s_i·r_i·n.
    for (s1, s2) in [(1.0, 1.0), (1.0, -1.0)] {
        let m = s2 * r2 - s1 * r1;
        if m.abs() > d + EPS {
            continue;
        }
        let along = (m / d).clamp(-1.0, 1.0);
        let across = (1.0 - along * along).max(0.0).sqrt();
        let u = w / d;
        for sign in [1.0, -1.0] {
            let n = u * along + u.perp() * across * sign;
            let pair = (c1 - n * (s1 * r1), c2 - n * (s2 * r2));
            if !out
                .iter()
                .any(|q: &(DVec2, DVec2)| q.0.distance(pair.0) < EPS && q.1.distance(pair.1) < EPS)
            {
                out.push(pair);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tangents_from_a_point_and_common_tangents_touch_their_circles() {
        let (c, r) = (v(0.0, 0.0), 20.0);
        let p = v(150.0, 0.0);
        let ts = tangent_points_from(p, c, r);
        assert_eq!(ts.len(), 2);
        for t in ts {
            assert!((t.distance(c) - r).abs() < 1e-9);
            assert!(
                (t - c).dot(p - t).abs() < 1e-9,
                "the radius is square to the line"
            );
        }
        assert!(tangent_points_from(v(1.0, 0.0), c, r).is_empty());
        let (c2, r2) = (v(150.0, 0.0), 12.0);
        let pairs = common_tangents(c, r, c2, r2);
        assert_eq!(pairs.len(), 4, "two outer, two inner tangents");
        for (a, b) in pairs {
            assert!((a.distance(c) - r).abs() < 1e-9);
            assert!((b.distance(c2) - r2).abs() < 1e-9);
            let d = (b - a).normalize();
            assert!((a - c).dot(d).abs() < 1e-9);
            assert!((b - c2).dot(d).abs() < 1e-9);
        }
    }

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn line(ax: f64, ay: f64, bx: f64, by: f64) -> Curve2 {
        Curve2::Line {
            a: v(ax, ay),
            b: v(bx, by),
        }
    }

    fn circle(x: f64, y: f64, r: f64) -> Curve2 {
        Curve2::Circle {
            center: v(x, y),
            radius: r,
        }
    }

    fn arc(cx: f64, cy: f64, s: (f64, f64), e: (f64, f64)) -> Curve2 {
        Curve2::Arc {
            center: v(cx, cy),
            start: v(s.0, s.1),
            end: v(e.0, e.1),
        }
    }

    fn near(a: DVec2, b: DVec2) -> bool {
        a.distance(b) < 1.0e-9
    }

    #[test]
    fn two_segments_meet_only_where_both_reach() {
        let a = line(0.0, 0.0, 10.0, 0.0);
        assert_eq!(
            intersections(&a, &line(4.0, -2.0, 4.0, 2.0)),
            vec![v(4.0, 0.0)]
        );
        // The carriers meet at (4, 0) but the second segment stops short.
        assert!(intersections(&a, &line(4.0, 1.0, 4.0, 2.0)).is_empty());
        assert_eq!(
            carrier_intersections(&a, &line(4.0, 1.0, 4.0, 2.0)),
            vec![v(4.0, 0.0)]
        );
        // Parallel and collinear segments meet nowhere.
        assert!(intersections(&a, &line(0.0, 1.0, 10.0, 1.0)).is_empty());
        assert!(intersections(&a, &line(2.0, 0.0, 8.0, 0.0)).is_empty());
        // Touching ends count.
        assert_eq!(
            intersections(&a, &line(10.0, 0.0, 10.0, 5.0)),
            vec![v(10.0, 0.0)]
        );
    }

    #[test]
    fn a_line_and_a_circle_meet_twice_once_or_never() {
        let c = circle(0.0, 0.0, 5.0);
        let two = intersections(&line(-10.0, 3.0, 10.0, 3.0), &c);
        assert_eq!(two.len(), 2);
        assert!(two.iter().all(|p| (p.length() - 5.0).abs() < 1e-9));
        // Tangent: one point.
        let one = intersections(&line(-10.0, 5.0, 10.0, 5.0), &c);
        assert_eq!(one.len(), 1);
        assert!(near(one[0], v(0.0, 5.0)));
        assert!(intersections(&line(-10.0, 6.0, 10.0, 6.0), &c).is_empty());
        // A short segment reaches only one of the two points.
        let part = intersections(&line(0.0, 3.0, 10.0, 3.0), &c);
        assert_eq!(part.len(), 1);
        assert!(near(part[0], v(4.0, 3.0)));
    }

    #[test]
    fn arcs_meet_only_on_their_span() {
        // Upper half circle, from (5, 0) to (-5, 0).
        let upper = arc(0.0, 0.0, (5.0, 0.0), (-5.0, 0.0));
        let vertical = line(3.0, -10.0, 3.0, 10.0);
        let hits = intersections(&upper, &vertical);
        assert_eq!(hits.len(), 1);
        assert!(near(hits[0], v(3.0, 4.0)));
        // Circle against arc: the full circle meets the arc where both are.
        let hits = intersections(&upper, &circle(5.0, 0.0, 5.0));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].y > 0.0 && (hits[0].length() - 5.0).abs() < 1e-9);
        // Two arcs of different circles.
        let other = arc(6.0, 0.0, (11.0, 0.0), (1.0, 0.0));
        let both = intersections(&upper, &other);
        assert_eq!(both.len(), 1);
        assert!(both[0].y > 0.0);
    }

    #[test]
    fn circles_meet_twice_tangent_once_or_never() {
        let a = circle(0.0, 0.0, 5.0);
        assert_eq!(intersections(&a, &circle(6.0, 0.0, 5.0)).len(), 2);
        let t = intersections(&a, &circle(10.0, 0.0, 5.0));
        assert_eq!(t.len(), 1);
        assert!(near(t[0], v(5.0, 0.0)));
        let inner = intersections(&a, &circle(2.0, 0.0, 3.0));
        assert_eq!(inner.len(), 1);
        assert!(near(inner[0], v(5.0, 0.0)));
        assert!(intersections(&a, &circle(20.0, 0.0, 5.0)).is_empty());
        assert!(intersections(&a, &circle(0.0, 0.0, 3.0)).is_empty());
        assert!(intersections(&a, &circle(0.0, 0.0, 5.0)).is_empty());
    }

    #[test]
    fn a_line_is_cut_into_pieces_at_interior_points() {
        let l = line(0.0, 0.0, 10.0, 0.0);
        let pieces = split(&l, &[v(7.0, 0.0), v(3.0, 0.0), v(0.0, 0.0), v(10.0, 0.0)]);
        assert_eq!(
            pieces,
            vec![
                line(0.0, 0.0, 3.0, 0.0),
                line(3.0, 0.0, 7.0, 0.0),
                line(7.0, 0.0, 10.0, 0.0)
            ]
        );
        assert_eq!(split(&l, &[]), vec![l.clone()]);
        let cuts = [v(3.0, 0.0), v(7.0, 0.0)];
        assert_eq!(piece_at(&l, &cuts, v(1.0, 0.5)), 0);
        assert_eq!(piece_at(&l, &cuts, v(5.0, 0.5)), 1);
        assert_eq!(piece_at(&l, &cuts, v(9.0, -0.5)), 2);
    }

    #[test]
    fn a_circle_cut_twice_falls_into_two_arcs_and_once_stays_whole() {
        let c = circle(0.0, 0.0, 5.0);
        let cuts = [v(0.0, 5.0), v(0.0, -5.0)];
        let pieces = split(&c, &cuts);
        assert_eq!(pieces.len(), 2);
        // Counter-clockwise from the first cut by angle: (0,-5) is at 270 deg,
        // (0,5) at 90 deg, so the pieces run 90 -> 270 (left) and 270 -> 90.
        let (
            Curve2::Arc {
                start: s0, end: e0, ..
            },
            Curve2::Arc {
                start: s1, end: e1, ..
            },
        ) = (pieces[0].clone(), pieces[1].clone())
        else {
            panic!("arcs expected");
        };
        assert!(near(s0, v(0.0, 5.0)) && near(e0, v(0.0, -5.0)));
        assert!(near(s1, v(0.0, -5.0)) && near(e1, v(0.0, 5.0)));
        assert_eq!(piece_at(&c, &cuts, v(-9.0, 0.0)), 0, "the left half");
        assert_eq!(piece_at(&c, &cuts, v(9.0, 0.0)), 1, "the right half");
        assert_eq!(split(&c, &[v(0.0, 5.0)]), vec![c]);
    }

    #[test]
    fn an_arc_is_cut_along_its_sweep() {
        let a = arc(0.0, 0.0, (5.0, 0.0), (-5.0, 0.0));
        let pieces = split(&a, &[v(0.0, 5.0)]);
        assert_eq!(pieces.len(), 2);
        assert_eq!(piece_at(&a, &[v(0.0, 5.0)], v(4.0, 3.0)), 0);
        assert_eq!(piece_at(&a, &[v(0.0, 5.0)], v(-4.0, 3.0)), 1);
        // A cut not on the arc's span (the lower half) does nothing.
        assert_eq!(split(&a, &[v(0.0, -5.0)]), vec![a]);
    }

    #[test]
    fn the_surviving_end_is_the_one_beyond_the_cut() {
        let l = line(0.0, 0.0, 10.0, 0.0);
        assert_eq!(survivor(&l, v(0.0, 0.0), v(2.0, 0.0)), Some(End::End));
        assert_eq!(survivor(&l, v(10.0, 0.0), v(8.0, 0.0)), Some(End::Start));
        // The corner may lie outside the segment (extending to it).
        assert_eq!(survivor(&l, v(-5.0, 0.0), v(2.0, 0.0)), Some(End::End));
        // Nothing would be left, or no corner.
        assert_eq!(survivor(&l, v(0.0, 0.0), v(11.0, 0.0)), None);
        assert_eq!(survivor(&l, v(3.0, 0.0), v(3.0, 0.0)), None);
        let a = arc(0.0, 0.0, (5.0, 0.0), (-5.0, 0.0));
        assert_eq!(survivor(&a, v(5.0, 0.0), v(0.0, 5.0)), Some(End::End));
        assert_eq!(survivor(&a, v(-5.0, 0.0), v(0.0, 5.0)), Some(End::Start));
        assert_eq!(survivor(&a, v(5.0, 0.0), v(0.0, -5.0)), None);
    }

    #[test]
    fn fillets_of_a_right_angle_are_found_in_every_quadrant() {
        let a = line(0.0, 0.0, 10.0, 0.0);
        let b = line(0.0, 0.0, 0.0, 10.0);
        // Only the corner quadrant leaves both segments with something.
        let all = fillets(&a, &b, 2.0);
        assert_eq!(all.len(), 1, "{all:?}");
        let f = all[0];
        assert!(near(f.center, v(2.0, 2.0)));
        assert!(near(f.t1, v(2.0, 0.0)) && near(f.t2, v(0.0, 2.0)));
        assert_eq!((f.keep1, f.keep2), (End::End, End::End));
        // Crossing lines have four, one per quadrant.
        let x = line(-10.0, 0.0, 10.0, 0.0);
        let y = line(0.0, -10.0, 0.0, 10.0);
        assert_eq!(fillets(&x, &y, 2.0).len(), 4);
        let near_cursor = fillet_near(&x, &y, 2.0, v(5.0, -5.0)).unwrap();
        assert!(near(near_cursor.center, v(2.0, -2.0)));
        // Too large for the segments.
        assert!(fillets(&a, &b, 20.0).is_empty());
    }

    #[test]
    fn a_fillet_between_a_line_and_a_circle_touches_both() {
        let l = line(-20.0, 0.0, 20.0, 0.0);
        let c = circle(0.0, 10.0, 4.0);
        // A circle above the line, not touching it: too far for a radius of
        // 2, joined on both sides by one of 5.
        assert!(fillets(&l, &c, 2.0).is_empty());
        let found = fillets(&l, &c, 5.0);
        assert!(found.len() >= 2, "{found:?}");
        for f in &found {
            assert!((f.t1.y).abs() < 1e-9 && (f.center.y - 5.0).abs() < 1e-9);
            assert!((f.t2.distance(v(0.0, 10.0)) - 4.0).abs() < 1e-9);
        }
        // An arc crossing the line (the lower half of a circle): corners exist.
        let c = arc(0.0, 2.0, (-5.0, 2.0), (5.0, 2.0));
        let found = fillets(&l, &c, 1.0);
        assert!(!found.is_empty());
        for f in &found {
            assert!((f.center.y.abs() - 1.0).abs() < 1e-9);
            let d = f.center.distance(v(0.0, 2.0));
            assert!(
                (d - 6.0).abs() < 1e-9 || (d - 4.0).abs() < 1e-9,
                "tangent to the circle: {d}"
            );
        }
    }

    #[test]
    fn the_radius_that_reaches_the_cursor_is_found() {
        let a = line(0.0, 0.0, 30.0, 0.0);
        let b = line(0.0, 0.0, 0.0, 30.0);
        let (r, f) = fillet_toward(&a, &b, v(5.0, 5.0)).unwrap();
        assert!((r - 5.0).abs() < 1e-3, "{r}");
        assert!(near(f.t1, v(r, 0.0)));
    }

    #[test]
    fn the_fillet_arc_runs_counter_clockwise() {
        let a = line(0.0, 0.0, 10.0, 0.0);
        let b = line(0.0, 0.0, 0.0, 10.0);
        let f = fillets(&a, &b, 2.0)[0];
        let (Curve2::Arc { center, start, end }, t1_first) = fillet_arc(&f) else {
            panic!()
        };
        // From (0, 2) round to (2, 0) is counter-clockwise about (2, 2)? No:
        // (0,2) is west of the centre, (2,0) south, so west -> south is ccw.
        assert!(!t1_first);
        assert!(near(start, v(0.0, 2.0)) && near(end, v(2.0, 0.0)));
        assert!((arc_sweep(center, start, end) - FRAC).abs() < 1e-9);
    }

    const FRAC: f64 = std::f64::consts::FRAC_PI_2;

    #[test]
    fn reflection_and_mapping_keep_arcs_counter_clockwise() {
        let a = arc(0.0, 0.0, (5.0, 0.0), (0.0, 5.0));
        let m = map_curve(&a, |p| reflect(p, DVec2::ZERO, DVec2::X), true);
        let Curve2::Arc { center, start, end } = m else {
            panic!()
        };
        // (5,0) stays, (0,5) -> (0,-5); counter-clockwise from (0,-5) to (5,0).
        assert!(near(start, v(0.0, -5.0)) && near(end, v(5.0, 0.0)));
        assert!((arc_sweep(center, start, end) - FRAC).abs() < 1e-9);
        let c = map_curve(&circle(1.0, 2.0, 3.0), |p| p * 2.0, false);
        assert_eq!(c, circle(2.0, 4.0, 6.0));
    }

    #[test]
    fn offsets_move_lines_aside_and_resize_circles() {
        let l = line(0.0, 0.0, 10.0, 0.0);
        assert_eq!(offset_curve(&l, 3.0, true), Some(line(0.0, 3.0, 10.0, 3.0)));
        assert_eq!(
            offset_curve(&circle(0.0, 0.0, 5.0), 2.0, true),
            Some(circle(0.0, 0.0, 7.0))
        );
        assert_eq!(offset_curve(&circle(0.0, 0.0, 5.0), 5.0, false), None);
        let a = arc(0.0, 0.0, (5.0, 0.0), (0.0, 5.0));
        assert_eq!(
            offset_curve(&a, 5.0, true),
            Some(arc(0.0, 0.0, (10.0, 0.0), (0.0, 10.0)))
        );
    }

    #[test]
    fn nearest_points_and_distances() {
        let l = line(0.0, 0.0, 10.0, 0.0);
        assert!(near(nearest_point(&l, v(4.0, 3.0)), v(4.0, 0.0)));
        assert!(near(nearest_point(&l, v(14.0, 3.0)), v(10.0, 0.0)));
        assert!((distance(&circle(0.0, 0.0, 5.0), v(8.0, 0.0)) - 3.0).abs() < 1e-9);
        let a = arc(0.0, 0.0, (5.0, 0.0), (0.0, 5.0));
        // Off the span: the distance to the nearer end, (0, 5).
        assert!((distance(&a, v(-3.0, 0.0)) - 34f64.sqrt()).abs() < 1e-9);
    }

    /// A slot: two lines and two half circles, tangent at the four joints,
    /// counter-clockwise from the lower line.
    fn slot() -> Vec<Curve2> {
        vec![
            line(0.0, -5.0, 30.0, -5.0),
            arc(30.0, 0.0, (30.0, -5.0), (30.0, 5.0)),
            line(30.0, 5.0, 0.0, 5.0),
            arc(0.0, 0.0, (0.0, 5.0), (0.0, -5.0)),
        ]
    }

    #[test]
    fn a_chain_follows_shared_ends_in_both_directions_and_closes() {
        let slot = slot();
        // From the middle of the loop, in any element's own orientation.
        let chain = chain_from(&slot, 2, false);
        assert!(chain.closed);
        assert_eq!(
            chain.order,
            vec![(2, false), (3, false), (0, false), (1, false)]
        );
        // A line drawn backwards is travelled backwards.
        let mut backwards = slot.clone();
        backwards[0] = line(30.0, -5.0, 0.0, -5.0);
        let chain = chain_from(&backwards, 1, false);
        assert!(chain.order.contains(&(0, true)));
        // An open chain is found from its middle: L, then its neighbours.
        let open = vec![
            line(0.0, 0.0, 10.0, 0.0),
            line(10.0, 0.0, 10.0, 10.0),
            line(10.0, 10.0, 0.0, 10.0),
        ];
        let chain = chain_from(&open, 1, false);
        assert!(!chain.closed);
        assert_eq!(chain.order, vec![(0, false), (1, false), (2, false)]);
    }

    #[test]
    fn tangent_propagation_stops_at_a_kink_and_all_stops_at_a_fork() {
        let l = vec![line(0.0, 0.0, 10.0, 0.0), line(10.0, 0.0, 10.0, 10.0)];
        assert_eq!(chain_from(&l, 0, true).order, vec![(0, false)]);
        assert_eq!(chain_from(&l, 0, false).order.len(), 2);
        // A fork: two ways on, the chain stops there.
        let fork = vec![
            line(0.0, 0.0, 10.0, 0.0),
            line(10.0, 0.0, 10.0, 10.0),
            line(10.0, 0.0, 10.0, -10.0),
        ];
        assert_eq!(chain_from(&fork, 0, false).order, vec![(0, false)]);
        // A tangent line after an arc is followed.
        let t = vec![
            arc(0.0, 0.0, (5.0, 0.0), (0.0, 5.0)),
            line(0.0, 5.0, -10.0, 5.0),
        ];
        assert_eq!(chain_from(&t, 0, true).order.len(), 2);
    }

    #[test]
    fn a_square_is_offset_outwards_and_inwards_with_sharp_corners() {
        let sq = vec![
            (line(0.0, 0.0, 10.0, 0.0), false),
            (line(10.0, 0.0, 10.0, 10.0), false),
            (line(10.0, 10.0, 0.0, 10.0), false),
            (line(0.0, 10.0, 0.0, 0.0), false),
        ];
        // To the right of a counter-clockwise loop: outwards.
        let out = offset_chain(&sq, true, -2.0).unwrap();
        assert_eq!(out[0], line(-2.0, -2.0, 12.0, -2.0));
        assert_eq!(out[2], line(12.0, 12.0, -2.0, 12.0));
        let inn = offset_chain(&sq, true, 2.0).unwrap();
        assert_eq!(inn[0], line(2.0, 2.0, 8.0, 2.0));
        assert_eq!(inn[3], line(2.0, 8.0, 2.0, 2.0));
        // More than half the side: the sides turn round.
        assert!(matches!(
            offset_chain(&sq, true, 6.0),
            Err(ChainError::Vanishes(_))
        ));
    }

    #[test]
    fn a_slot_is_offset_tangent_to_itself() {
        let slot = slot();
        let links: Vec<(Curve2, bool)> = slot.iter().map(|c| ((c).clone(), false)).collect();
        // Outwards (right of travel): lines at y = -/+7, arcs of radius 7.
        let out = offset_chain(&links, true, -2.0).unwrap();
        assert!(near_curve(&out[0], &line(0.0, -7.0, 30.0, -7.0)));
        assert!(near_curve(
            &out[1],
            &arc(30.0, 0.0, (30.0, -7.0), (30.0, 7.0))
        ));
        assert!(near_curve(&out[2], &line(30.0, 7.0, 0.0, 7.0)));
        // Inwards by the radius: the arcs would vanish.
        assert_eq!(
            offset_chain(&links, true, 5.0),
            Err(ChainError::Collapsed(1))
        );
        // Inwards: radius 3.
        let inn = offset_chain(&links, true, 2.0).unwrap();
        assert!(near_curve(&inn[3], &arc(0.0, 0.0, (0.0, 3.0), (0.0, -3.0))));
    }

    #[test]
    fn an_open_chain_is_cut_square_and_a_gap_is_refused() {
        let l = vec![
            (line(0.0, 0.0, 10.0, 0.0), false),
            (line(10.0, 0.0, 10.0, 10.0), false),
        ];
        let out = offset_chain(&l, false, 1.0).unwrap();
        // Left of travel is up, then to the left.
        assert_eq!(out[0], line(0.0, 1.0, 9.0, 1.0));
        assert_eq!(out[1], line(9.0, 1.0, 9.0, 10.0));
        let out = offset_chain(&l, false, -1.0).unwrap();
        assert_eq!(out[0], line(0.0, -1.0, 11.0, -1.0));
        // Two parallel neighbours that are not tangent cannot meet.
        let z = vec![
            (line(0.0, 0.0, 10.0, 0.0), false),
            (line(10.0, 0.0, 20.0, 0.0), true),
        ];
        assert!(offset_chain(&z, false, 1.0).is_err());
    }

    fn near_curve(a: &Curve2, b: &Curve2) -> bool {
        match ((a).clone(), (b).clone()) {
            (Curve2::Line { a: a1, b: b1 }, Curve2::Line { a: a2, b: b2 }) => {
                near(a1, a2) && near(b1, b2)
            }
            (
                Curve2::Arc {
                    center: c1,
                    start: s1,
                    end: e1,
                },
                Curve2::Arc {
                    center: c2,
                    start: s2,
                    end: e2,
                },
            ) => near(c1, c2) && near(s1, s2) && near(e1, e2),
            _ => false,
        }
    }
}
