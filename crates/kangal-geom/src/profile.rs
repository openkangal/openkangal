// SPDX-License-Identifier: AGPL-3.0-or-later
//! 2D profiles: closed loops found in a set of curves, their nesting, and
//! polygon triangulation with holes.

use crate::bspline::{BsplineCurve2, Interpolation};
use crate::spline_shape::SplineShape;
use crate::CIRCLE_SEGMENTS;
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::sync::Arc;

mod areas;
mod part;
mod sound;

pub use areas::{depths, regions, Region};
pub use sound::{check, ProfileFault};

const EPS: f64 = 1e-9;

/// A 2D curve in the frame of a plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Curve2 {
    Line {
        a: DVec2,
        b: DVec2,
    },
    Circle {
        center: DVec2,
        radius: f64,
    },
    /// A circular arc running counter-clockwise from `start` to `end` around
    /// `center`. Its radius is the distance of `start` (the sketch solver keeps
    /// `end` at the same distance); its sweep is in `(0, 2π)`.
    Arc {
        center: DVec2,
        start: DVec2,
        end: DVec2,
    },
    /// An isolated point (a sketch point). Never part of a profile.
    Point {
        p: DVec2,
    },
    /// A cubic B-spline interpolating `points` (chord-length parameters,
    /// see [`Curve2::spline_curve`]); `closed` runs on from the last point
    /// back to the first, smoothly. An open spline may have a tangent
    /// direction imposed at its first or last point.
    Spline {
        points: Vec<DVec2>,
        #[serde(default)]
        closed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_tangent: Option<DVec2>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_tangent: Option<DVec2>,
        /// Control points instead of points on the curve, a conic, handles
        /// (absent: the plain spline).
        #[serde(default, skip_serializing_if = "SplineShape::is_default")]
        shape: SplineShape,
    },
    /// An ellipse, or an elliptic arc running counter-clockwise from
    /// `arc[0]` to `arc[1]` (docs/design/sketch-ellipse.md).
    /// `major` runs from the centre to the end of the first semi-axis (its
    /// length is that semi-axis, the semimajor axis); `minor` is the
    /// other semi-axis, at a quarter turn counter-clockwise from `major`.
    /// Neither is required to be the longer. The arc's ends lie on the
    /// ellipse (the sketch solver keeps them there).
    Ellipse {
        center: DVec2,
        major: DVec2,
        minor: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arc: Option<[DVec2; 2]>,
    },
}

/// The frame of an ellipse: centre, unit direction of the first semi-axis,
/// and the two semi-axes `a` (along it) and `b` (a quarter turn
/// counter-clockwise from it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EllipseFrame {
    pub center: DVec2,
    pub u: DVec2,
    pub a: f64,
    pub b: f64,
}

impl EllipseFrame {
    /// The frame of an ellipse given by its centre, the vector to the end of
    /// its first semi-axis and its second semi-axis; `None` when either
    /// semi-axis has no length.
    pub fn new(center: DVec2, major: DVec2, minor: f64) -> Option<EllipseFrame> {
        let a = major.length();
        let u = major.try_normalize()?;
        (a > EPS && minor > EPS && minor.is_finite()).then_some(EllipseFrame {
            center,
            u,
            a,
            b: minor,
        })
    }

    /// The unit direction of the second semi-axis.
    pub fn v(&self) -> DVec2 {
        self.u.perp()
    }

    /// The point at eccentric angle `t`.
    pub fn at(&self, t: f64) -> DVec2 {
        self.center + self.u * (self.a * t.cos()) + self.v() * (self.b * t.sin())
    }

    /// The derivative of [`Self::at`].
    pub fn d1(&self, t: f64) -> DVec2 {
        self.v() * (self.b * t.cos()) - self.u * (self.a * t.sin())
    }

    /// The eccentric angle of `p` (exact for a point on the ellipse; for
    /// another point the angle of its image on the unit circle), in
    /// `(-π, π]`.
    pub fn angle(&self, p: DVec2) -> f64 {
        let d = p - self.center;
        (d.dot(self.v()) / self.b).atan2(d.dot(self.u) / self.a)
    }

    /// `(x/a)² + (y/b)²` in the ellipse's frame: below 1 inside, 1 on it.
    pub fn level(&self, p: DVec2) -> f64 {
        let d = p - self.center;
        (d.dot(self.u) / self.a).powi(2) + (d.dot(self.v()) / self.b).powi(2)
    }

    /// The point of the ellipse nearest to `p` (Newton on the eccentric
    /// angle from the best of a coarse scan).
    pub fn nearest(&self, p: DVec2) -> DVec2 {
        self.at(self.nearest_angle(p))
    }

    /// The eccentric angle of [`Self::nearest`].
    pub fn nearest_angle(&self, p: DVec2) -> f64 {
        let n = 32;
        let mut t = (0..n)
            .map(|k| k as f64 * TAU / n as f64)
            .min_by(|x, y| {
                self.at(*x)
                    .distance_squared(p)
                    .total_cmp(&self.at(*y).distance_squared(p))
            })
            .unwrap_or(0.0);
        for _ in 0..30 {
            // f(t) = (C(t) - p) . C'(t) = 0.
            // C'' = -(C - centre).
            let (c, d1) = (self.at(t), self.d1(t));
            let f = (c - p).dot(d1);
            let df = d1.dot(d1) - (c - p).dot(c - self.center);
            if df <= 1e-300 {
                break;
            }
            let step = f / df;
            t -= step.clamp(-0.5, 0.5);
            if step.abs() < 1e-15 {
                break;
            }
        }
        t
    }

    /// The exact rational B-spline of the ellipse from eccentric angle `t0`
    /// counter-clockwise to `t1` (`t0 < t1 ≤ t0 + 2π`).
    pub fn nurbs(&self, t0: f64, t1: f64) -> Option<BsplineCurve2> {
        BsplineCurve2::ellipse_arc(self.center, self.u * self.a, self.v() * self.b, t0, t1).ok()
    }
}

impl Curve2 {
    /// The curve as a polyline for drawing: a line's ends, a closed circle
    /// (first point repeated), an arc from start to end, a point once, a
    /// spline's samples (closed: the first repeated).
    pub fn polyline(&self) -> Vec<DVec2> {
        match self {
            Curve2::Line { a, b } => vec![*a, *b],
            Curve2::Circle { center, radius } => {
                let mut p = circle_points(*center, *radius);
                p.push(p[0]);
                p
            }
            Curve2::Arc { center, start, end } => arc_points(*center, *start, *end),
            Curve2::Point { p } => vec![*p],
            Curve2::Spline { points, .. } => match self.spline_curve() {
                Some(c) => spline_points(&c),
                None => points.clone(),
            },
            Curve2::Ellipse { center, .. } => match self.exact_curve() {
                Some(c) => spline_points(&c),
                None => vec![*center],
            },
        }
    }

    /// The frame of an ellipse or elliptic arc; `None` for other curves and
    /// a collapsed ellipse.
    pub fn ellipse_frame(&self) -> Option<EllipseFrame> {
        match *self {
            Curve2::Ellipse {
                center,
                major,
                minor,
                ..
            } => EllipseFrame::new(center, major, minor),
            _ => None,
        }
    }

    /// The eccentric angles an ellipse runs over, `t0 < t1`: `[0, 2π]` for
    /// a whole ellipse (from the end of `major`), the arc's ends
    /// counter-clockwise otherwise. `None` for other curves, a collapsed
    /// ellipse and an arc whose ends meet.
    pub fn ellipse_range(&self) -> Option<(EllipseFrame, f64, f64)> {
        let f = self.ellipse_frame()?;
        match *self {
            Curve2::Ellipse { arc: None, .. } => Some((f, 0.0, TAU)),
            Curve2::Ellipse {
                arc: Some([s, e]), ..
            } => {
                let t0 = f.angle(s);
                let mut sweep = (f.angle(e) - t0).rem_euclid(TAU);
                if sweep <= EPS || sweep >= TAU - EPS || !sweep.is_finite() {
                    return None;
                }
                if sweep > TAU {
                    sweep -= TAU;
                }
                Some((f, t0, t0 + sweep))
            }
            _ => None,
        }
    }

    /// The exact B-spline of a curve that is no line, circle or circular
    /// arc: a spline ([`Curve2::spline_curve`]) or an ellipse or elliptic
    /// arc (rational, over its eccentric angles; a whole ellipse starts
    /// and ends at the end of `major`).
    pub fn exact_curve(&self) -> Option<BsplineCurve2> {
        match self {
            Curve2::Spline { .. } => self.spline_curve(),
            Curve2::Ellipse { arc: None, .. } => {
                let f = self.ellipse_frame()?;
                BsplineCurve2::ellipse_closed(f.center, f.u * f.a, f.v() * f.b, 0.0).ok()
            }
            Curve2::Ellipse { .. } => {
                let (f, t0, t1) = self.ellipse_range()?;
                f.nurbs(t0, t1)
            }
            _ => None,
        }
    }

    /// Is the curve closed on itself (a circle, a closed spline, a whole
    /// ellipse)?
    pub fn is_closed_curve(&self) -> bool {
        matches!(
            self,
            Curve2::Circle { .. }
                | Curve2::Spline { closed: true, .. }
                | Curve2::Ellipse { arc: None, .. }
        )
    }

    /// The B-spline of a [`Curve2::Spline`]: cubic (lower with fewer
    /// points), chord-length parameters, through every point in order.
    /// `None` for other curves and for points that do not make a curve
    /// (fewer than two, three when closed, or two equal neighbours).
    pub fn spline_curve(&self) -> Option<BsplineCurve2> {
        let Curve2::Spline {
            points,
            closed,
            start_tangent,
            end_tangent,
            shape,
        } = self
        else {
            return None;
        };
        if !shape.is_default() {
            return shape.curve(points, *closed, [*start_tangent, *end_tangent]);
        }
        spline_through(points, *closed, *start_tangent, *end_tangent)
    }
}

/// The interpolating B-spline of a sketch spline (see
/// [`Curve2::spline_curve`]). Tangents are ignored when `closed`.
pub fn spline_through(
    points: &[DVec2],
    closed: bool,
    start_tangent: Option<DVec2>,
    end_tangent: Option<DVec2>,
) -> Option<BsplineCurve2> {
    let usable = |t: Option<DVec2>| t.filter(|d| d.is_finite() && d.length() > EPS);
    let opts = Interpolation {
        closed,
        start_tangent: if closed { None } else { usable(start_tangent) },
        end_tangent: if closed { None } else { usable(end_tangent) },
        ..Default::default()
    };
    BsplineCurve2::interpolate(points, &opts).ok()
}

/// Points along a B-spline from its start to its end (both included; a
/// closed curve repeats its first point), at most one segment angle of
/// [`CIRCLE_SEGMENTS`] of tangent turn apart.
pub fn spline_points(c: &BsplineCurve2) -> Vec<DVec2> {
    let [a, b] = c.domain();
    crate::spline::sample_params(c, a, b, CIRCLE_SEGMENTS)
        .into_iter()
        .map(|t| c.eval(t))
        .collect()
}

/// The counter-clockwise sweep from `start` to `end` around `center`, in
/// `[0, 2π)`. NaN for NaN input.
pub fn arc_sweep(center: DVec2, start: DVec2, end: DVec2) -> f64 {
    let (u, v) = (start - center, end - center);
    let a = u.perp_dot(v).atan2(u.dot(v));
    if a < 0.0 {
        a + TAU
    } else {
        a
    }
}

/// The point in the middle of the arc.
pub fn arc_mid(center: DVec2, start: DVec2, end: DVec2) -> DVec2 {
    let half = arc_sweep(center, start, end) / 2.0;
    center + DVec2::from_angle(half).rotate(start - center)
}

/// Points along the arc from `start` to `end` (both included), at most one
/// segment angle of [`CIRCLE_SEGMENTS`] apart.
pub fn arc_points(center: DVec2, start: DVec2, end: DVec2) -> Vec<DVec2> {
    let sweep = arc_sweep(center, start, end);
    let n = ((sweep / TAU * CIRCLE_SEGMENTS as f64).ceil() as usize).max(1);
    let r = start - center;
    let mut pts: Vec<DVec2> = (0..n)
        .map(|k| center + DVec2::from_angle(sweep * k as f64 / n as f64).rotate(r))
        .collect();
    pts.push(end);
    pts
}

/// One edge of a [`LoopKind::Chain`] loop, from `points[i]` to `points[i + 1]`.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line,
    /// A circular arc around `center`; `ccw` when the edge runs
    /// counter-clockwise around it.
    Arc {
        center: DVec2,
        radius: f64,
        ccw: bool,
    },
    /// The whole of a B-spline, from its start to its end (`reversed`: from
    /// its end to its start). A closed spline is the only edge of its loop
    /// (one point, the curve's start).
    Spline {
        curve: Arc<BsplineCurve2>,
        reversed: bool,
    },
}

impl Seg {
    fn flipped(&self) -> Seg {
        match self {
            Seg::Line => Seg::Line,
            Seg::Arc {
                center,
                radius,
                ccw,
            } => Seg::Arc {
                center: *center,
                radius: *radius,
                ccw: !ccw,
            },
            Seg::Spline { curve, reversed } => Seg::Spline {
                curve: curve.clone(),
                reversed: !reversed,
            },
        }
    }

    /// Points along the edge from `a` to `b`, `a` included, `b` not.
    pub fn samples(&self, a: DVec2, b: DVec2) -> Vec<DVec2> {
        match self {
            Seg::Line => vec![a],
            Seg::Arc { center, ccw, .. } => {
                let mut pts = if *ccw {
                    arc_points(*center, a, b)
                } else {
                    let mut p = arc_points(*center, b, a);
                    p.reverse();
                    p
                };
                pts.pop();
                pts
            }
            Seg::Spline { curve, reversed } => {
                let mut pts = spline_points(curve);
                if *reversed {
                    pts.reverse();
                }
                // The corners are exact; the curve's ends agree to rounding.
                pts[0] = a;
                pts.pop();
                pts
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoopKind {
    /// A closed chain of edges through `points`, straight or arcs
    /// (`Loop::segs`).
    Chain,
    /// A full circle; `points` is only its polygonal approximation.
    Circle { center: DVec2, radius: f64 },
}

#[derive(Clone, Debug)]
pub struct Loop {
    /// The corners of a chain; for a circle, its polygonal approximation.
    pub points: Vec<DVec2>,
    pub kind: LoopKind,
    /// Index (into the curves given to `find_loops`) of the curve each edge comes
    /// from: for `Chain`, `src[i]` made the edge `points[i] -> points[i + 1]`;
    /// for a circle it has one entry.
    pub src: Vec<usize>,
    /// For `Chain`, what edge `i` is; empty for a circle.
    pub segs: Vec<Seg>,
}

pub fn area(points: &[DVec2]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| points[i].perp_dot(points[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}

pub fn contains(points: &[DVec2], p: DVec2) -> bool {
    let n = points.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

impl Loop {
    /// A chain of straight edges through `points`.
    pub fn polygon(points: Vec<DVec2>, src: Vec<usize>) -> Loop {
        Loop {
            segs: vec![Seg::Line; points.len()],
            points,
            kind: LoopKind::Chain,
            src,
        }
    }

    pub fn reversed(&self) -> Loop {
        let n = self.points.len();
        let (src, segs) = match self.kind {
            LoopKind::Circle { .. } => (self.src.clone(), self.segs.clone()),
            // Reversed edge j runs from old point n-1-j to n-2-j: old edge n-2-j.
            LoopKind::Chain => (
                (0..n).map(|j| self.src[(2 * n - 2 - j) % n]).collect(),
                (0..n)
                    .map(|j| self.segs[(2 * n - 2 - j) % n].flipped())
                    .collect(),
            ),
        };
        Loop {
            points: self.points.iter().rev().copied().collect(),
            kind: self.kind,
            src,
            segs,
        }
    }

    /// The boundary as a polygon: the corners with the arcs sampled (for
    /// orientation, containment and triangulation).
    pub fn outline(&self) -> Vec<DVec2> {
        match self.kind {
            LoopKind::Circle { .. } => self.points.clone(),
            LoopKind::Chain => {
                let n = self.points.len();
                (0..n)
                    .flat_map(|i| self.segs[i].samples(self.points[i], self.points[(i + 1) % n]))
                    .collect()
            }
        }
    }

    /// The exact enclosed area, positive for a counter-clockwise loop: the
    /// polygon of the corners plus the circular segments of the arcs.
    pub fn exact_area(&self) -> f64 {
        match self.kind {
            LoopKind::Circle { radius, .. } => std::f64::consts::PI * radius * radius,
            LoopKind::Chain => {
                let n = self.points.len();
                let mut total = area(&self.points);
                for i in 0..n {
                    let (a, b) = (self.points[i], self.points[(i + 1) % n]);
                    if let Seg::Spline { curve, reversed } = &self.segs[i] {
                        // The area swept from the origin by the curve, less
                        // the chord's triangle counted by the polygon.
                        let [lo, hi] = curve.domain();
                        let swept = crate::spline::swept_area(curve, lo, hi);
                        let swept = if *reversed { -swept } else { swept };
                        total += swept - a.perp_dot(b) / 2.0;
                    }
                    if let Seg::Arc {
                        center,
                        radius,
                        ccw,
                    } = self.segs[i]
                    {
                        let sweep = if ccw {
                            arc_sweep(center, a, b)
                        } else {
                            arc_sweep(center, b, a)
                        };
                        // Between the chord and the arc: on the left of the
                        // chord when the edge runs clockwise around the centre.
                        let segment = radius * radius * (sweep - sweep.sin()) / 2.0;
                        total += if ccw { segment } else { -segment };
                    }
                }
                total
            }
        }
    }
}

pub fn circle_points(center: DVec2, radius: f64) -> Vec<DVec2> {
    (0..CIRCLE_SEGMENTS)
        .map(|k| {
            let t = k as f64 / CIRCLE_SEGMENTS as f64 * std::f64::consts::TAU;
            center + DVec2::new(t.cos(), t.sin()) * radius
        })
        .collect()
}

/// An arc or line as `find_loops` chains it: its two ends and what the edge
/// from the first to the second is.
fn chain_piece(c: &Curve2, tol: f64) -> Option<(DVec2, DVec2, Seg)> {
    match *c {
        Curve2::Line { a, b } if a.distance(b) > tol => Some((a, b, Seg::Line)),
        Curve2::Spline { closed: false, .. } | Curve2::Ellipse { arc: Some(_), .. } => {
            let curve = c.exact_curve()?;
            let (a, b) = match *c {
                Curve2::Spline { ref points, .. } => (points[0], points[points.len() - 1]),
                _ => (curve.start(), curve.end()),
            };
            (a.distance(b) > tol).then(|| {
                (
                    a,
                    b,
                    Seg::Spline {
                        curve: Arc::new(curve),
                        reversed: false,
                    },
                )
            })
        }
        Curve2::Arc { center, start, end } => {
            let radius = start.distance(center);
            let sweep = arc_sweep(center, start, end);
            // A closed or collapsed arc is no edge (its ends would coincide).
            (radius > tol && start.distance(end) > tol && sweep.is_finite()).then_some((
                start,
                end,
                Seg::Arc {
                    center,
                    radius,
                    ccw: true,
                },
            ))
        }
        _ => None,
    }
}

/// Closed loops found in the curves, all counter-clockwise. Open chains are
/// ignored; so are points.
pub fn find_loops(curves: &[Curve2], tol: f64) -> Vec<Loop> {
    let mut loops = Vec::new();
    let mut segs: Vec<(DVec2, DVec2, Seg, usize)> = Vec::new();
    for (index, c) in curves.iter().enumerate() {
        match *c {
            Curve2::Circle { center, radius } if radius > tol => loops.push(Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: vec![index],
                segs: Vec::new(),
            }),
            // A closed spline or a whole ellipse is a loop of one edge
            // through one corner.
            Curve2::Spline { closed: true, .. } | Curve2::Ellipse { arc: None, .. } => {
                if let Some(curve) = c.exact_curve() {
                    let found = Loop {
                        points: vec![curve.eval(curve.domain()[0])],
                        kind: LoopKind::Chain,
                        src: vec![index],
                        segs: vec![Seg::Spline {
                            curve: Arc::new(curve),
                            reversed: false,
                        }],
                    };
                    let a = found.exact_area();
                    if a.abs() > EPS {
                        loops.push(if a < 0.0 { found.reversed() } else { found });
                    }
                }
            }
            _ => {
                if let Some((a, b, seg)) = chain_piece(c, tol) {
                    segs.push((a, b, seg, index));
                }
            }
        }
    }

    let mut used = vec![false; segs.len()];
    for s in 0..segs.len() {
        if used[s] {
            continue;
        }
        used[s] = true;
        let start = segs[s].0;
        let mut end = segs[s].1;
        let mut points = vec![start];
        let mut src = vec![segs[s].3];
        let mut kinds = vec![segs[s].2.clone()];
        let closed = loop {
            if end.distance(start) <= tol {
                break true;
            }
            let next = (0..segs.len()).find(|&k| {
                !used[k] && (segs[k].0.distance(end) <= tol || segs[k].1.distance(end) <= tol)
            });
            let Some(k) = next else { break false };
            used[k] = true;
            points.push(end);
            src.push(segs[k].3);
            if segs[k].0.distance(end) <= tol {
                end = segs[k].1;
                kinds.push(segs[k].2.clone());
            } else {
                end = segs[k].0;
                kinds.push(segs[k].2.flipped());
            }
        };
        if !closed {
            continue;
        }
        let found = Loop {
            points,
            kind: LoopKind::Chain,
            src,
            segs: kinds,
        };
        let a = found.exact_area();
        // Two straight edges back and forth enclose nothing.
        if found.points.len() >= 2 && a.abs() > EPS {
            loops.push(if a < 0.0 { found.reversed() } else { found });
        }
    }
    loops
}

/// A chain of profile curves joined end to end, open or closed: the input
/// of a surface extrusion or revolution (open profiles, surfaces G4,
/// docs/design/surface-extrude-revolve.md).
///
/// Edge `i` (`segs[i]`, made by curve `src[i]`) runs from `points[i]` to
/// `points[i + 1]`; an open path has one point more than edges, a closed
/// one as many (its last edge runs back to `points[0]`). A closed path of
/// one edge is a whole circle (`Seg::Arc`, counter-clockwise from its one
/// point round to it) or a closed spline.
#[derive(Clone, Debug)]
pub struct Path {
    pub points: Vec<DVec2>,
    pub segs: Vec<Seg>,
    pub src: Vec<usize>,
    pub closed: bool,
}

impl Path {
    /// The end point of edge `i`.
    pub fn end_of(&self, i: usize) -> DVec2 {
        self.points[(i + 1) % self.points.len()]
    }

    /// Is edge `i` a whole turn (the only edge of a closed path)?
    pub fn is_whole(&self, i: usize) -> bool {
        self.closed && self.segs.len() == 1 && i == 0
    }

    /// Points along the path (the arcs and splines sampled), for finding
    /// which side of a line it lies on.
    pub fn outline(&self) -> Vec<DVec2> {
        let mut out = Vec::new();
        for i in 0..self.segs.len() {
            let (a, b) = (self.points[i], self.end_of(i));
            match &self.segs[i] {
                Seg::Arc { center, radius, .. } if self.is_whole(i) => {
                    out.extend(circle_points(*center, *radius));
                }
                seg => out.extend(seg.samples(a, b)),
            }
        }
        if !self.closed {
            out.push(self.points[self.points.len() - 1]);
        }
        out
    }
}

/// Why the curves do not make paths.
#[derive(Clone, Debug, PartialEq)]
pub enum PathError {
    /// No line, arc, circle or spline (points only, or nothing).
    Empty,
    /// Three or more curves end at `point`: the profile branches there.
    /// `curves` are the curves that meet.
    Branch { point: DVec2, curves: Vec<usize> },
}

impl std::fmt::Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PathError::Empty => write!(f, "no curve to make a profile of"),
            PathError::Branch { point, curves } => write!(
                f,
                "curves {curves:?} meet at ({}, {}): the profile branches",
                point.x, point.y
            ),
        }
    }
}

impl std::error::Error for PathError {}

/// The curves cut into paths: open chains and closed loops of lines, arcs
/// and open splines joined where their ends meet (within `tol`), and every
/// circle and closed spline a closed path of its own. Points are left out.
/// A path is travelled so that its lowest curve runs forward; paths come
/// in the order of their lowest curve. Refused: no curve at all, and a
/// point where three or more curve ends meet (a branching profile).
pub fn find_paths(curves: &[Curve2], tol: f64) -> Result<Vec<Path>, PathError> {
    let mut out: Vec<(usize, Path)> = Vec::new();
    let mut pieces: Vec<(DVec2, DVec2, Seg, usize)> = Vec::new();
    for (index, c) in curves.iter().enumerate() {
        match *c {
            Curve2::Circle { center, radius } if radius > tol => out.push((
                index,
                Path {
                    points: vec![center + DVec2::new(radius, 0.0)],
                    segs: vec![Seg::Arc {
                        center,
                        radius,
                        ccw: true,
                    }],
                    src: vec![index],
                    closed: true,
                },
            )),
            Curve2::Spline { closed: true, .. } | Curve2::Ellipse { arc: None, .. } => {
                if let Some(curve) = c.exact_curve() {
                    out.push((
                        index,
                        Path {
                            points: vec![curve.eval(curve.domain()[0])],
                            segs: vec![Seg::Spline {
                                curve: Arc::new(curve),
                                reversed: false,
                            }],
                            src: vec![index],
                            closed: true,
                        },
                    ));
                }
            }
            _ => {
                if let Some((a, b, seg)) = chain_piece(c, tol) {
                    pieces.push((a, b, seg, index));
                }
            }
        }
    }
    // The ends of the pieces meeting at each point.
    let ends: Vec<(usize, bool, DVec2)> = pieces
        .iter()
        .enumerate()
        .flat_map(|(k, p)| [(k, false, p.0), (k, true, p.1)])
        .collect();
    let at = |p: DVec2| -> Vec<(usize, bool)> {
        ends.iter()
            .filter(|e| e.2.distance(p) <= tol)
            .map(|e| (e.0, e.1))
            .collect()
    };
    for &(_, _, p) in &ends {
        let meet = at(p);
        if meet.len() >= 3 {
            let mut curves: Vec<usize> = meet.iter().map(|m| pieces[m.0].3).collect();
            curves.sort_unstable();
            curves.dedup();
            return Err(PathError::Branch { point: p, curves });
        }
    }
    let mut used = vec![false; pieces.len()];
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        // (piece, travelled backwards) from `first` forwards, then from
        // its start backwards.
        let mut chain: Vec<(usize, bool)> = vec![(first, false)];
        let mut closed = false;
        let next = |k: usize, from_end: bool, used: &[bool]| -> Option<(usize, bool)> {
            let p = if from_end { pieces[k].1 } else { pieces[k].0 };
            at(p).into_iter().find(|&(j, _)| j != k && !used[j])
        };
        // Forwards: leave each piece by its travelled end.
        loop {
            let &(k, rev) = chain.last().expect("chain has a piece");
            let end = if rev { pieces[k].0 } else { pieces[k].1 };
            if chain.len() > 1 && end.distance(pieces[first].0) <= tol {
                closed = true;
                break;
            }
            match next(k, !rev, &used) {
                // Entered at its end: travelled backwards.
                Some((j, at_end)) => {
                    used[j] = true;
                    chain.push((j, at_end));
                }
                None => break,
            }
        }
        if !closed {
            let mut back: Vec<(usize, bool)> = Vec::new();
            let mut cur = (first, false);
            // Backwards from the first piece's start.
            while let Some((j, at_end)) = next(cur.0, cur.1, &used) {
                used[j] = true;
                // Entered at its end going backwards: travelled forwards.
                let step = (j, !at_end);
                back.push(step);
                // Go on from its other end.
                cur = (j, !at_end);
            }
            back.reverse();
            back.extend(chain);
            chain = back;
        }
        let travelled = |&(k, rev): &(usize, bool)| {
            let (a, b, seg, _) = &pieces[k];
            if rev {
                (*b, *a, seg.flipped())
            } else {
                (*a, *b, seg.clone())
            }
        };
        let mut points: Vec<DVec2> = chain.iter().map(|c| travelled(c).0).collect();
        if !closed {
            points.push(travelled(chain.last().expect("chain has a piece")).1);
        }
        let lowest = chain.iter().map(|c| pieces[c.0].3).min().unwrap_or(0);
        out.push((
            lowest,
            Path {
                points,
                segs: chain.iter().map(|c| travelled(c).2).collect(),
                src: chain.iter().map(|c| pieces[c.0].3).collect(),
                closed,
            },
        ));
    }
    if out.is_empty() {
        return Err(PathError::Empty);
    }
    out.sort_by_key(|p| p.0);
    Ok(out.into_iter().map(|p| p.1).collect())
}

fn cross(o: DVec2, a: DVec2, b: DVec2) -> f64 {
    (a - o).perp_dot(b - o)
}

fn segments_touch(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    (d1 * d2 <= 0.0) && (d3 * d4 <= 0.0) && !(d1 == 0.0 && d2 == 0.0)
}

/// Is `target` visible from inside the polygon corner at position `i`?
fn in_cone(pts: &[DVec2], poly: &[usize], i: usize, target: DVec2) -> bool {
    let n = poly.len();
    let a = pts[poly[(i + n - 1) % n]];
    let b = pts[poly[i]];
    let c = pts[poly[(i + 1) % n]];
    let c1 = (b - a).perp_dot(target - b);
    let c2 = (c - b).perp_dot(target - b);
    if cross(a, b, c) > 0.0 {
        c1 > 0.0 && c2 > 0.0
    } else {
        c1 > 0.0 || c2 > 0.0
    }
}

/// Triangulates a polygon (counter-clockwise `outer`, clockwise `holes`).
/// Returns all points (outer first, then holes) and counter-clockwise triangles.
pub fn triangulate(outer: &[DVec2], hole_rings: &[Vec<DVec2>]) -> (Vec<DVec2>, Vec<[usize; 3]>) {
    let (pts, poly) = merge_holes(outer, hole_rings);
    let tris = ear_clip(&pts, poly);
    (pts, tris)
}

/// The edges of the polygon and of the holes while holes are joined: the
/// edges of the outer boundary and of every hole (they stay edges, of a hole
/// or of the polygon once the hole is joined) and the bridges made so far,
/// in a uniform grid of their boxes.
struct EdgeGrid {
    lo: DVec2,
    cell: f64,
    n: usize,
    cells: Vec<Vec<usize>>,
    edges: Vec<(DVec2, DVec2)>,
}

impl EdgeGrid {
    fn new(rings: &[&[DVec2]]) -> EdgeGrid {
        let all = rings.iter().flat_map(|r| r.iter());
        let (lo, hi) = all.fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let count: usize = rings.iter().map(|r| r.len()).sum();
        let n = ((count as f64).sqrt().ceil() as usize).clamp(1, 512);
        let cell = (hi - lo).max_element().max(1e-12) / n as f64;
        let mut grid = EdgeGrid {
            lo,
            cell,
            n,
            cells: vec![Vec::new(); n * n],
            edges: Vec::new(),
        };
        for ring in rings {
            for k in 0..ring.len() {
                grid.add(ring[k], ring[(k + 1) % ring.len()]);
            }
        }
        grid
    }

    fn at(&self, p: DVec2) -> (usize, usize) {
        let q = (p - self.lo) / self.cell;
        let clamp = |v: f64| (v.max(0.0) as usize).min(self.n - 1);
        (clamp(q.x), clamp(q.y))
    }

    fn cells_of(&self, a: DVec2, b: DVec2) -> impl Iterator<Item = usize> + '_ {
        let (x0, y0) = self.at(a.min(b));
        let (x1, y1) = self.at(a.max(b));
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| y * self.n + x))
    }

    fn add(&mut self, u: DVec2, v: DVec2) {
        let e = self.edges.len();
        self.edges.push((u, v));
        let cells: Vec<usize> = self.cells_of(u, v).collect();
        for c in cells {
            self.cells[c].push(e);
        }
    }

    /// Does an edge without an end at `p` or `q` touch the segment `p q`?
    /// An edge that does has a box meeting the segment's, so shares a cell
    /// with it.
    fn blocks(&self, p: DVec2, q: DVec2) -> bool {
        self.cells_of(p, q)
            .flat_map(|c| self.cells[c].iter())
            .any(|&e| {
                let (u, v) = self.edges[e];
                u != p && u != q && v != p && v != q && segments_touch(p, q, u, v)
            })
    }
}

/// A hole vertex's bound: (a lower bound of the squared bridge length,
/// hole, hole vertex), ordered in that order.
#[derive(Clone, Copy, PartialEq)]
struct Bound(f64, usize, usize);

impl Eq for Bound {}

impl PartialOrd for Bound {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Bound {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .total_cmp(&other.0)
            .then(self.1.cmp(&other.1))
            .then(self.2.cmp(&other.2))
    }
}

/// Can a bridge from the polygon corner at position `pi` to `q` be made:
/// seen from inside the corner, crossing or touching no edge of the
/// polygon or of the holes (other than at its own ends)?
fn bridge_free(pts: &[DVec2], poly: &[usize], edges: &EdgeGrid, pi: usize, q: DVec2) -> bool {
    in_cone(pts, poly, pi, q) && !edges.blocks(pts[poly[pi]], q)
}

/// All points (outer first, then holes) and one polygon through them in
/// which every hole is joined to the outer boundary by a bridge edge.
///
/// Each step makes the shortest bridge (polygon vertex, hole vertex) that
/// `bridge_free` allows; of equal ones, the first in the order (hole, hole
/// vertex, polygon position). Every hole vertex keeps a lower bound of the
/// bridges from it (its distance to the nearest vertex of the outer
/// boundary, lowered to its distance to the box of every hole that joins),
/// so only the hole vertices whose bound does not exceed the best bridge
/// found are tried, nearest polygon vertices first.
/// The result is that of trying every pair at every step
/// (`tests::merge_holes_by_every_pair`) without its cost, which grows with the
/// fourth power of the holes (seconds for a plate with a hundred holes).
pub fn merge_holes(outer: &[DVec2], hole_rings: &[Vec<DVec2>]) -> (Vec<DVec2>, Vec<usize>) {
    let mut pts = outer.to_vec();
    let mut poly: Vec<usize> = (0..pts.len()).collect();
    let mut holes: Vec<Vec<usize>> = Vec::new();
    for h in hole_rings {
        holes.push((pts.len()..pts.len() + h.len()).collect());
        pts.extend(h);
    }
    let rings: Vec<&[DVec2]> = std::iter::once(outer)
        .chain(hole_rings.iter().map(|h| h.as_slice()))
        .collect();
    let mut edges = EdgeGrid::new(&rings);
    let nearest = |pts: &[DVec2], from: usize, to: &[usize]| {
        to.iter()
            .map(|&k| pts[k].distance_squared(pts[from]))
            .fold(f64::INFINITY, f64::min)
    };
    // For every hole vertex, a lower bound of the squared length of a
    // bridge from it.
    let mut near: Vec<Vec<f64>> = holes
        .iter()
        .map(|hole| hole.iter().map(|&hv| nearest(&pts, hv, &poly)).collect())
        .collect();
    // (distance, hole, hole vertex, polygon position): does `c` come
    // before `b`?
    type Bridge = (f64, usize, usize, usize);
    let before = |c: Bridge, b: Option<Bridge>| {
        b.is_none_or(|b| {
            c.0.total_cmp(&b.0)
                .then(c.1.cmp(&b.1))
                .then(c.2.cmp(&b.2))
                .then(c.3.cmp(&b.3))
                .is_lt()
        })
    };

    // Merge every hole into the outer polygon through a bridge edge.
    while !holes.is_empty() {
        // The hole vertices by their bound, least first (a heap: only the
        // first few are taken).
        let mut from: std::collections::BinaryHeap<std::cmp::Reverse<Bound>> = near
            .iter()
            .enumerate()
            .flat_map(|(h, n)| {
                n.iter()
                    .enumerate()
                    .map(move |(hi, &d)| std::cmp::Reverse(Bound(d, h, hi)))
            })
            .collect();
        let mut best: Option<Bridge> = None;
        while let Some(std::cmp::Reverse(Bound(bound, h, hi))) = from.pop() {
            if best.is_some_and(|b| bound > b.0) {
                break;
            }
            let hv = holes[h][hi];
            // Only polygon vertices no farther than the best bridge so far
            // can give a better one.
            let mut to: Vec<(f64, usize)> = poly
                .iter()
                .enumerate()
                .map(|(pi, &pv)| (pts[pv].distance_squared(pts[hv]), pi))
                .filter(|&(d, _)| best.is_none_or(|b| d <= b.0))
                .collect();
            to.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (d, pi) in to {
                if !before((d, h, hi, pi), best) {
                    break;
                }
                if bridge_free(&pts, &poly, &edges, pi, pts[hv]) {
                    best = Some((d, h, hi, pi));
                    break;
                }
            }
        }
        let Some((_, h, hi, pi)) = best else { break };
        let hole = holes.remove(h);
        near.remove(h);
        edges.add(pts[poly[pi]], pts[hole[hi]]);
        // The joined hole's vertices are polygon vertices now: no vertex is
        // nearer to them than to their box, which keeps the bounds low
        // enough (they only decide which hole vertices are tried).
        let (box_lo, box_hi) = hole.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), &k| (lo.min(pts[k]), hi.max(pts[k])),
        );
        for (other, n) in holes.iter().zip(near.iter_mut()) {
            for (&hv, d) in other.iter().zip(n.iter_mut()) {
                let p = pts[hv];
                *d = d.min((p - p.clamp(box_lo, box_hi)).length_squared());
            }
        }
        let mut merged = poly[..=pi].to_vec();
        merged.extend((0..=hole.len()).map(|k| hole[(hi + k) % hole.len()]));
        merged.extend(&poly[pi..]);
        poly = merged;
    }
    (pts, poly)
}

/// Is the corner `a b c` an ear of the polygon: convex, and no other vertex of
/// the polygon inside or on it?
pub fn is_ear(pts: &[DVec2], poly: &[usize], a: DVec2, b: DVec2, c: DVec2) -> bool {
    cross(a, b, c) > EPS
        && !poly.iter().any(|&k| {
            let p = pts[k];
            p != a
                && p != b
                && p != c
                && cross(a, b, p) >= -EPS
                && cross(b, c, p) >= -EPS
                && cross(c, a, p) >= -EPS
        })
}

/// The vertices of a polygon in a uniform grid, for [`is_ear`]'s question
/// asked of the few vertices near the corner instead of all of them. A
/// vertex index may stand in the polygon more than once (the two ends of a
/// bridge); it is in the grid while it stands there at least once.
struct VertexGrid {
    lo: DVec2,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<usize>>,
    uses: Vec<u32>,
}

impl VertexGrid {
    fn new(pts: &[DVec2], poly: &[usize]) -> VertexGrid {
        let (lo, hi) = poly.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), &k| (lo.min(pts[k]), hi.max(pts[k])),
        );
        let size = (hi - lo).max(DVec2::splat(1e-12));
        let side = ((poly.len() as f64).sqrt().ceil() as usize).clamp(1, 1024);
        let cell = size.x.max(size.y) / side as f64;
        let nx = ((size.x / cell) as usize + 1).min(2048);
        let ny = ((size.y / cell) as usize + 1).min(2048);
        let mut grid = VertexGrid {
            lo,
            cell,
            nx,
            ny,
            cells: vec![Vec::new(); nx * ny],
            uses: vec![0; pts.len()],
        };
        for &k in poly {
            if grid.uses[k] == 0 {
                let (x, y) = grid.at(pts[k]);
                grid.cells[y * nx + x].push(k);
            }
            grid.uses[k] += 1;
        }
        grid
    }

    fn at(&self, p: DVec2) -> (usize, usize) {
        let q = (p - self.lo) / self.cell;
        let clamp = |v: f64, n: usize| (v.max(0.0) as usize).min(n - 1);
        (clamp(q.x, self.nx), clamp(q.y, self.ny))
    }

    fn remove(&mut self, k: usize) {
        self.uses[k] -= 1;
    }

    /// The vertices in the polygon within the box `lo..hi`, and maybe a few
    /// more near it.
    fn near(&self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = usize> + '_ {
        let (x0, y0) = self.at(lo);
        let (x1, y1) = self.at(hi);
        (y0..=y1)
            .flat_map(move |y| (x0..=x1).map(move |x| y * self.nx + x))
            .flat_map(move |c| self.cells[c].iter().copied())
            .filter(move |&k| self.uses[k] > 0)
    }

    /// [`is_ear`] asked of the vertices that can answer it: a vertex for
    /// which all three cross products are at least `-EPS` lies in the
    /// corner's triangle grown by `EPS / area` in barycentric terms, whose
    /// box (grown again for rounding) is searched.
    fn is_ear(&self, pts: &[DVec2], a: DVec2, b: DVec2, c: DVec2) -> bool {
        let area = cross(a, b, c);
        if area <= EPS {
            return false;
        }
        let e = EPS / area;
        let grown = [
            a * (1.0 + 2.0 * e) - (b + c) * e,
            b * (1.0 + 2.0 * e) - (c + a) * e,
            c * (1.0 + 2.0 * e) - (a + b) * e,
        ];
        let (lo, hi) = grown.iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let m = DVec2::splat(1e-6 + 1e-9 * (hi - lo).max_element());
        !self.near(lo - m, hi + m).any(|k| {
            let p = pts[k];
            p != a
                && p != b
                && p != c
                && cross(a, b, p) >= -EPS
                && cross(b, c, p) >= -EPS
                && cross(c, a, p) >= -EPS
        })
    }
}

/// Ear clipping of a counter-clockwise polygon (indices into `pts`): the
/// first ear from the start of the polygon is cut, again and again. Which
/// vertices could lie in a corner is looked up in a grid (`VertexGrid`),
/// with the answers of [`is_ear`] (`tests::ears_by_every_vertex`).
pub fn ear_clip(pts: &[DVec2], mut poly: Vec<usize>) -> Vec<[usize; 3]> {
    let mut tris = Vec::new();
    let mut grid = VertexGrid::new(pts, &poly);
    while poly.len() > 3 {
        let n = poly.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (
                pts[poly[(i + n - 1) % n]],
                pts[poly[i]],
                pts[poly[(i + 1) % n]],
            );
            grid.is_ear(pts, a, b, c)
        });
        match ear {
            Some(i) => {
                tris.push([poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]]);
                grid.remove(poly[i]);
                poly.remove(i);
            }
            None => {
                // Degenerate leftovers (collinear or duplicate vertices): drop one.
                let i = (0..n)
                    .find(|&i| {
                        cross(
                            pts[poly[(i + n - 1) % n]],
                            pts[poly[i]],
                            pts[poly[(i + 1) % n]],
                        )
                        .abs()
                            <= EPS
                    })
                    .unwrap_or(0);
                grid.remove(poly[i]);
                poly.remove(i);
            }
        }
    }
    if poly.len() == 3 && cross(pts[poly[0]], pts[poly[1]], pts[poly[2]]) > EPS {
        tris.push([poly[0], poly[1], poly[2]]);
    }
    tris
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) use crate::testing::rect;

    /// The bridges as first written: every pair tried at every step. The
    /// reference of `merge_holes`.
    fn every_pair(outer: &[DVec2], hole_rings: &[Vec<DVec2>]) -> (Vec<DVec2>, Vec<usize>) {
        let mut pts = outer.to_vec();
        let mut poly: Vec<usize> = (0..pts.len()).collect();
        let mut holes: Vec<Vec<usize>> = Vec::new();
        for h in hole_rings {
            holes.push((pts.len()..pts.len() + h.len()).collect());
            pts.extend(h);
        }
        while !holes.is_empty() {
            let mut best: Option<(f64, usize, usize, usize)> = None;
            for (h, hole) in holes.iter().enumerate() {
                for (hi, &hv) in hole.iter().enumerate() {
                    for (pi, &pv) in poly.iter().enumerate() {
                        let d = pts[pv].distance_squared(pts[hv]);
                        if best.is_some_and(|b| b.0 <= d) || !in_cone(&pts, &poly, pi, pts[hv]) {
                            continue;
                        }
                        let (p, q) = (pts[pv], pts[hv]);
                        let blocked = std::iter::once(&poly).chain(holes.iter()).any(|ring| {
                            (0..ring.len()).any(|k| {
                                let (u, v) = (pts[ring[k]], pts[ring[(k + 1) % ring.len()]]);
                                u != p && u != q && v != p && v != q && segments_touch(p, q, u, v)
                            })
                        });
                        if !blocked {
                            best = Some((d, h, hi, pi));
                        }
                    }
                }
            }
            let Some((_, h, hi, pi)) = best else { break };
            let hole = holes.remove(h);
            let mut merged = poly[..=pi].to_vec();
            merged.extend((0..=hole.len()).map(|k| hole[(hi + k) % hole.len()]));
            merged.extend(&poly[pi..]);
            poly = merged;
        }
        (pts, poly)
    }

    /// Plates with many holes, a regular grid (equal distances everywhere),
    /// square holes, holes close to each other and to the boundary, random
    /// rings: the same bridges, in the same polygon, as trying every pair.
    #[test]
    fn merge_holes_by_every_pair() {
        let ring = |c: DVec2, r: f64, n: usize, turn: f64| -> Vec<DVec2> {
            (0..n)
                .rev()
                .map(|k| {
                    let a = k as f64 / n as f64 * TAU + turn;
                    c + r * DVec2::new(a.cos(), a.sin())
                })
                .collect()
        };
        let square = |w: f64| {
            vec![
                DVec2::new(0.0, 0.0),
                DVec2::new(w, 0.0),
                DVec2::new(w, w),
                DVec2::new(0.0, w),
            ]
        };
        let mut seed = 0x5eed_u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut cases: Vec<(Vec<DVec2>, Vec<Vec<DVec2>>)> = Vec::new();
        let grid = (0..5)
            .flat_map(|i| (0..4).map(move |j| (i, j)))
            .map(|(i, j)| {
                let c = DVec2::new(10.0 + 20.0 * f64::from(i), 10.0 + 20.0 * f64::from(j));
                ring(c, 4.0, 16, 0.0)
            })
            .collect();
        cases.push((square(100.0), grid));
        let squares = (0..3)
            .map(|i| {
                let o = DVec2::new(5.0 + 12.0 * f64::from(i), 5.0);
                vec![
                    o,
                    o + DVec2::new(0.0, 6.0),
                    o + DVec2::new(6.0, 6.0),
                    o + DVec2::new(6.0, 0.0),
                ]
            })
            .collect();
        cases.push((square(50.0), squares));
        for _ in 0..30 {
            let mut circles: Vec<(DVec2, f64)> = Vec::new();
            let n = 1 + (rnd() * 12.0) as usize;
            while circles.len() < n {
                let r = 0.5 + rnd() * 6.0;
                let span = 99.0 - 2.0 * r;
                let c = DVec2::new(r + 0.5 + rnd() * span, r + 0.5 + rnd() * span);
                if circles.iter().all(|(d, s)| d.distance(c) > r + s + 0.05) {
                    circles.push((c, r));
                }
            }
            let rings = circles
                .iter()
                .map(|(c, r)| ring(*c, *r, 3 + (rnd() * 30.0) as usize, rnd()))
                .collect();
            cases.push((square(100.0), rings));
        }
        // Collinear points and a hole touching another's box.
        let mut outer = square(40.0);
        outer.insert(1, DVec2::new(20.0, 0.0));
        outer.insert(1, DVec2::new(10.0, 0.0));
        cases.push((
            outer,
            vec![
                ring(DVec2::new(10.0, 10.0), 5.0, 8, 0.0),
                ring(DVec2::new(20.0, 10.0), 5.0, 8, 0.0),
                ring(DVec2::new(30.0, 30.0), 3.0, 4, 0.3),
            ],
        ));
        for (k, (outer, holes)) in cases.iter().enumerate() {
            let merged = merge_holes(outer, holes);
            assert_eq!(merged, every_pair(outer, holes), "case {k}");
            // The ears of the merged polygon, as `is_ear` finds them.
            let (pts, poly) = merged;
            assert_eq!(
                ear_clip(&pts, poly.clone()),
                ears_by_every_vertex(&pts, poly),
                "ears of case {k}"
            );
        }
    }

    /// Ear clipping with every vertex of the polygon asked at every corner:
    /// the reference of `ear_clip`.
    fn ears_by_every_vertex(pts: &[DVec2], mut poly: Vec<usize>) -> Vec<[usize; 3]> {
        let mut tris = Vec::new();
        while poly.len() > 3 {
            let n = poly.len();
            let corner = |i: usize| {
                (
                    pts[poly[(i + n - 1) % n]],
                    pts[poly[i]],
                    pts[poly[(i + 1) % n]],
                )
            };
            match (0..n).find(|&i| {
                let (a, b, c) = corner(i);
                is_ear(pts, &poly, a, b, c)
            }) {
                Some(i) => {
                    tris.push([poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]]);
                    poly.remove(i);
                }
                None => {
                    let i = (0..n)
                        .find(|&i| {
                            let (a, b, c) = corner(i);
                            cross(a, b, c).abs() <= EPS
                        })
                        .unwrap_or(0);
                    poly.remove(i);
                }
            }
        }
        if poly.len() == 3 && cross(pts[poly[0]], pts[poly[1]], pts[poly[2]]) > EPS {
            tris.push([poly[0], poly[1], poly[2]]);
        }
        tris
    }

    /// Random simple polygons (stars around a centre, some vertices on one
    /// line, some repeated) clipped both ways.
    #[test]
    fn ears_of_random_polygons() {
        let mut seed = 0xea25_u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for k in 0..200 {
            let n = 3 + (rnd() * 60.0) as usize;
            let mut pts: Vec<DVec2> = (0..n)
                .map(|i| {
                    let a = i as f64 / n as f64 * TAU;
                    let r = if rnd() < 0.2 { 10.0 } else { 2.0 + rnd() * 8.0 };
                    r * DVec2::new(a.cos(), a.sin())
                })
                .collect();
            if rnd() < 0.3 {
                let j = (rnd() * n as f64) as usize % n;
                pts.insert(j, pts[j]);
            }
            let poly: Vec<usize> = (0..pts.len()).collect();
            assert_eq!(
                ear_clip(&pts, poly.clone()),
                ears_by_every_vertex(&pts, poly),
                "polygon {k}"
            );
        }
    }

    #[test]
    fn rectangle_from_shuffled_lines_is_one_loop() {
        let mut c = rect(0.0, 0.0, 40.0, 20.0);
        c.swap(1, 3);
        if let Curve2::Line { a, b } = c[2] {
            c[2] = Curve2::Line { a: b, b: a };
        }
        let loops = find_loops(&c, 1e-6);
        assert_eq!(loops.len(), 1);
        assert!((area(&loops[0].points) - 800.0).abs() < 1e-9);
    }

    #[test]
    fn each_loop_edge_knows_its_curve() {
        // Clockwise input, so the loop is reversed internally.
        let p = [
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(30.0, 10.0),
            DVec2::new(30.0, 0.0),
        ];
        let c: Vec<Curve2> = (0..4)
            .map(|i| Curve2::Line {
                a: p[i],
                b: p[(i + 1) % 4],
            })
            .collect();
        for l in [
            &find_loops(&c, 1e-6)[0],
            &find_loops(&c, 1e-6)[0].reversed(),
        ] {
            let n = l.points.len();
            for i in 0..n {
                let (a, b) = (l.points[i], l.points[(i + 1) % n]);
                let Curve2::Line { a: ca, b: cb } = c[l.src[i]] else {
                    unreachable!()
                };
                assert!((a == ca && b == cb) || (a == cb && b == ca), "edge {i}");
            }
        }
    }

    #[test]
    fn open_chain_gives_no_loop() {
        assert!(find_loops(&rect(0.0, 0.0, 10.0, 10.0)[..3], 1e-6).is_empty());
    }

    #[test]
    fn plate_with_two_holes_triangulates_to_exact_area() {
        let mut c = rect(0.0, 0.0, 100.0, 50.0);
        c.push(Curve2::Circle {
            center: DVec2::new(25.0, 25.0),
            radius: 10.0,
        });
        c.extend(rect(60.0, 15.0, 85.0, 35.0));
        let regs = regions(&find_loops(&c, 1e-6));
        assert_eq!(regs.len(), 1);
        assert_eq!(regs[0].holes.len(), 2);
        let holes: Vec<_> = regs[0].holes.iter().map(|h| h.points.clone()).collect();
        let (pts, tris) = triangulate(&regs[0].outer.points, &holes);
        let got: f64 = tris
            .iter()
            .map(|t| cross(pts[t[0]], pts[t[1]], pts[t[2]]) / 2.0)
            .sum();
        let circle = area(&circle_points(DVec2::ZERO, 10.0));
        assert!((got - (5000.0 - circle - 500.0)).abs() < 1e-6);
    }

    #[test]
    fn island_inside_hole_is_a_second_region() {
        let mut c = rect(0.0, 0.0, 100.0, 100.0);
        c.extend(rect(20.0, 20.0, 80.0, 80.0));
        c.extend(rect(40.0, 40.0, 60.0, 60.0));
        assert_eq!(regions(&find_loops(&c, 1e-6)).len(), 2);
    }
}
