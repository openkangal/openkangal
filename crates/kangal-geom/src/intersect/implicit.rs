// SPDX-License-Identifier: AGPL-3.0-or-later
//! Implicit forms of the analytic surfaces: exact signed distances and the
//! algebraic equation restricted to a curve.
//!
//! Every analytic surface is algebraic: plane (degree 1), cylinder, cone,
//! sphere (2), torus (4). Restricted to a line `P(t) = O + t·D` the equation
//! is a polynomial in `t`; restricted to a circle or ellipse
//! `P(t) = C + U cos t + V sin t` it is a trigonometric polynomial, which the
//! half-angle substitution `w = tan((t − c)/2)` turns into a polynomial in `w`
//! of twice the degree. Two charts, `c = 0` and `c = π`, each with
//! `w ∈ [−1, 1]`, cover the circle and keep the substitution well conditioned
//! (it is singular only at `t = c + π`, outside the chart).
//!
//! The polynomial is only used to *find candidates* (roots and extrema);
//! every decision is taken on the exact signed distance, which is
//! 1-Lipschitz in space.

use super::poly::Poly;
use crate::bspline::BsplineSurface;
use crate::curve::{Curve, Ellipse};
use crate::geom::Frame;
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// What a curve can be intersected with: a surface, or the right elliptic
/// cylinder over an ellipse (used for coplanar curve / curve).
#[derive(Clone, Debug)]
pub(crate) enum Implicit {
    Surface(Surface),
    EllipticCylinder(Ellipse),
}

/// Exact signed distance from `p` to the surface, positive on the side of the
/// surface normal (outside a cylinder, cone, sphere or torus). For the cone it
/// is the distance to the nappe (`Surface::domain`), not to the double cone.
pub fn signed_distance(s: &Surface, p: DVec3) -> f64 {
    match s {
        Surface::Plane(pl) => (p - pl.origin).dot(pl.normal()),
        Surface::Cylinder(c) => {
            let l = c.frame.to_local(p);
            l.x.hypot(l.y) - c.radius
        }
        Surface::Cone(c) => {
            let l = c.frame.to_local(p);
            let rho = l.x.hypot(l.y);
            // Meridian half-plane coordinates: height above the apex along the
            // direction in which the nappe opens.
            let up = if c.half_angle > 0.0 { 1.0 } else { -1.0 };
            let zp = (l.z - c.apex_v()) * up;
            let (sa, ca) = c.half_angle.abs().sin_cos();
            if rho * sa + zp * ca >= 0.0 {
                rho * ca - zp * sa
            } else {
                // Behind the apex: the apex is the closest point, and this side
                // is always outside.
                rho.hypot(zp)
            }
        }
        Surface::Sphere(s) => (p - s.frame.origin).length() - s.radius,
        Surface::Torus(t) => {
            let l = t.frame.to_local(p);
            (l.x.hypot(l.y) - t.major).hypot(l.z) - t.minor
        }
        Surface::Extrusion(x) => x.signed_distance(p),
        Surface::Sweep(x) => {
            let uv = x.project(p);
            (p - x.eval(uv)).dot(x.normal(uv))
        }
        // The distance to the patch (with its extension), signed by the
        // side of the normal: past the edge it is the distance to the edge,
        // never the offset along the normal of the edge alone.
        Surface::Bspline(x) => signed_to(x, x.project(p), p),
    }
}

/// The distance of `p` from the point of `s` at `uv`, its foot, signed by the
/// side of the normal there.
pub(super) fn signed_to(s: &BsplineSurface, uv: DVec2, p: DVec3) -> f64 {
    let d = p - s.eval(uv);
    if d.dot(s.normal(uv)) < 0.0 {
        -d.length()
    } else {
        d.length()
    }
}

impl Implicit {
    pub fn sdist(&self, p: DVec3) -> f64 {
        match self {
            Implicit::Surface(s) => signed_distance(s, p),
            Implicit::EllipticCylinder(e) => {
                let d = p - e.center;
                let (x, y) = (d.dot(e.x), d.dot(e.y));
                let q = e.center + e.x * x + e.y * y;
                let dist = Curve::Ellipse(*e).closest(q).1.distance(q);
                if (x / e.a).powi(2) + (y / e.b).powi(2) < 1.0 {
                    -dist
                } else {
                    dist
                }
            }
        }
    }

    /// Unit gradient of the signed distance (the surface normal at the
    /// closest point), by central differences of the exact distance.
    pub fn grad(&self, p: DVec3) -> DVec3 {
        let h = 1e-6 * (1.0 + self.size());
        let g = DVec3::new(
            self.sdist(p + DVec3::X * h) - self.sdist(p - DVec3::X * h),
            self.sdist(p + DVec3::Y * h) - self.sdist(p - DVec3::Y * h),
            self.sdist(p + DVec3::Z * h) - self.sdist(p - DVec3::Z * h),
        );
        g.normalize_or_zero()
    }

    /// A characteristic size (radius) for scaling steps.
    pub fn size(&self) -> f64 {
        match self {
            Implicit::Surface(Surface::Plane(_)) => 1.0,
            Implicit::Surface(Surface::Cylinder(c)) => c.radius,
            Implicit::Surface(Surface::Cone(c)) => c.radius.max(1.0),
            Implicit::Surface(Surface::Sphere(s)) => s.radius,
            Implicit::Surface(Surface::Torus(t)) => t.major,
            Implicit::Surface(Surface::Extrusion(x)) => x.min_radius(),
            Implicit::Surface(Surface::Sweep(x)) => x.min_radius(),
            Implicit::Surface(Surface::Bspline(x)) => x.min_radius(),
            Implicit::EllipticCylinder(e) => e.a.max(e.b),
        }
    }

    /// Degree of the algebraic equation.
    pub fn degree(&self) -> usize {
        match self {
            Implicit::Surface(Surface::Plane(_)) => 1,
            Implicit::Surface(Surface::Torus(_)) => 4,
            _ => 2,
        }
    }

    fn frame(&self) -> Frame {
        match self {
            Implicit::Surface(Surface::Plane(p)) => Frame::from_plane(p),
            Implicit::Surface(Surface::Cylinder(c)) => c.frame,
            Implicit::Surface(Surface::Cone(c)) => c.frame,
            Implicit::Surface(Surface::Sphere(s)) => s.frame,
            Implicit::Surface(Surface::Torus(t)) => t.frame,
            Implicit::Surface(Surface::Extrusion(x)) => x.frame,
            Implicit::Surface(Surface::Sweep(_)) | Implicit::Surface(Surface::Bspline(_)) => {
                Frame::WORLD
            }
            Implicit::EllipticCylinder(e) => Frame {
                origin: e.center,
                x: e.x,
                y: e.y,
                z: e.x.cross(e.y),
            },
        }
    }

    /// `qⁿ·F(X/q, Y/q, Z/q)` for local homogeneous coordinates; `F` scaled so
    /// that its gradient on the surface is about unit.
    fn homogeneous(&self, x: &Poly, y: &Poly, z: &Poly, q: &Poly) -> Poly {
        let sq = |p: &Poly| p.mul(p);
        match self {
            Implicit::Surface(Surface::Plane(_)) => z.clone(),
            Implicit::Surface(Surface::Cylinder(c)) => sq(x)
                .add(&sq(y))
                .sub(&sq(q).scale(c.radius * c.radius))
                .scale(0.5 / c.radius),
            Implicit::Surface(Surface::Cone(c)) => {
                let k = c.half_angle.tan();
                let rad = q.scale(c.radius).add(&z.scale(k));
                sq(x)
                    .add(&sq(y))
                    .sub(&sq(&rad))
                    .scale(0.5 / c.radius.max(1.0))
            }
            Implicit::Surface(Surface::Sphere(s)) => sq(x)
                .add(&sq(y))
                .add(&sq(z))
                .sub(&sq(q).scale(s.radius * s.radius))
                .scale(0.5 / s.radius),
            Implicit::Surface(Surface::Torus(t)) => {
                let (r2, rr2) = (t.major * t.major, t.minor * t.minor);
                let q2 = sq(q);
                let h = sq(x).add(&sq(y));
                let s = h.add(&sq(z)).add(&q2.scale(r2 - rr2));
                sq(&s)
                    .sub(&h.mul(&q2).scale(4.0 * r2))
                    .scale(1.0 / (8.0 * r2 * t.minor))
            }
            // Not algebraic of low degree: curves are intersected with an
            // extrusion by sampling (`sampled::sampled_contacts`), never
            // through a chart. The constant keeps the polynomial root-free.
            Implicit::Surface(Surface::Extrusion(_))
            | Implicit::Surface(Surface::Sweep(_))
            | Implicit::Surface(Surface::Bspline(_)) => Poly::constant(1.0),
            Implicit::EllipticCylinder(e) => sq(x)
                .scale(e.b * e.b)
                .add(&sq(y).scale(e.a * e.a))
                .sub(&sq(q).scale(e.a * e.a * e.b * e.b))
                .scale(0.5 / (e.a * e.b * e.a.min(e.b))),
        }
    }

    /// The equation restricted to a chart of a curve.
    pub fn on_chart(&self, chart: &Chart) -> Poly {
        let f = self.frame();
        let [px, py, pz] = &chart.xyz;
        let q = &chart.q;
        // q·local = R·(X − o·q)
        let lx = |axis: DVec3| {
            px.sub(&q.scale(f.origin.x))
                .scale(axis.x)
                .add(&py.sub(&q.scale(f.origin.y)).scale(axis.y))
                .add(&pz.sub(&q.scale(f.origin.z)).scale(axis.z))
        };
        self.homogeneous(&lx(f.x), &lx(f.y), &lx(f.z), q)
    }
}

/// A polynomial chart of a curve: world homogeneous coordinates
/// `X(w)/q(w)` for `w ∈ [lo, hi]`, and the map `w ↦ t`.
#[derive(Clone, Debug)]
pub(crate) struct Chart {
    pub xyz: [Poly; 3],
    pub q: Poly,
    pub lo: f64,
    pub hi: f64,
    map: ChartMap,
}

#[derive(Clone, Copy, Debug)]
enum ChartMap {
    /// `t = t0 + w`
    Shift(f64),
    /// `t = c + 2·atan(w)`
    Angle(f64),
}

impl Chart {
    pub fn t(&self, w: f64) -> f64 {
        match self.map {
            ChartMap::Shift(t0) => t0 + w,
            ChartMap::Angle(c) => c + 2.0 * w.atan(),
        }
    }
}

/// Charts covering the curve on `[lo, hi]` (lines) or the whole period
/// (circles, ellipses). `centre` is a point near which a line is expanded
/// (conditioning of the coefficients).
pub(crate) fn charts(curve: &Curve, lo: f64, hi: f64, centre: DVec3) -> Vec<Chart> {
    match curve {
        Curve::Line(l) => {
            let t0 = l.project(centre).clamp(lo, hi);
            let o = l.eval(t0);
            let xyz = [
                Poly::linear(o.x, l.dir.x),
                Poly::linear(o.y, l.dir.y),
                Poly::linear(o.z, l.dir.z),
            ];
            vec![Chart {
                xyz,
                q: Poly::constant(1.0),
                lo: lo - t0,
                hi: hi - t0,
                map: ChartMap::Shift(t0),
            }]
        }
        Curve::Circle(c) => conic_charts(c.center, c.x * c.radius, c.y * c.radius),
        Curve::Ellipse(e) => conic_charts(e.center, e.x * e.a, e.y * e.b),
        // No polynomial form: intersection curves are sampled instead
        // (`sampled::marched_contacts`), so are splines
        // (`sampled::sampled_contacts`).
        Curve::Intersection(_) | Curve::Spline(_) | Curve::Bspline(_) => Vec::new(),
    }
}

fn conic_charts(c: DVec3, u: DVec3, v: DVec3) -> Vec<Chart> {
    [0.0, PI]
        .into_iter()
        .map(|offset| {
            let s = if offset == 0.0 { 1.0 } else { -1.0 };
            let (u, v) = (u * s, v * s);
            // X = c(1 + w²) + u(1 − w²) + v·2w, q = 1 + w²
            let coord = |c: f64, u: f64, v: f64| Poly::quadratic(c + u, 2.0 * v, c - u);
            Chart {
                xyz: [
                    coord(c.x, u.x, v.x),
                    coord(c.y, u.y, v.y),
                    coord(c.z, u.z, v.z),
                ],
                q: Poly::quadratic(1.0, 0.0, 1.0),
                lo: -1.0,
                hi: 1.0,
                map: ChartMap::Angle(offset),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::tests::Lcg;
    use crate::curve::{Circle, Line};
    use crate::surface::tests::random_frame;
    use crate::surface::{Cone, Cylinder, Sphere, Torus};

    fn surfaces(rng: &mut Lcg) -> Vec<Surface> {
        let mut out = Vec::new();
        for k in 0..20 {
            let frame = random_frame(rng);
            let r = rng.range(0.5, 20.0);
            out.push(Surface::Plane(crate::geom::Plane {
                origin: frame.origin,
                x: frame.x,
                y: frame.y,
            }));
            out.push(Surface::Cylinder(Cylinder { frame, radius: r }));
            out.push(Surface::Cone(Cone {
                frame,
                radius: if k % 3 == 0 { 0.0 } else { r },
                half_angle: rng.range(0.1, 1.4) * if k % 2 == 0 { 1.0 } else { -1.0 },
            }));
            out.push(Surface::Sphere(Sphere { frame, radius: r }));
            out.push(Surface::Torus(Torus {
                frame,
                major: r + rng.range(0.5, 10.0),
                minor: r,
            }));
        }
        out
    }

    #[test]
    fn signed_distance_is_the_distance_with_the_normal_sign() {
        let mut rng = Lcg(21);
        for s in surfaces(&mut rng) {
            for _ in 0..40 {
                let p = rng.vec(60.0);
                let d = signed_distance(&s, p);
                let (uv, q) = s.closest(p);
                assert!(
                    (d.abs() - q.distance(p)).abs() < 1e-9 * (1.0 + d.abs()),
                    "{s:?}"
                );
                if d.abs() > 1e-6 {
                    let side = (p - q).dot(s.normal(uv));
                    assert!(side * d >= -1e-9, "{s:?} {d} {side}");
                }
            }
        }
    }

    #[test]
    fn chart_polynomials_vanish_on_the_surface_points() {
        // F(P(t)) evaluated through the chart is (up to the positive factor
        // qⁿ) proportional to the signed distance near the surface: check
        // the sign and the zero set on random curves.
        let mut rng = Lcg(22);
        for s in surfaces(&mut rng) {
            let imp = Implicit::Surface(s.clone());
            let (x, y) = rng.axes();
            let curves = [
                Curve::Line(Line {
                    origin: rng.vec(30.0),
                    dir: x,
                }),
                Curve::Circle(Circle {
                    center: rng.vec(30.0),
                    x,
                    y,
                    radius: rng.range(1.0, 30.0),
                }),
            ];
            for c in curves {
                for ch in charts(&c, -50.0, 50.0, DVec3::ZERO) {
                    let p = imp.on_chart(&ch);
                    for k in 0..=20 {
                        let w = ch.lo + (ch.hi - ch.lo) * k as f64 / 20.0;
                        let pt = c.eval(ch.t(w));
                        let d = imp.sdist(pt);
                        let f = p.eval(w);
                        if d.abs() > 1e-3 && !matches!(s, Surface::Cone(_)) {
                            assert!(f * d > 0.0, "{s:?} {c:?}: f {f} d {d}");
                        }
                    }
                }
            }
        }
    }
}
