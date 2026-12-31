// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planar B-spline curves placed in space, and their linear extrusions
//! (docs/design/spline.md).
//!
//! A [`PlanarSpline`] is a 2D [`BsplineCurve2`] `c(t)` in the `x`/`y` plane
//! of a right-handed [`Frame`]:
//!
//! - as an edge curve ([`crate::curve::Curve::Spline`]):
//!   `P(t) = O + c_x(t)·X + c_y(t)·Y`;
//! - as a surface ([`crate::surface::Surface::Extrusion`]), the linear
//!   extrusion of that curve along `Z`:
//!   `P(u, v) = O + c_x(u)·X + c_y(u)·Y + v·Z`, the B-spline surface of
//!   degree `(p, 1)` a Pad or Pocket sweeps from a sketch spline. Its normal
//!   `∂P/∂u × Z` points to the right of the curve seen from `+Z`: away from
//!   the material of a counter-clockwise profile.
//!
//! Everything about these elements is planar: closest points, intersections
//! with lines, circles, planes and parallel cylinders and extrusions reduce
//! to the 2D intersections of [`crate::bspline`] in the frame's plane.

use crate::bspline::query::gauss;
use crate::bspline::BsplineCurve2;
use crate::geom::Frame;
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A planar B-spline in space (see the module documentation).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanarSpline {
    pub frame: Frame,
    pub curve: Arc<BsplineCurve2>,
}

impl PlanarSpline {
    pub fn new(frame: Frame, curve: BsplineCurve2) -> PlanarSpline {
        PlanarSpline {
            frame,
            curve: Arc::new(curve),
        }
    }

    /// Coordinates of `p` in the frame's plane (its `Z` part dropped).
    pub fn local(&self, p: DVec3) -> DVec2 {
        let d = p - self.frame.origin;
        DVec2::new(d.dot(self.frame.x), d.dot(self.frame.y))
    }

    /// Height of `p` above the frame's plane.
    pub fn height(&self, p: DVec3) -> f64 {
        (p - self.frame.origin).dot(self.frame.z)
    }

    /// The plane point `q` in space.
    pub fn lift(&self, q: DVec2) -> DVec3 {
        self.frame.origin + self.frame.x * q.x + self.frame.y * q.y
    }

    /// The plane vector `v` in space.
    pub fn lift_vec(&self, v: DVec2) -> DVec3 {
        self.frame.x * v.x + self.frame.y * v.y
    }

    /// A space vector in the plane's coordinates.
    pub fn local_vec(&self, v: DVec3) -> DVec2 {
        DVec2::new(v.dot(self.frame.x), v.dot(self.frame.y))
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        self.lift(self.curve.eval(t))
    }

    pub fn d1(&self, t: f64) -> DVec3 {
        self.lift_vec(self.curve.d1(t))
    }

    pub fn d2(&self, t: f64) -> DVec3 {
        self.lift_vec(self.curve.d2(t))
    }

    /// The parameter of the closest point of the curve to `p` (periodic:
    /// in the domain `[a, b)`).
    pub fn project(&self, p: DVec3) -> f64 {
        self.curve.closest(self.local(p)).0
    }

    /// The parameter of the closest point within `[t0, t1]` (periodic
    /// curves: `t1 - t0` at most one period, `t0` anywhere).
    pub fn project_in(&self, p: DVec3, t0: f64, t1: f64) -> f64 {
        let q = self.local(p);
        match self.curve.period() {
            Some(period) => {
                let na = self.curve.normalize(t0);
                let r = self.curve.closest_in(q, na, na + (t1 - t0).min(period));
                (r - na + t0).clamp(t0, t1)
            }
            None => self.curve.closest_in(q, t0, t1),
        }
    }

    pub fn period(&self) -> Option<f64> {
        self.curve.period()
    }

    pub fn domain(&self) -> [f64; 2] {
        self.curve.domain()
    }

    /// Finite, a valid frame.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.frame.is_valid() {
            return Err("spline frame is not orthonormal");
        }
        if self.curve.points().iter().any(|p| !p.is_finite()) {
            return Err("spline is not finite");
        }
        Ok(())
    }

    /// Sample parameters over `[t0, t1]`, both included: every knot in
    /// between, and each knot span cut so that the tangent turns by at most
    /// one segment angle of `segments` per full turn between samples.
    /// Deterministic: two placements of one 2D curve get the same
    /// parameters (the caps of an extrusion share them).
    pub fn sample_params(&self, t0: f64, t1: f64, segments: usize) -> Vec<f64> {
        sample_params(&self.curve, t0, t1, segments)
    }

    /// The spline moved by `t`. Under a mirror the frame's `y` is negated
    /// (it stays right-handed) and the 2D curve is mirrored with it, so the
    /// parameter is kept.
    pub fn transformed(&self, t: &Transform) -> PlanarSpline {
        let frame = self.frame.transformed(t);
        if t.is_mirror() {
            PlanarSpline::new(frame, self.curve.map_points(|p| DVec2::new(p.x, -p.y)))
        } else {
            PlanarSpline {
                frame,
                curve: self.curve.clone(),
            }
        }
    }

    /// The extrusion surface moved by `t`. Under a mirror the curve is also
    /// run backwards (`u ↦ a + b − u`, see [`PlanarSpline::mirror_u`]), so
    /// the surface normal is the mirror image of the old one, as for the
    /// analytic surfaces.
    pub fn surface_transformed(&self, t: &Transform) -> PlanarSpline {
        let moved = self.transformed(t);
        if t.is_mirror() {
            PlanarSpline::new(moved.frame, moved.curve.reversed())
        } else {
            moved
        }
    }

    /// The parameter `u` of a point after a mirror (see
    /// [`PlanarSpline::surface_transformed`]).
    pub fn mirror_u(&self, u: f64) -> f64 {
        let [a, b] = self.domain();
        a + b - u
    }

    // ---- the extrusion surface ----

    pub fn surface_eval(&self, uv: DVec2) -> DVec3 {
        self.eval(uv.x) + self.frame.z * uv.y
    }

    pub fn surface_d1(&self, uv: DVec2) -> [DVec3; 2] {
        [self.d1(uv.x), self.frame.z]
    }

    pub fn surface_d2(&self, uv: DVec2) -> [DVec3; 3] {
        [self.d2(uv.x), DVec3::ZERO, DVec3::ZERO]
    }

    /// `∂P/∂u × Z` normalised (the plane's normal to the curve, on its
    /// right); `Z × X`-like fallback where the curve has a zero derivative.
    pub fn surface_normal(&self, uv: DVec2) -> DVec3 {
        let d = self.curve.d1(uv.x);
        let n = DVec2::new(d.y, -d.x);
        let n = n.try_normalize().unwrap_or(DVec2::X);
        self.lift_vec(n)
    }

    /// Parameters of the closest point of the surface: the closest point of
    /// the curve in the plane, and the height.
    pub fn surface_project(&self, p: DVec3) -> DVec2 {
        DVec2::new(self.project(p), self.height(p))
    }

    /// Is the extrusion the same surface as `other` (same direction up to
    /// sign, and the same curve as a point set)?
    pub fn same_surface(&self, other: &PlanarSpline) -> bool {
        if self.frame.z.cross(other.frame.z).length() > crate::tol::ANGULAR {
            return false;
        }
        // Every sample of one lies on the other, both ways.
        let on = |a: &PlanarSpline, b: &PlanarSpline| {
            let [t0, t1] = a.domain();
            a.sample_params(t0, t1, 32).iter().all(|&t| {
                let p = a.eval(t);
                let q = b.local(p);
                b.curve.closest(q).1.distance(q) <= crate::tol::LINEAR
            })
        };
        on(self, other) && on(other, self)
    }

    /// Is the edge curve the same point set as `other` over the whole curve?
    pub fn same_curve(&self, other: &PlanarSpline) -> bool {
        if self.frame.z.cross(other.frame.z).length() > crate::tol::ANGULAR
            || (self.frame.origin - other.frame.origin)
                .dot(self.frame.z)
                .abs()
                > crate::tol::LINEAR
        {
            return false;
        }
        self.same_surface(other)
    }

    /// Whether the extrusions are the same surface (`None`: they are not),
    /// and whether their normals agree there.
    pub fn coincident(&self, other: &PlanarSpline) -> Option<bool> {
        if !self.same_surface(other) {
            return None;
        }
        let [lo, hi] = self.domain();
        let uv = DVec2::new(0.5 * (lo + hi), 0.0);
        let p = self.surface_eval(uv);
        let n = other.surface_normal(other.surface_project(p));
        Some(self.surface_normal(uv).dot(n) > 0.0)
    }

    /// Exact signed distance from `p` to the extrusion surface (the plane
    /// distance to the curve), positive on the side of the surface normal.
    pub fn signed_distance(&self, p: DVec3) -> f64 {
        let q = self.local(p);
        let (t, c) = self.curve.closest(q);
        let d = q - c;
        let tan = self.curve.d1(t);
        let n = DVec2::new(tan.y, -tan.x);
        if d.dot(n) < 0.0 {
            -d.length()
        } else {
            d.length()
        }
    }

    /// The smallest radius of curvature of the curve (estimated on its
    /// samples), at least `10·LINEAR`: the scale below which sampling steps
    /// keep a distance to the curve monotone between samples.
    pub fn min_radius(&self) -> f64 {
        self.curve.radius_or(|| self.sampled_radius())
    }

    fn sampled_radius(&self) -> f64 {
        let [a, b] = self.domain();
        let floor = 10.0 * crate::tol::LINEAR;
        self.sample_params(a, b, 64)
            .windows(2)
            .flat_map(|w| [w[0], 0.5 * (w[0] + w[1])])
            .map(|t| {
                let [_, d1, d2] = self.curve.ders(t);
                let k = d1.perp_dot(d2).abs();
                if k <= 0.0 {
                    f64::INFINITY
                } else {
                    d1.length().powi(3) / k
                }
            })
            .fold(f64::INFINITY, f64::min)
            .max(floor)
    }

    /// The edge curve moved by `h` along the frame's `Z`.
    pub fn at_height(&self, h: f64) -> PlanarSpline {
        PlanarSpline {
            frame: Frame {
                origin: self.frame.origin + self.frame.z * h,
                ..self.frame
            },
            curve: self.curve.clone(),
        }
    }

    /// The curve where `plane` (not containing `Z`) cuts this extrusion,
    /// in a frame on the plane, with the parameters of the profile curve:
    /// every ruling meets the plane once, at a height affine in the profile
    /// point, so the control points carry the map exactly (weights kept).
    pub fn on_plane(&self, plane: &crate::geom::Plane) -> PlanarSpline {
        let n = plane.normal();
        let z = self.frame.z;
        let nz = n.dot(z);
        let frame = Frame {
            origin: plane.origin,
            x: plane.x,
            y: plane.y,
            z: n,
        };
        let curve = self.curve.map_points(|q| {
            let base = self.lift(q);
            let h = (plane.origin - base).dot(n) / nz;
            let d = base + z * h - plane.origin;
            DVec2::new(d.dot(plane.x), d.dot(plane.y))
        });
        PlanarSpline::new(frame, curve)
    }

    /// The extrusion between the heights `h = [h0, h1]` as a B-spline
    /// surface of degree `(p, 1)` with the same parameters (`u` the curve's,
    /// `v` the height) and the same normal: exact, not fitted. The control
    /// rows are the profile's control points lifted to `h0` and `h1`
    /// (weights kept; periodic in `u` when the profile is closed). `None`
    /// for an empty or non-finite height range.
    pub fn to_bspline(&self, h: [f64; 2]) -> Option<crate::bspline::BsplineSurface> {
        if !(h[0].is_finite() && h[1].is_finite() && h[1] > h[0]) {
            return None;
        }
        let c = &*self.curve;
        let n = c.points().len();
        let mut points = Vec::with_capacity(2 * n);
        let mut weights = c.weights().map(|_| Vec::with_capacity(2 * n));
        for (i, &q) in c.points().iter().enumerate() {
            let p = self.lift(q);
            points.push(p + self.frame.z * h[0]);
            points.push(p + self.frame.z * h[1]);
            if let (Some(w), Some(cw)) = (&mut weights, c.weights()) {
                w.extend([cw[i], cw[i]]);
            }
        }
        crate::bspline::BsplineSurface::new_periodic(
            [c.degree(), 1],
            [c.knots().to_vec(), vec![h[0], h[0], h[1], h[1]]],
            [n, 2],
            points,
            weights,
            [c.is_periodic(), false],
        )
        .ok()
    }

    /// The same points run backwards (`t ↦ a + b − t`, same domain).
    pub fn reversed(&self) -> PlanarSpline {
        PlanarSpline::new(self.frame, self.curve.reversed())
    }

    /// The 2D curve expressed in the plane coordinates of `other` (whose
    /// `Z` must be parallel to this frame's `Z`, either sense): the map
    /// between the two planes is affine, so the control points carry it.
    pub fn curve_in(&self, other: &Frame) -> BsplineCurve2 {
        self.curve.map_points(|q| {
            let p = self.lift(q) - other.origin;
            DVec2::new(p.dot(other.x), p.dot(other.y))
        })
    }

    /// The 2D bounding box of the control points (contains the curve).
    pub fn bounds2(&self) -> (DVec2, DVec2) {
        self.curve.points().iter().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        )
    }
}

/// See [`PlanarSpline::sample_params`].
pub fn sample_params(curve: &BsplineCurve2, t0: f64, t1: f64, segments: usize) -> Vec<f64> {
    let step = TAU / segments.max(3) as f64;
    let br = curve.breaks_in(t0, t1);
    let mut out = vec![t0];
    for w in br.windows(2) {
        let (a, b) = (w[0], w[1]);
        // The turn of the tangent over the span, from 16 samples.
        let mut turn = 0.0;
        let k = 16;
        let mut prev = curve.d1(a + (b - a) * 1e-9);
        for i in 1..=k {
            let t = a + (b - a) * (i as f64 / k as f64);
            let t = if i == k { b - (b - a) * 1e-9 } else { t };
            let d = curve.d1(t);
            let ang = prev.perp_dot(d).atan2(prev.dot(d)).abs();
            if ang.is_finite() {
                turn += ang;
            }
            prev = d;
        }
        let n = ((turn / step).ceil() as usize).max(1);
        for i in 1..n {
            out.push(a + (b - a) * (i as f64 / n as f64));
        }
        out.push(b);
    }
    let last = out.len() - 1;
    out[last] = t1;
    out
}

/// `½ ∫ c × c' dt` over `[t0, t1]`: the signed area swept from the origin
/// by the curve. Gauss–Legendre per knot span: exact (to rounding) for
/// polynomial curves up to degree 7.
pub fn swept_area(curve: &BsplineCurve2, t0: f64, t1: f64) -> f64 {
    let br = curve.breaks_in(t0, t1);
    br.windows(2)
        .map(|w| {
            let f = |t: f64| {
                let [p, d, _] = curve.ders(t);
                p.perp_dot(d)
            };
            gauss(&f, w[0], w[1])
        })
        .sum::<f64>()
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::Interpolation;

    fn closed() -> BsplineCurve2 {
        let pts = [
            DVec2::new(0.0, 0.0),
            DVec2::new(30.0, -5.0),
            DVec2::new(40.0, 20.0),
            DVec2::new(10.0, 30.0),
        ];
        BsplineCurve2::interpolate(
            &pts,
            &Interpolation {
                closed: true,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn swept_area_of_a_closed_spline_matches_a_fine_polygon() {
        let c = closed();
        let [a, b] = c.domain();
        let exact = swept_area(&c, a, b);
        let n = 200_000;
        let pts: Vec<DVec2> = (0..n)
            .map(|k| c.eval(a + (b - a) * k as f64 / n as f64))
            .collect();
        let poly = crate::profile::area(&pts);
        assert!((exact - poly).abs() < 1e-6, "{exact} vs {poly}");
        assert!(exact > 0.0);
    }

    #[test]
    fn extrusion_normal_is_the_derivative_cross_z_and_projection_inverts() {
        let frame = Frame::new(
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(0.0, 1.0, 1.0),
            DVec3::X,
        )
        .unwrap();
        let s = PlanarSpline::new(frame, closed());
        let [a, b] = s.domain();
        for k in 0..20 {
            let uv = DVec2::new(a + (b - a) * k as f64 / 20.0, -3.0 + k as f64);
            let [du, dv] = s.surface_d1(uv);
            let n = du.cross(dv).normalize();
            assert!((n - s.surface_normal(uv)).length() < 1e-9);
            let back = s.surface_project(s.surface_eval(uv));
            assert!(s.surface_eval(back).distance(s.surface_eval(uv)) < 1e-9);
        }
    }

    #[test]
    fn mirror_keeps_points_and_mirrors_the_normal() {
        let s = PlanarSpline::new(Frame::WORLD, closed());
        let m = Transform::mirror(&crate::geom::Plane::YZ);
        let e = s.transformed(&m);
        let f = s.surface_transformed(&m);
        for k in 0..10 {
            let t = s.domain()[0] + k as f64 * 0.07;
            assert!(e.eval(t).distance(m.point(s.eval(t))) < 1e-12);
            let uv = DVec2::new(t, 2.0);
            let back = DVec2::new(s.mirror_u(t), 2.0);
            assert!(f.surface_eval(back).distance(m.point(s.surface_eval(uv))) < 1e-9);
            let n = m.direction(s.surface_normal(uv));
            assert!((f.surface_normal(back) - n).length() < 1e-9);
        }
    }
}
