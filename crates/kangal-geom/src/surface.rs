// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analytic surfaces: plane, cylinder, cone, sphere, torus
//! (docs/design/kernel.md §3).
//!
//! Every surface is a map `(u, v) ↦ P(u, v)` in a right-handed orthonormal
//! [`Frame`] `(O; X, Y, Z)`. With `e(u) = cos u·X + sin u·Y`:
//!
//! | Surface | `P(u, v)` | Domain | Poles |
//! |---------|-----------|--------|-------|
//! | `Plane` | `origin + u·x + v·y` | ℝ² | — |
//! | `Cylinder` | `O + r·e(u) + v·Z` | `u` periodic `2π`, `v ∈ ℝ` | — |
//! | `Cone` | `O + (r + v·tan α)·e(u) + v·Z` | `u` periodic, `v` on the side of the apex where the radius is ≥ 0 | apex at `v = −r / tan α` |
//! | `Sphere` | `O + r(cos v·e(u) + sin v·Z)` | `u` periodic, `v ∈ [−π/2, π/2]` | `v = ±π/2` |
//! | `Torus` | `O + (R + r cos v)·e(u) + r sin v·Z` | both periodic `2π` | — |
//! | `Extrusion` | `O + c_x(u)·X + c_y(u)·Y + v·Z`, `c` a planar B-spline ([`PlanarSpline`]) | `u` in the B-spline's domain (periodic when it is), `v ∈ ℝ` | — |
//! | `Sweep` | a rational B-spline surface swept along a closed edge chain ([`SweepSurface`]) | `u` periodic, `v ∈ [0, 1]` | — |
//! | `Bspline` | a general tensor-product (rational) B-spline surface ([`BsplineSurface`], docs/design/nurbs-face.md) | the knot domain, periodic where the net is | — |
//!
//! The surface normal is `∂P/∂u × ∂P/∂v` normalised; it points away from the
//! axis (cylinder, cone), away from the centre (sphere) and away from the tube
//! centre circle (torus). It is evaluated in closed form, so it is defined at
//! the poles too (at the cone apex it depends on `u`). A face says whether its
//! outward normal is the surface normal or its opposite (`Face::reversed`).
//!
//! The extrusion's normal points to the right of its curve seen from `+Z`.
//!
//! Only ring tori (`R > r > 0`) are supported; horn and spindle tori
//! (`R ≤ r`) are rejected by [`Surface::validate`].

use crate::bspline::BsplineSurface;
use crate::curve::{is_frame, wrap_angle};
use crate::geom::{Frame, Plane};
use crate::spline::PlanarSpline;
use crate::sweep::SweepSurface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::borrow::Cow;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    pub frame: Frame,
    pub radius: f64,
}

/// `half_angle` is the angle between the axis and the generators, in
/// `(−π/2, π/2)` and not 0: positive when the radius grows with `v`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub frame: Frame,
    /// Radius at `v = 0` (≥ 0).
    pub radius: f64,
    pub half_angle: f64,
}

impl Cone {
    /// Radius of the circle at height `v`.
    pub fn radius_at(&self, v: f64) -> f64 {
        self.radius + v * self.half_angle.tan()
    }

    /// Height of the apex.
    pub fn apex_v(&self) -> f64 {
        -self.radius / self.half_angle.tan()
    }

    pub fn apex(&self) -> DVec3 {
        self.frame.origin + self.frame.z * self.apex_v()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub frame: Frame,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Torus {
    pub frame: Frame,
    /// Distance from the axis to the centre of the tube.
    pub major: f64,
    /// Radius of the tube.
    pub minor: f64,
}

/// The collapsed end rows of a B-spline surface periodic in `u` and
/// clamped in `v`: the edge of the domain at `v0` (or `v1`) is the curve of
/// the first (last) control row, a single point when all of the row's
/// points are one.
fn bspline_poles(b: &BsplineSurface) -> Vec<Pole> {
    let [periodic_u, periodic_v] = b.periodic();
    if !periodic_u || periodic_v {
        return Vec::new();
    }
    let [nu, nv] = b.count();
    let q = b.degree()[1];
    let k = b.knots(1);
    let clamped = |r: std::ops::Range<usize>| k[r].windows(2).all(|w| w[0] == w[1]);
    let [_, [v0, v1]] = b.domain();
    let mut out = Vec::new();
    for (j, v, side, ends) in [
        (0, v0, PoleSide::Min, clamped(0..q + 1)),
        (nv - 1, v1, PoleSide::Max, clamped(nv..nv + q + 1)),
    ] {
        let p = b.point(0, j);
        if ends && (1..nu).all(|i| b.point(i, j).distance(p) <= tol::LINEAR) {
            out.push(Pole { point: p, v, side });
        }
    }
    out
}

/// A singular point of a parametrisation, where `u` is undefined: the poles
/// of a sphere, the apex of a cone, and a row of a B-spline surface
/// closed in `u` that collapses to one point (a spline sphere or a surface
/// of revolution touching its axis, as IGES and STEP files carry them). It
/// sits at the low (`Min`) or high
/// (`Max`) end of the `v` range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoleSide {
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pole {
    pub point: DVec3,
    pub v: f64,
    pub side: PoleSide,
}

/// The parameter domain. Unbounded directions use infinite bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain {
    pub u: [f64; 2],
    pub v: [f64; 2],
    pub u_period: Option<f64>,
    pub v_period: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// `P = origin + u·x + v·y`; normal `x × y`.
    Plane(Plane),
    Cylinder(Cylinder),
    Cone(Cone),
    Sphere(Sphere),
    Torus(Torus),
    /// The linear extrusion of a planar B-spline along its frame's `Z` (the
    /// side face of a Pad of a sketch spline; a B-spline surface of degree
    /// `(p, 1)`).
    Extrusion(PlanarSpline),
    /// A swept fillet or chamfer face along a closed chain of general edges
    /// (a rational B-spline surface, [`SweepSurface`]).
    Sweep(Arc<SweepSurface>),
    /// A general tensor-product (rational) B-spline surface: the free-form
    /// face (docs/design/nurbs-face.md).
    Bspline(Arc<BsplineSurface>),
}

/// `e(u)` and `e'(u)` in the frame.
fn radial(f: &Frame, u: f64) -> (DVec3, DVec3) {
    let (s, c) = u.sin_cos();
    (f.x * c + f.y * s, f.y * c - f.x * s)
}

/// Angle of the local point around Z in `[0, 2π)`, 0 on the axis.
fn angle(l: DVec3) -> f64 {
    if l.x == 0.0 && l.y == 0.0 {
        0.0
    } else {
        wrap_angle(l.y.atan2(l.x))
    }
}

impl Surface {
    pub fn eval(&self, uv: DVec2) -> DVec3 {
        let (u, v) = (uv.x, uv.y);
        match self {
            Surface::Plane(p) => p.origin + p.x * u + p.y * v,
            Surface::Cylinder(c) => {
                let (e, _) = radial(&c.frame, u);
                c.frame.origin + e * c.radius + c.frame.z * v
            }
            Surface::Cone(c) => {
                let (e, _) = radial(&c.frame, u);
                c.frame.origin + e * c.radius_at(v) + c.frame.z * v
            }
            Surface::Sphere(s) => {
                let (e, _) = radial(&s.frame, u);
                let (sv, cv) = v.sin_cos();
                s.frame.origin + (e * cv + s.frame.z * sv) * s.radius
            }
            Surface::Torus(t) => {
                let (e, _) = radial(&t.frame, u);
                let (sv, cv) = v.sin_cos();
                t.frame.origin + e * (t.major + t.minor * cv) + t.frame.z * (t.minor * sv)
            }
            Surface::Extrusion(x) => x.surface_eval(uv),
            Surface::Sweep(x) => x.eval(uv),
            Surface::Bspline(x) => x.eval(uv),
        }
    }

    /// First derivatives `[∂P/∂u, ∂P/∂v]`.
    pub fn d1(&self, uv: DVec2) -> [DVec3; 2] {
        let (u, v) = (uv.x, uv.y);
        match self {
            Surface::Plane(p) => [p.x, p.y],
            Surface::Cylinder(c) => {
                let (_, de) = radial(&c.frame, u);
                [de * c.radius, c.frame.z]
            }
            Surface::Cone(c) => {
                let (e, de) = radial(&c.frame, u);
                [de * c.radius_at(v), e * c.half_angle.tan() + c.frame.z]
            }
            Surface::Sphere(s) => {
                let (e, de) = radial(&s.frame, u);
                let (sv, cv) = v.sin_cos();
                [de * (s.radius * cv), (s.frame.z * cv - e * sv) * s.radius]
            }
            Surface::Torus(t) => {
                let (e, de) = radial(&t.frame, u);
                let (sv, cv) = v.sin_cos();
                [
                    de * (t.major + t.minor * cv),
                    (t.frame.z * cv - e * sv) * t.minor,
                ]
            }
            Surface::Extrusion(x) => x.surface_d1(uv),
            Surface::Sweep(x) => x.d1(uv),
            Surface::Bspline(x) => x.d1(uv),
        }
    }

    /// Second derivatives `[∂²P/∂u², ∂²P/∂u∂v, ∂²P/∂v²]`.
    pub fn d2(&self, uv: DVec2) -> [DVec3; 3] {
        let (u, v) = (uv.x, uv.y);
        match self {
            Surface::Plane(_) => [DVec3::ZERO; 3],
            Surface::Cylinder(c) => {
                let (e, _) = radial(&c.frame, u);
                [-e * c.radius, DVec3::ZERO, DVec3::ZERO]
            }
            Surface::Cone(c) => {
                let (e, de) = radial(&c.frame, u);
                [-e * c.radius_at(v), de * c.half_angle.tan(), DVec3::ZERO]
            }
            Surface::Sphere(s) => {
                let (e, de) = radial(&s.frame, u);
                let (sv, cv) = v.sin_cos();
                [
                    -e * (s.radius * cv),
                    -de * (s.radius * sv),
                    -(e * cv + s.frame.z * sv) * s.radius,
                ]
            }
            Surface::Torus(t) => {
                let (e, de) = radial(&t.frame, u);
                let (sv, cv) = v.sin_cos();
                [
                    -e * (t.major + t.minor * cv),
                    -de * (t.minor * sv),
                    -(e * cv + t.frame.z * sv) * t.minor,
                ]
            }
            Surface::Extrusion(x) => x.surface_d2(uv),
            Surface::Sweep(x) => x.d2(uv),
            Surface::Bspline(x) => x.d2(uv),
        }
    }

    /// Unit surface normal (`∂P/∂u × ∂P/∂v` normalised), in closed form.
    pub fn normal(&self, uv: DVec2) -> DVec3 {
        let (u, v) = (uv.x, uv.y);
        match self {
            Surface::Plane(p) => p.normal(),
            Surface::Cylinder(c) => radial(&c.frame, u).0,
            Surface::Cone(c) => {
                let (s, co) = c.half_angle.sin_cos();
                radial(&c.frame, u).0 * co - c.frame.z * s
            }
            Surface::Sphere(Sphere { frame, .. }) | Surface::Torus(Torus { frame, .. }) => {
                let (sv, cv) = v.sin_cos();
                radial(frame, u).0 * cv + frame.z * sv
            }
            Surface::Extrusion(x) => x.surface_normal(uv),
            Surface::Sweep(x) => x.normal(uv),
            Surface::Bspline(x) => x.normal(uv),
        }
    }

    /// Places all over a free-form surface, some in every span of it, with
    /// their parameters: what the search of a closest point starts from.
    /// They may lie a little past its ends. Empty for the other surfaces.
    pub fn samples(&self) -> Cow<'_, [(DVec2, DVec3)]> {
        match self {
            Surface::Sweep(x) => Cow::Borrowed(x.samples()),
            Surface::Bspline(x) => Cow::Owned(x.kept_places()),
            _ => Cow::Borrowed(&[]),
        }
    }

    /// Parameters of the point of the surface closest to `p` (angles in
    /// `[0, 2π)`, the sphere's `v` in `[−π/2, π/2]`, the cone's `v` clamped to
    /// its nappe). For a point on the surface this inverts [`Surface::eval`].
    /// Where the closest point is not unique (on an axis, at a centre) a
    /// deterministic one is returned (`u = 0`, `v = 0`).
    pub fn project(&self, p: DVec3) -> DVec2 {
        match self {
            Surface::Plane(pl) => pl.project(p),
            Surface::Cylinder(c) => {
                let l = c.frame.to_local(p);
                DVec2::new(angle(l), l.z)
            }
            Surface::Cone(c) => {
                let l = c.frame.to_local(p);
                let rho = l.x.hypot(l.y);
                let t = c.half_angle.tan();
                // Closest point on the generator in the half-plane through p
                // (the opposite generator is never closer), clamped at the apex.
                let v = (l.z + t * (rho - c.radius)) / (1.0 + t * t);
                let apex = c.apex_v();
                let v = if t > 0.0 { v.max(apex) } else { v.min(apex) };
                DVec2::new(angle(l), v)
            }
            Surface::Sphere(s) => {
                let l = s.frame.to_local(p);
                let rho = l.x.hypot(l.y);
                let v = if rho == 0.0 && l.z == 0.0 {
                    0.0
                } else {
                    l.z.atan2(rho)
                };
                DVec2::new(angle(l), v)
            }
            Surface::Torus(t) => {
                let l = t.frame.to_local(p);
                let rho = l.x.hypot(l.y);
                // In the meridian half-plane through p the closest point is on
                // that half-plane's tube circle (R > r).
                let (a, b) = (rho - t.major, l.z);
                let v = if a == 0.0 && b == 0.0 {
                    0.0
                } else {
                    wrap_angle(b.atan2(a))
                };
                DVec2::new(angle(l), v)
            }
            Surface::Extrusion(x) => x.surface_project(p),
            Surface::Sweep(x) => x.project(p),
            Surface::Bspline(x) => x.project(p),
        }
    }

    /// Closest point of the surface and its parameters.
    pub fn closest(&self, p: DVec3) -> (DVec2, DVec3) {
        let uv = self.project(p);
        (uv, self.eval(uv))
    }

    pub fn distance(&self, p: DVec3) -> f64 {
        self.closest(p).1.distance(p)
    }

    pub fn domain(&self) -> Domain {
        let all = [f64::NEG_INFINITY, f64::INFINITY];
        let turn = [0.0, TAU];
        match self {
            Surface::Plane(_) => Domain {
                u: all,
                v: all,
                u_period: None,
                v_period: None,
            },
            Surface::Cylinder(_) => Domain {
                u: turn,
                v: all,
                u_period: Some(TAU),
                v_period: None,
            },
            Surface::Cone(c) => Domain {
                u: turn,
                v: if c.half_angle > 0.0 {
                    [c.apex_v(), f64::INFINITY]
                } else {
                    [f64::NEG_INFINITY, c.apex_v()]
                },
                u_period: Some(TAU),
                v_period: None,
            },
            Surface::Sphere(_) => Domain {
                u: turn,
                v: [-FRAC_PI_2, FRAC_PI_2],
                u_period: Some(TAU),
                v_period: None,
            },
            Surface::Torus(_) => Domain {
                u: turn,
                v: turn,
                u_period: Some(TAU),
                v_period: Some(TAU),
            },
            Surface::Extrusion(x) => Domain {
                u: x.domain(),
                v: all,
                u_period: x.period(),
                v_period: None,
            },
            Surface::Sweep(x) => Domain {
                u: [0.0, x.period()],
                v: [0.0, 1.0],
                u_period: Some(x.period()),
                v_period: None,
            },
            Surface::Bspline(x) => {
                let [u, v] = x.domain();
                Domain {
                    u,
                    v,
                    u_period: x.period(0),
                    v_period: x.period(1),
                }
            }
        }
    }

    /// The singular points of the parametrisation.
    pub fn poles(&self) -> Vec<Pole> {
        match self {
            Surface::Cone(c) => vec![Pole {
                point: c.apex(),
                v: c.apex_v(),
                side: if c.half_angle > 0.0 {
                    PoleSide::Min
                } else {
                    PoleSide::Max
                },
            }],
            Surface::Sphere(s) => vec![
                Pole {
                    point: s.frame.origin - s.frame.z * s.radius,
                    v: -FRAC_PI_2,
                    side: PoleSide::Min,
                },
                Pole {
                    point: s.frame.origin + s.frame.z * s.radius,
                    v: FRAC_PI_2,
                    side: PoleSide::Max,
                },
            ],
            Surface::Bspline(b) => bspline_poles(b),
            _ => Vec::new(),
        }
    }

    /// The pole within `tol` of `p`, if any.
    pub fn pole_at(&self, p: DVec3, tol: f64) -> Option<Pole> {
        match self {
            Surface::Cone(_) | Surface::Sphere(_) | Surface::Bspline(_) => self
                .poles()
                .into_iter()
                .find(|q| q.point.distance(p) <= tol),
            _ => None,
        }
    }

    /// Whether the definition is usable: finite, orthonormal frame, radii
    /// larger than the modelling tolerance, a ring torus, a proper cone.
    pub fn validate(&self) -> Result<(), &'static str> {
        let frame_ok = |f: &Frame| f.is_valid();
        let big = |r: f64| r.is_finite() && r > tol::LINEAR;
        match self {
            Surface::Plane(p) => {
                if !p.origin.is_finite() || !is_frame(p.x, p.y) {
                    return Err("plane axes are not orthonormal");
                }
            }
            Surface::Cylinder(c) => {
                if !frame_ok(&c.frame) {
                    return Err("cylinder frame is not orthonormal");
                }
                if !big(c.radius) {
                    return Err("cylinder radius is not larger than the tolerance");
                }
            }
            Surface::Cone(c) => {
                if !frame_ok(&c.frame) {
                    return Err("cone frame is not orthonormal");
                }
                if !c.radius.is_finite() || c.radius < 0.0 {
                    return Err("cone radius is negative");
                }
                if !c.half_angle.is_finite()
                    || c.half_angle.abs() <= tol::PARAM
                    || c.half_angle.abs() >= FRAC_PI_2 - tol::PARAM
                {
                    return Err("cone half angle is not in (-pi/2, pi/2) without 0");
                }
            }
            Surface::Sphere(s) => {
                if !frame_ok(&s.frame) {
                    return Err("sphere frame is not orthonormal");
                }
                if !big(s.radius) {
                    return Err("sphere radius is not larger than the tolerance");
                }
            }
            Surface::Torus(t) => {
                if !frame_ok(&t.frame) {
                    return Err("torus frame is not orthonormal");
                }
                if !big(t.minor) {
                    return Err("torus minor radius is not larger than the tolerance");
                }
                if !t.major.is_finite() || t.major - t.minor <= tol::LINEAR {
                    return Err("torus is not a ring torus (major radius must exceed minor)");
                }
            }
            Surface::Extrusion(x) => x.validate()?,
            Surface::Sweep(x) => x.validate()?,
            // Checked when it was built; its fields are private.
            Surface::Bspline(_) => {}
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::curve::tests::Lcg;
    pub(crate) use crate::testing::random_frame;
    use std::f64::consts::PI;

    fn surfaces(rng: &mut Lcg) -> Vec<Surface> {
        let mut out = Vec::new();
        for k in 0..30 {
            let frame = random_frame(rng);
            let r = rng.range(0.05, 30.0);
            out.push(Surface::Plane(Plane {
                origin: frame.origin,
                x: frame.x,
                y: frame.y,
            }));
            out.push(Surface::Cylinder(Cylinder { frame, radius: r }));
            let half_angle = rng.range(0.05, 1.5) * if k % 2 == 0 { 1.0 } else { -1.0 };
            out.push(Surface::Cone(Cone {
                frame,
                radius: if k % 3 == 0 { 0.0 } else { r },
                half_angle,
            }));
            out.push(Surface::Sphere(Sphere { frame, radius: r }));
            let minor = rng.range(0.05, 10.0);
            out.push(Surface::Torus(Torus {
                frame,
                major: minor + rng.range(0.01, 30.0),
                minor,
            }));
        }
        out
    }

    /// Parameters in the domain, with extra weight on the special places.
    fn sample(s: &Surface, rng: &mut Lcg, k: usize) -> DVec2 {
        let d = s.domain();
        let u = match k % 5 {
            0 => 0.0,
            1 => TAU - 1e-11,
            _ => rng.range(0.0, TAU),
        };
        match s {
            Surface::Plane(_) => DVec2::new(rng.range(-50.0, 50.0), rng.range(-50.0, 50.0)),
            Surface::Cylinder(_) => DVec2::new(u, rng.range(-50.0, 50.0)),
            Surface::Cone(c) => {
                let apex = c.apex_v();
                let side = if c.half_angle > 0.0 { 1.0 } else { -1.0 };
                let off = match k % 7 {
                    0 => 1e-7,
                    1 => 1e-3,
                    _ => rng.range(0.0, 40.0),
                };
                DVec2::new(u, apex + side * off)
            }
            Surface::Sphere(_) => {
                let v = match k % 7 {
                    0 => FRAC_PI_2 - 1e-7,
                    1 => -FRAC_PI_2 + 1e-7,
                    2 => FRAC_PI_2 - 1e-3,
                    _ => rng.range(d.v[0], d.v[1]),
                };
                DVec2::new(u, v)
            }
            Surface::Torus(_) => {
                let v = match k % 7 {
                    0 => 0.0,
                    1 => TAU - 1e-11,
                    2 => PI,
                    _ => rng.range(0.0, TAU),
                };
                DVec2::new(u, v)
            }
            Surface::Extrusion(_) => DVec2::new(rng.range(d.u[0], d.u[1]), rng.range(-50.0, 50.0)),
            Surface::Sweep(_) | Surface::Bspline(_) => {
                DVec2::new(rng.range(d.u[0], d.u[1]), rng.range(d.v[0], d.v[1]))
            }
        }
    }

    fn same_angle(a: f64, b: f64) -> bool {
        let d = (a - b).rem_euclid(TAU);
        d.min(TAU - d) < 1e-6
    }

    #[test]
    fn evaluate_then_invert_gives_the_same_point_and_parameters() {
        let mut rng = Lcg(21);
        for s in surfaces(&mut rng) {
            s.validate().unwrap();
            for k in 0..60 {
                let uv = sample(&s, &mut rng, k);
                let p = s.eval(uv);
                let back = s.project(p);
                let scale = 1.0 + p.length();
                assert!(
                    s.eval(back).distance(p) < 1e-9 * scale,
                    "{s:?} {uv} -> {back}"
                );
                // Parameters agree, except u where it is undefined (poles).
                let at_pole = s.poles().iter().any(|q| q.point.distance(p) < 1e-5);
                let d = s.domain();
                if !at_pole {
                    if d.u_period.is_some() {
                        assert!(same_angle(uv.x, back.x), "{s:?} u {uv} -> {back}");
                    } else {
                        assert!((uv.x - back.x).abs() < 1e-9 * scale);
                    }
                }
                if d.v_period.is_some() {
                    assert!(same_angle(uv.y, back.y), "{s:?} v {uv} -> {back}");
                } else {
                    assert!((uv.y - back.y).abs() < 1e-6, "{s:?} v {uv} -> {back}");
                }
            }
        }
    }

    #[test]
    fn projection_of_points_off_the_surface_is_the_closest_point() {
        let mut rng = Lcg(22);
        for s in surfaces(&mut rng) {
            for k in 0..30 {
                let uv = sample(&s, &mut rng, k);
                let n = s.normal(uv);
                let p0 = s.eval(uv);
                // Move along the normal, by less than the smallest radius of
                // curvature so the foot point stays the closest point.
                let reach = match s {
                    Surface::Plane(_) => 20.0,
                    Surface::Cylinder(c) => c.radius * 0.9,
                    Surface::Sphere(sp) => sp.radius * 0.9,
                    // Towards the axis the point must not get closer to the
                    // opposite side of the tube.
                    Surface::Torus(t) => t.minor.min(t.major - t.minor) * 0.9,
                    Surface::Cone(_)
                    | Surface::Extrusion(_)
                    | Surface::Sweep(_)
                    | Surface::Bspline(_) => continue,
                };
                let h = rng.range(-reach, reach);
                let p = p0 + n * h;
                let (_, q) = s.closest(p);
                assert!(
                    (q.distance(p) - h.abs()).abs() < 1e-9 * (1.0 + p.length()),
                    "{s:?}: {} vs {h}",
                    q.distance(p)
                );
            }
        }
    }

    #[test]
    fn cone_projection_beats_dense_sampling() {
        let mut rng = Lcg(23);
        for s in surfaces(&mut rng) {
            let Surface::Cone(c) = s else { continue };
            for _ in 0..10 {
                let p = c.frame.origin + rng.vec(30.0);
                let d = s.distance(p);
                let apex = c.apex_v();
                let side = if c.half_angle > 0.0 { 1.0 } else { -1.0 };
                for i in 0..200 {
                    for j in 0..100 {
                        let uv = DVec2::new(i as f64 / 200.0 * TAU, apex + side * j as f64 * 0.8);
                        assert!(s.eval(uv).distance(p) >= d - 1e-9 * (1.0 + d), "{c:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn derivatives_and_normal_match_finite_differences() {
        let mut rng = Lcg(24);
        for s in surfaces(&mut rng) {
            for k in 2..12 {
                let uv = sample(&s, &mut rng, k);
                let h = 1e-5;
                let (du, dv) = (DVec2::new(h, 0.0), DVec2::new(0.0, h));
                let [su, sv] = s.d1(uv);
                let fu = (s.eval(uv + du) - s.eval(uv - du)) / (2.0 * h);
                let fv = (s.eval(uv + dv) - s.eval(uv - dv)) / (2.0 * h);
                let scale = 1.0 + su.length() + sv.length();
                assert!((fu - su).length() < 1e-6 * scale, "{s:?} su");
                assert!((fv - sv).length() < 1e-6 * scale, "{s:?} sv");
                let [suu, suv, svv] = s.d2(uv);
                let gu = |w: DVec2| s.d1(w)[0];
                let gv = |w: DVec2| s.d1(w)[1];
                let fuu = (gu(uv + du) - gu(uv - du)) / (2.0 * h);
                let fuv = (gu(uv + dv) - gu(uv - dv)) / (2.0 * h);
                let fvv = (gv(uv + dv) - gv(uv - dv)) / (2.0 * h);
                assert!((fuu - suu).length() < 1e-6 * scale, "{s:?} suu");
                assert!((fuv - suv).length() < 1e-6 * scale, "{s:?} suv");
                assert!((fvv - svv).length() < 1e-6 * scale, "{s:?} svv");
                let cross = su.cross(sv);
                if cross.length() > 1e-6 {
                    assert!(
                        (cross.normalize() - s.normal(uv)).length() < 1e-9,
                        "{s:?} normal"
                    );
                }
            }
        }
    }

    #[test]
    fn normals_point_away_from_the_inside() {
        let f = Frame::WORLD;
        let p = DVec2::new(0.3, 0.2);
        let cyl = Surface::Cylinder(Cylinder {
            frame: f,
            radius: 2.0,
        });
        assert!(cyl.normal(p).dot(cyl.eval(p) - DVec3::Z * 0.2) > 0.0);
        let sph = Surface::Sphere(Sphere {
            frame: f,
            radius: 2.0,
        });
        assert!(sph.normal(p).dot(sph.eval(p)) > 0.0);
        let tor = Surface::Torus(Torus {
            frame: f,
            major: 5.0,
            minor: 1.0,
        });
        let centre = DVec3::new(0.3f64.cos(), 0.3f64.sin(), 0.0) * 5.0;
        assert!(tor.normal(p).dot(tor.eval(p) - centre) > 0.0);
        // Pole normals of a sphere are the axis.
        assert!((sph.normal(DVec2::new(1.0, FRAC_PI_2)) - DVec3::Z).length() < 1e-12);
    }

    #[test]
    fn degenerate_surfaces_are_rejected() {
        let f = Frame::WORLD;
        let bad = [
            Surface::Cylinder(Cylinder {
                frame: f,
                radius: 0.0,
            }),
            Surface::Sphere(Sphere {
                frame: f,
                radius: f64::NAN,
            }),
            Surface::Cone(Cone {
                frame: f,
                radius: 1.0,
                half_angle: 0.0,
            }),
            Surface::Torus(Torus {
                frame: f,
                major: 1.0,
                minor: 1.0,
            }),
            Surface::Torus(Torus {
                frame: f,
                major: 0.5,
                minor: 1.0,
            }),
            Surface::Cylinder(Cylinder {
                frame: Frame { z: DVec3::X, ..f },
                radius: 1.0,
            }),
        ];
        for s in bad {
            assert!(s.validate().is_err(), "{s:?}");
        }
    }
}
