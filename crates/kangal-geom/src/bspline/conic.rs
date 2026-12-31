// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exact NURBS form of lines, circles and ellipses.
//!
//! An elliptic arc `c + cos θ·X + sin θ·Y` (`X`, `Y` the semi-axis vectors;
//! a circle when they are orthogonal and of equal length) over
//! `[θ0, θ0 + Δ]`, `0 < Δ ≤ 2π`, is cut into `k = ⌈Δ / (π/2)⌉` equal pieces
//! of angle `δ = Δ / k`. Each piece is a rational quadratic Bezier curve:
//! the ends on the arc, the middle point where the end tangents meet,
//! `c + (cos m·X + sin m·Y) / cos(δ/2)` with `m` the middle angle, weighted
//! `cos(δ/2)`. The pieces are joined with double knots placed at the angles
//! of the joints, so the knot values are angles and the domain is
//! `[θ0, θ0 + Δ]`. Between the joints the NURBS parameter is not the angle:
//! [`ParamMap`] converts both ways in closed form, from the half-angle
//! relation of a symmetric quadratic arc,
//! `tan((θ − m)/2) = tan(δ/4)·(2s − 1)` with `s ∈ [0, 1]` the fraction of
//! the piece.

use super::{Bspline, BsplineCurve, BsplineError, Vector};
use crate::curve::Curve;
use std::f64::consts::{FRAC_PI_2, TAU};

/// How the parameter of an exact NURBS form relates to the parameter of the
/// analytic curve or surface direction it was made from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamMap {
    /// The same parameter (lines, the axial direction of cylinders and
    /// cones, both directions of planes).
    Same,
    /// An angle, through the quadratic arc pieces of [`ArcMap`].
    Arc(ArcMap),
}

/// The angle ↔ NURBS parameter relation of an arc made of `pieces` equal
/// rational quadratic pieces over `[start, start + span]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcMap {
    pub start: f64,
    pub span: f64,
    pub pieces: usize,
}

impl ParamMap {
    /// The NURBS parameter of the analytic parameter `x`.
    pub fn to_nurbs(&self, x: f64) -> f64 {
        match self {
            ParamMap::Same => x,
            ParamMap::Arc(a) => a.to_nurbs(x),
        }
    }

    /// The analytic parameter of the NURBS parameter `t`.
    pub fn to_analytic(&self, t: f64) -> f64 {
        match self {
            ParamMap::Same => t,
            ParamMap::Arc(a) => a.to_angle(t),
        }
    }
}

impl ArcMap {
    /// The arc over `[start, start + span]`, `0 < span ≤ 2π`.
    pub fn new(start: f64, span: f64) -> ArcMap {
        let pieces = ((span / FRAC_PI_2) - 1e-9).ceil().max(1.0) as usize;
        ArcMap {
            start,
            span,
            pieces,
        }
    }

    fn delta(&self) -> f64 {
        self.span / self.pieces as f64
    }

    /// Piece index and the fraction of `x` within it, `x` measured from the
    /// start in units of the piece length.
    fn locate(&self, x: f64) -> (usize, f64) {
        let k = (x.floor().max(0.0) as usize).min(self.pieces - 1);
        (k, x - k as f64)
    }

    /// The NURBS parameter of the angle `theta` (clamped to the arc).
    pub fn to_nurbs(&self, theta: f64) -> f64 {
        let d = self.delta();
        let (k, f) = self.locate(((theta - self.start) / d).clamp(0.0, self.pieces as f64));
        let local = f * d - 0.5 * d; // angle from the piece's middle
        let s = 0.5 * ((0.5 * local).tan() / (0.25 * d).tan() + 1.0);
        self.start + (k as f64 + s) * d
    }

    /// The angle of the NURBS parameter `t` (clamped to the arc).
    pub fn to_angle(&self, t: f64) -> f64 {
        let d = self.delta();
        let (k, s) = self.locate(((t - self.start) / d).clamp(0.0, self.pieces as f64));
        let local = 2.0 * ((0.25 * d).tan() * (2.0 * s - 1.0)).atan();
        self.start + k as f64 * d + 0.5 * d + local
    }
}

impl<P: Vector> Bspline<P> {
    /// The straight segment from `a` (at `t0`) to `b` (at `t1`), degree 1;
    /// its parameter is linear.
    pub fn line_segment(a: P, b: P, t0: f64, t1: f64) -> Result<Self, BsplineError> {
        if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
            return Err(BsplineError::BadParameter);
        }
        Bspline::new(1, vec![t0, t0, t1, t1], vec![a, b], None)
    }

    /// The exact elliptic arc `center + cos θ·ax + sin θ·ay`, `θ ∈ [t0, t1]`,
    /// `0 < t1 − t0 ≤ 2π` (see the module documentation; the knots are
    /// angles, the parameter between them follows [`ArcMap`]). A full turn is
    /// a clamped curve whose ends coincide.
    pub fn ellipse_arc(center: P, ax: P, ay: P, t0: f64, t1: f64) -> Result<Self, BsplineError> {
        let span = t1 - t0;
        if !(t0.is_finite() && t1.is_finite() && span > 0.0 && span <= TAU * (1.0 + 1e-12)) {
            return Err(BsplineError::BadParameter);
        }
        let span = span.min(TAU);
        let map = ArcMap::new(t0, span);
        let k = map.pieces;
        let d = map.delta();
        let w = (0.5 * d).cos();
        let at = |a: f64| center + ax * a.cos() + ay * a.sin();
        let mut points = Vec::with_capacity(2 * k + 1);
        let mut weights = Vec::with_capacity(2 * k + 1);
        let mut knots = vec![t0; 3];
        points.push(at(t0));
        weights.push(1.0);
        for j in 0..k {
            let a0 = t0 + j as f64 * d;
            let mid = a0 + 0.5 * d;
            points.push(center + (ax * mid.cos() + ay * mid.sin()) / w);
            weights.push(w);
            let a1 = if j + 1 == k { t0 + span } else { a0 + d };
            points.push(at(a1));
            weights.push(1.0);
            if j + 1 < k {
                knots.push(a1);
                knots.push(a1);
            }
        }
        knots.extend([t0 + span; 3]);
        // The full turn closes exactly.
        if (span - TAU).abs() <= 1e-12 * TAU {
            let n = points.len();
            points[n - 1] = points[0];
        }
        Bspline::new(2, knots, points, Some(weights))
    }

    /// The exact whole ellipse `center + cos θ·ax + sin θ·ay` as a
    /// periodic curve over `θ ∈ [t0, t0 + 2π]` (the same pieces and
    /// parameter as [`Bspline::ellipse_arc`] over a full turn, but with no
    /// seam: a closed edge needs a periodic curve).
    pub fn ellipse_closed(center: P, ax: P, ay: P, t0: f64) -> Result<Self, BsplineError> {
        let open = Bspline::ellipse_arc(center, ax, ay, t0, t0 + TAU)?;
        let k = open.knots.len();
        let n = open.points.len();
        // One period of knots: the doubled start, each inner knot twice, the end.
        let knots = &open.knots[1..k - 2];
        // The last off-curve point leads, so the span from `t0` uses the
        // first on-curve point, its off-curve point and the next one.
        let rotate = |v: &[P]| -> Vec<P> {
            std::iter::once(v[n - 2])
                .chain(v[..n - 2].iter().copied())
                .collect()
        };
        let points = rotate(&open.points);
        let weights = open.weights.as_ref().map(|w| {
            std::iter::once(w[n - 2])
                .chain(w[..n - 2].iter().copied())
                .collect()
        });
        Bspline::periodic(2, knots, points, weights)
    }

    /// The exact circular arc of radius `radius` around `center` in the
    /// frame `(x, y)` (unit and orthogonal), angles `[t0, t1]`.
    pub fn circle_arc(
        center: P,
        x: P,
        y: P,
        radius: f64,
        t0: f64,
        t1: f64,
    ) -> Result<Self, BsplineError> {
        Bspline::ellipse_arc(center, x * radius, y * radius, t0, t1)
    }

    /// The centre when the whole curve lies on one ellipse (or circle).
    ///
    /// A rational quadratic piece `(P0, P1, P2)` with `k = w1² / (w0 w2)` is
    /// part of an ellipse for `0 < k < 1`; its centre is
    /// `(P0 + P2 − 2k P1) / (2 (1 − k))`. With the centre known, an ellipse
    /// is fixed by three of its points, so every piece has to have the
    /// centre of the first and its ends and middle on the ellipse of the
    /// first.
    pub fn ellipse_center(&self) -> Option<P> {
        if self.degree() != 2 || !self.is_rational() {
            return None;
        }
        let pieces = self.bezier_segments();
        let size = |v: P| v.norm();
        let mut first: Option<(P, P, P)> = None;
        for piece in &pieces {
            let [p0, p1, p2] = piece.points() else {
                return None;
            };
            let k = piece.weight(1).powi(2) / (piece.weight(0) * piece.weight(2));
            if !(1e-9..1.0 - 1e-9).contains(&k) {
                return None;
            }
            let center = (*p0 + *p2 - *p1 * (2.0 * k)) / (2.0 * (1.0 - k));
            // Two half axes conjugate to each other; the piece is the angle
            // `d` long, `cos²(d/2) = k`.
            let (cos, sin) = (2.0 * k - 1.0, 2.0 * (k * (1.0 - k)).sqrt());
            let x = *p0 - center;
            let y = (*p2 - center - x * cos) / sin;
            let (c, x, y) = *first.get_or_insert((center, x, y));
            let scale = size(x).max(size(y));
            if size(center - c) > 1e-7 * scale {
                return None;
            }
            // `q = a x + b y` with `a² + b² = 1` is on the ellipse.
            let (xx, xy, yy) = (x.dot(x), x.dot(y), y.dot(y));
            let det = xx * yy - xy * xy;
            let on = |p: P| {
                let q = p - c;
                let (qx, qy) = (q.dot(x), q.dot(y));
                let (a, b) = ((qx * yy - qy * xy) / det, (qy * xx - qx * xy) / det);
                let off = size(q - x * a - y * b);
                (a * a + b * b - 1.0).abs() < 1e-7 && off < 1e-7 * scale
            };
            let [t0, t1] = piece.domain();
            if ![*p0, piece.eval(0.5 * (t0 + t1)), *p2].into_iter().all(on) {
                return None;
            }
        }
        first.map(|f| f.0)
    }
}

impl BsplineCurve {
    /// The exact NURBS form of the analytic curve over `[t0, t1]` and how
    /// its parameter maps to the curve's own. Lines keep their parameter;
    /// circles and ellipses need `0 < t1 − t0 ≤ 2π` and map through
    /// [`ArcMap`]. A marched intersection curve has no exact form
    /// ([`BsplineError::Unsupported`]); fit it instead.
    pub fn from_curve(curve: &Curve, t0: f64, t1: f64) -> Result<(Self, ParamMap), BsplineError> {
        curve.validate().map_err(BsplineError::Unsupported)?;
        match curve {
            Curve::Line(l) => Ok((
                Bspline::line_segment(l.eval(t0), l.eval(t1), t0, t1)?,
                ParamMap::Same,
            )),
            Curve::Circle(c) => Ok((
                Bspline::circle_arc(c.center, c.x, c.y, c.radius, t0, t1)?,
                ParamMap::Arc(ArcMap::new(t0, (t1 - t0).min(TAU))),
            )),
            Curve::Ellipse(e) => Ok((
                Bspline::ellipse_arc(e.center, e.x * e.a, e.y * e.b, t0, t1)?,
                ParamMap::Arc(ArcMap::new(t0, (t1 - t0).min(TAU))),
            )),
            Curve::Intersection(_) => Err(BsplineError::Unsupported(
                "an intersection curve has no exact NURBS form",
            )),
            Curve::Spline(_) => Err(BsplineError::Unsupported(
                "a planar spline is converted from its 2D curve, not here",
            )),
            Curve::Bspline(b) => {
                if t0 <= b.domain()[0] && t1 >= b.domain()[1] {
                    Ok((b.as_ref().clone(), ParamMap::Same))
                } else {
                    Ok((b.segment(t0, t1)?, ParamMap::Same))
                }
            }
        }
    }
}
