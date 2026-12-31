// SPDX-License-Identifier: AGPL-3.0-or-later
//! 3D curves: line, circle, ellipse, and the general intersection curve of two
//! surfaces (docs/design/kernel.md §3, booleans.md §14).
//!
//! Every curve is a map `t ↦ P(t)` with a documented parametrisation. Edges
//! use a curve over a parameter range `[t0, t1]`, `t0 < t1`, running in the
//! direction of increasing `t`.
//!
//! | Curve | `P(t)` | Domain |
//! |-------|--------|--------|
//! | `Line` | `origin + t·dir`, `|dir| = 1` (so `t` is arc length) | ℝ |
//! | `Circle` | `center + r(cos t·x + sin t·y)` | periodic, `2π` |
//! | `Ellipse` | `center + a·cos t·x + b·sin t·y` | periodic, `2π` |
//! | `Intersection` | the marched skeleton refined onto both surfaces ([`MarchedCurve`]) | `[0, L]`, `L` the skeleton length; periodic with `L` when closed |
//! | `Spline` | a planar B-spline in a frame ([`PlanarSpline`]) | the B-spline's domain; periodic when the B-spline is |
//! | `Bspline` | a B-spline curve in space ([`BsplineCurve`]) | the B-spline's domain; periodic when the B-spline is |
//!
//! `x`, `y` are unit and orthogonal; the curve normal is `x × y`, and periodic
//! curves run counter-clockwise around it. Projections return the parameter of
//! the closest point, periodic ones in `[0, period)`.

use crate::bspline::BsplineCurve;
use crate::intersect::MarchedCurve;
use crate::spline::PlanarSpline;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The angle `a` wrapped into `[0, 2π)`.
pub fn wrap_angle(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU {
        0.0
    } else {
        r
    }
}

/// The representative of `a` (modulo `period`) closest to `near`.
pub fn nearest_periodic(a: f64, near: f64, period: f64) -> f64 {
    a + period * ((near - a) / period).round()
}

pub(crate) fn is_unit(v: DVec3) -> bool {
    v.is_finite() && (v.length() - 1.0).abs() <= tol::PARAM
}

pub(crate) fn is_frame(x: DVec3, y: DVec3) -> bool {
    is_unit(x) && is_unit(y) && x.dot(y).abs() <= tol::PARAM
}

/// `P(t) = origin + t·dir`, `dir` unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub origin: DVec3,
    pub dir: DVec3,
}

impl Line {
    /// The line through `a` (at `t = 0`) and `b` (at `t = |b - a|`).
    pub fn through(a: DVec3, b: DVec3) -> Line {
        Line {
            origin: a,
            dir: (b - a).normalize_or_zero(),
        }
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        self.origin + self.dir * t
    }

    pub fn project(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.dir)
    }
}

/// `P(t) = center + r(cos t·x + sin t·y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub radius: f64,
}

impl Circle {
    pub fn normal(&self) -> DVec3 {
        self.x.cross(self.y)
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        self.center + (self.x * t.cos() + self.y * t.sin()) * self.radius
    }

    pub fn project(&self, p: DVec3) -> f64 {
        let d = p - self.center;
        let (a, b) = (d.dot(self.x), d.dot(self.y));
        if a == 0.0 && b == 0.0 {
            // The centre: every point is closest; take the start.
            return 0.0;
        }
        wrap_angle(b.atan2(a))
    }
}

/// `P(t) = center + a·cos t·x + b·sin t·y`, semi-axes `a` along `x`, `b`
/// along `y` (either may be the larger).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub center: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub a: f64,
    pub b: f64,
}

impl Ellipse {
    pub fn normal(&self) -> DVec3 {
        self.x.cross(self.y)
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        self.center + self.x * (self.a * t.cos()) + self.y * (self.b * t.sin())
    }

    pub fn project(&self, p: DVec3) -> f64 {
        let d = p - self.center;
        // The ellipse is planar: the closest point to p is the closest point
        // to p's projection into the ellipse plane.
        let q = DVec2::new(d.dot(self.x), d.dot(self.y));
        let c = closest_on_ellipse(self.a, self.b, q);
        wrap_angle((c.y / self.b).atan2(c.x / self.a))
    }
}

/// The closest point to `q` on the axis-aligned ellipse with semi-axes `a`
/// (along x) and `b` (along y).
///
/// With `a ≥ b` and `q` in the first quadrant, the closest point is
/// `(a²x₀/(a²+s), b²y₀/(b²+s))` where `s` is the unique root on
/// `(−b², ∞)` of `F(s) = (a·x₀/(a²+s))² + (b·y₀/(b²+s))² − 1` (Lagrange
/// condition); `F` is strictly decreasing there, so bisection is robust. The
/// cases on the axes are solved in closed form. Other quadrants follow by
/// symmetry.
fn closest_on_ellipse(a: f64, b: f64, q: DVec2) -> DVec2 {
    let swap = a < b;
    let (a, b, x0, y0) = if swap {
        (b, a, q.y, q.x)
    } else {
        (a, b, q.x, q.y)
    };
    let (neg_x, neg_y) = (x0 < 0.0, y0 < 0.0);
    let (x0, y0) = (x0.abs(), y0.abs());
    let (x, y) = if y0 > 0.0 {
        if x0 > 0.0 {
            let f = |s: f64| {
                let p = a * x0 / (a * a + s);
                let q = b * y0 / (b * b + s);
                p * p + q * q - 1.0
            };
            // F(lo) ≥ 0 (its second term is 1) and F(hi) ≤ 0.
            let mut lo = -b * b + b * y0;
            let mut hi = (a * a * x0 * x0 + b * b * y0 * y0).sqrt();
            for _ in 0..200 {
                let mid = 0.5 * (lo + hi);
                if mid <= lo || mid >= hi {
                    break;
                }
                if f(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let s = 0.5 * (lo + hi);
            (a * a * x0 / (a * a + s), b * b * y0 / (b * b + s))
        } else {
            // On the minor axis: the end of the minor axis.
            (0.0, b)
        }
    } else {
        // On the major axis: inside the evolute's cusp the closest point is
        // off the axis, otherwise it is the end of the major axis.
        let den = a * a - b * b;
        if a * x0 < den {
            let x = a * a * x0 / den;
            (x, b * (1.0 - (x / a) * (x / a)).max(0.0).sqrt())
        } else {
            (a, 0.0)
        }
    };
    let x = if neg_x { -x } else { x };
    let y = if neg_y { -y } else { y };
    if swap {
        DVec2::new(y, x)
    } else {
        DVec2::new(x, y)
    }
}

/// A 3D curve.
///
/// `Intersection` is the general intersection curve of two surfaces (no
/// closed form: cylinder / cylinder of unequal radii, cylinder / sphere off
/// axis, torus cases, ...). It is shared, not copied: edges split from one
/// intersection curve keep pointing at the same skeleton.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line(Line),
    Circle(Circle),
    Ellipse(Ellipse),
    Intersection(Arc<MarchedCurve>),
    /// A planar B-spline (the edges of a Pad of a sketch spline).
    Spline(PlanarSpline),
    /// A B-spline curve in space (the contact curves of a swept fillet or
    /// chamfer face, [`crate::sweep::SweepSurface::row`]).
    Bspline(Arc<BsplineCurve>),
}

impl Curve {
    /// The curve run backwards, and where `range` of this curve is on it:
    /// the same points in the other order (Invert Orientation of a wire).
    /// Lines, circles and ellipses map `t` to `-t`, intersection curves
    /// to `length - t`, B-splines to `a + b - t` over their domain `[a, b]`.
    pub fn reversed_over(&self, [t0, t1]: [f64; 2]) -> (Curve, [f64; 2]) {
        match self {
            Curve::Line(l) => (
                Curve::Line(Line {
                    origin: l.origin,
                    dir: -l.dir,
                }),
                [-t1, -t0],
            ),
            Curve::Circle(k) => (Curve::Circle(Circle { y: -k.y, ..*k }), [-t1, -t0]),
            Curve::Ellipse(e) => (Curve::Ellipse(Ellipse { y: -e.y, ..*e }), [-t1, -t0]),
            Curve::Intersection(m) => {
                let total = m.range()[1];
                (
                    Curve::Intersection(Arc::new(m.reversed())),
                    [total - t1, total - t0],
                )
            }
            Curve::Bspline(b) => {
                let [a, c] = b.domain();
                (
                    Curve::Bspline(Arc::new(b.reversed())),
                    [a + c - t1, a + c - t0],
                )
            }
            Curve::Spline(s) => {
                let [a, c] = s.curve.domain();
                (
                    Curve::Spline(PlanarSpline {
                        frame: s.frame,
                        curve: Arc::new(s.curve.reversed()),
                    }),
                    [a + c - t1, a + c - t0],
                )
            }
        }
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line(l) => l.eval(t),
            Curve::Circle(c) => c.eval(t),
            Curve::Ellipse(e) => e.eval(t),
            Curve::Intersection(m) => m.eval(t),
            Curve::Spline(s) => s.eval(t),
            Curve::Bspline(b) => b.eval(t),
        }
    }

    /// First derivative `dP/dt` (for an intersection curve the unit tangent:
    /// its parameter is close to arc length).
    pub fn d1(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line(l) => l.dir,
            Curve::Circle(c) => (c.y * t.cos() - c.x * t.sin()) * c.radius,
            Curve::Ellipse(e) => e.y * (e.b * t.cos()) - e.x * (e.a * t.sin()),
            Curve::Intersection(m) => m.tangent(t),
            Curve::Spline(s) => s.d1(t),
            Curve::Bspline(b) => b.d1(t),
        }
    }

    /// How far the point moves for a step of the parameter: what a length is
    /// summed up from. Not the length of [`Curve::d1`] on an intersection curve:
    /// that is 1 everywhere, and gives the length of the chords.
    pub fn speed(&self, t: f64) -> f64 {
        match self {
            Curve::Intersection(m) => m.eval_d1(t).1.length(),
            _ => self.d1(t).length(),
        }
    }

    /// Second derivative `d²P/dt²` (intersection curves: by central
    /// differences of the tangent).
    pub fn d2(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line(_) => DVec3::ZERO,
            Curve::Circle(c) => -(c.x * t.cos() + c.y * t.sin()) * c.radius,
            Curve::Ellipse(e) => -(e.x * (e.a * t.cos()) + e.y * (e.b * t.sin())),
            Curve::Intersection(m) => {
                let [lo, hi] = m.range();
                let h = 1e-4 * (hi - lo).max(tol::LINEAR);
                let (a, b) = ((t - h).max(lo), (t + h).min(hi));
                if b > a {
                    (m.tangent(b) - m.tangent(a)) / (b - a)
                } else {
                    DVec3::ZERO
                }
            }
            Curve::Spline(s) => s.d2(t),
            Curve::Bspline(b) => b.d2(t),
        }
    }

    /// Parameter of the closest point of the whole curve to `p` (periodic
    /// curves: in `[0, period)`). For a point on the curve this inverts
    /// [`Curve::eval`].
    pub fn project(&self, p: DVec3) -> f64 {
        match self {
            Curve::Line(l) => l.project(p),
            Curve::Circle(c) => c.project(p),
            Curve::Ellipse(e) => e.project(p),
            Curve::Intersection(m) => m.project(p),
            Curve::Spline(s) => s.project(p),
            Curve::Bspline(b) => b.closest(p).0,
        }
    }

    /// Closest point of the whole curve and its parameter.
    pub fn closest(&self, p: DVec3) -> (f64, DVec3) {
        let t = self.project(p);
        (t, self.eval(t))
    }

    pub fn distance(&self, p: DVec3) -> f64 {
        self.closest(p).1.distance(p)
    }

    /// `Some(2π)` for circles and ellipses, the skeleton length for a closed
    /// intersection curve.
    pub fn period(&self) -> Option<f64> {
        match self {
            Curve::Line(_) => None,
            Curve::Circle(_) | Curve::Ellipse(_) => Some(TAU),
            Curve::Intersection(m) => m.is_closed().then(|| m.range()[1]),
            Curve::Spline(s) => s.period(),
            Curve::Bspline(b) => b.period(),
        }
    }

    /// The parameter range of the whole curve: `None` for lines, one period
    /// for periodic curves, `[0, L]` for an open intersection curve.
    pub fn domain(&self) -> Option<[f64; 2]> {
        match self {
            Curve::Line(_) => None,
            Curve::Circle(_) | Curve::Ellipse(_) => Some([0.0, TAU]),
            Curve::Intersection(m) => Some(m.range()),
            Curve::Spline(s) => Some(s.domain()),
            Curve::Bspline(b) => Some(b.domain()),
        }
    }

    /// Parameter of the closest point to `p` within `[t0, t1]`.
    pub fn project_in(&self, p: DVec3, t0: f64, t1: f64) -> f64 {
        if let Curve::Intersection(m) = self {
            return m.project_in(p, t0, t1);
        }
        if let Curve::Spline(s) = self {
            return s.project_in(p, t0, t1);
        }
        if let Curve::Bspline(b) = self {
            return b.closest_in(p, t0, t1);
        }
        let t = self.project(p);
        let t = match self.period() {
            Some(period) => t0 + (t - t0).rem_euclid(period),
            None => t,
        };
        if (t0..=t1).contains(&t) {
            return t;
        }
        if self.eval(t0).distance(p) <= self.eval(t1).distance(p) {
            t0
        } else {
            t1
        }
    }

    /// The marched curve, if this is an intersection curve.
    pub fn marched(&self) -> Option<&MarchedCurve> {
        match self {
            Curve::Intersection(m) => Some(m),
            _ => None,
        }
    }

    /// Whether the definition is usable: finite, unit and orthogonal axes,
    /// radii larger than the modelling tolerance; an intersection curve with
    /// a consistent skeleton on valid surfaces.
    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Curve::Line(l) => {
                if !l.origin.is_finite() {
                    return Err("line origin is not finite");
                }
                if !is_unit(l.dir) {
                    return Err("line direction is not a unit vector");
                }
            }
            Curve::Circle(c) => {
                if !c.center.is_finite() || !c.radius.is_finite() {
                    return Err("circle is not finite");
                }
                if !is_frame(c.x, c.y) {
                    return Err("circle axes are not orthonormal");
                }
                if c.radius <= tol::LINEAR {
                    return Err("circle radius is not larger than the tolerance");
                }
            }
            Curve::Ellipse(e) => {
                if !e.center.is_finite() || !e.a.is_finite() || !e.b.is_finite() {
                    return Err("ellipse is not finite");
                }
                if !is_frame(e.x, e.y) {
                    return Err("ellipse axes are not orthonormal");
                }
                if e.a.min(e.b) <= tol::LINEAR {
                    return Err("ellipse semi-axis is not larger than the tolerance");
                }
            }
            Curve::Intersection(m) => m.validate()?,
            Curve::Spline(s) => s.validate()?,
            Curve::Bspline(b) => {
                if b.points().iter().any(|p| !p.is_finite()) {
                    return Err("B-spline curve is not finite");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) use crate::testing::Lcg;

    fn curves(rng: &mut Lcg) -> Vec<Curve> {
        let mut out = Vec::new();
        for _ in 0..40 {
            let (x, y) = rng.axes();
            let center = rng.vec(100.0);
            out.push(Curve::Line(Line {
                origin: center,
                dir: x,
            }));
            out.push(Curve::Circle(Circle {
                center,
                x,
                y,
                radius: rng.range(0.01, 50.0),
            }));
            let (a, b) = (rng.range(0.01, 50.0), rng.range(0.01, 50.0));
            out.push(Curve::Ellipse(Ellipse { center, x, y, a, b }));
        }
        out
    }

    #[test]
    fn evaluate_then_invert_gives_the_same_parameter() {
        let mut rng = Lcg(11);
        for c in curves(&mut rng) {
            c.validate().unwrap();
            for k in 0..50 {
                let t = match c.period() {
                    // Include the seam and its neighbourhood.
                    Some(_) if k == 0 => 0.0,
                    Some(_) if k == 1 => TAU - 1e-12,
                    Some(_) if k == 2 => 1e-12,
                    Some(_) => rng.range(0.0, TAU),
                    None => rng.range(-100.0, 100.0),
                };
                let p = c.eval(t);
                let back = c.project(p);
                let scale = 1.0 + p.length();
                assert!(
                    c.eval(back).distance(p) < 1e-9 * scale,
                    "{c:?} at {t}: back {back}"
                );
                if let Some(period) = c.period() {
                    let dt = (back - t).rem_euclid(period);
                    assert!(dt.min(period - dt) < 1e-6, "{c:?}: {t} -> {back}");
                } else {
                    assert!((back - t).abs() < 1e-9 * scale);
                }
            }
        }
    }

    #[test]
    fn projection_finds_the_closest_point() {
        let mut rng = Lcg(12);
        for c in curves(&mut rng) {
            for _ in 0..20 {
                let p = rng.vec(150.0);
                let (t, q) = c.closest(p);
                // The closest point is a critical point of the distance ...
                let tangent = c.d1(t);
                assert!(
                    (q - p).dot(tangent).abs() <= 1e-7 * (1.0 + tangent.length() * q.distance(p)),
                    "{c:?}: not perpendicular"
                );
                // ... and no sample of the curve is closer.
                let d = q.distance(p);
                let samples: Vec<f64> = match c.period() {
                    Some(_) => (0..2000).map(|k| k as f64 / 2000.0 * TAU).collect(),
                    None => (0..2000).map(|k| t - 50.0 + k as f64 * 0.05).collect(),
                };
                for s in samples {
                    assert!(c.eval(s).distance(p) >= d - 1e-9 * (1.0 + d), "{c:?}");
                }
            }
        }
    }

    #[test]
    fn ellipse_special_places() {
        let e = Ellipse {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            a: 5.0,
            b: 2.0,
        };
        let c = Curve::Ellipse(e);
        // Centre: the end of the minor axis.
        assert!(c.closest(DVec3::ZERO).1.distance(DVec3::new(0.0, 2.0, 0.0)) < 1e-12);
        // On the major axis inside the evolute cusp (a·x < a² − b²): off axis.
        let (_, q) = c.closest(DVec3::new(2.0, 0.0, 0.0));
        assert!(q.y.abs() > 0.5);
        // On the major axis outside: the vertex.
        assert!(
            c.closest(DVec3::new(4.9, 0.0, 0.0))
                .1
                .distance(DVec3::X * 5.0)
                < 1e-12
        );
        // Points off the plane project into it.
        assert!(
            c.closest(DVec3::new(0.0, -2.0, 7.0))
                .1
                .distance(DVec3::new(0.0, -2.0, 0.0))
                < 1e-12
        );
    }

    #[test]
    fn derivatives_match_finite_differences() {
        let mut rng = Lcg(13);
        for c in curves(&mut rng) {
            let t = rng.range(0.0, TAU);
            let h = 1e-5;
            let fd1 = (c.eval(t + h) - c.eval(t - h)) / (2.0 * h);
            let fd2 = (c.d1(t + h) - c.d1(t - h)) / (2.0 * h);
            let scale = 1.0 + c.d1(t).length() + c.d2(t).length();
            assert!((fd1 - c.d1(t)).length() < 1e-6 * scale, "{c:?}");
            assert!((fd2 - c.d2(t)).length() < 1e-6 * scale, "{c:?}");
        }
    }

    #[test]
    fn degenerate_curves_are_rejected() {
        let bad = [
            Curve::Line(Line::through(DVec3::ONE, DVec3::ONE)),
            Curve::Circle(Circle {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                radius: 0.0,
            }),
            Curve::Circle(Circle {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::X,
                radius: 1.0,
            }),
            Curve::Ellipse(Ellipse {
                center: DVec3::NAN,
                x: DVec3::X,
                y: DVec3::Y,
                a: 1.0,
                b: 1.0,
            }),
        ];
        for c in bad {
            assert!(c.validate().is_err(), "{c:?}");
        }
    }
}
