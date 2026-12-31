// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scaling of solids about a point (docs/design/transform.md §7).
//!
//! A [`Scaling`] is either **uniform** (`p ↦ c + k(p − c)`) or **along one
//! direction** `n` (`p ↦ p + (k − 1)((p − c)·n)n`, a Scaling with a
//! plane reference: the plane stays fixed, distances from it are multiplied
//! by `k`). The factor is positive; a negative factor is a mirror or a point
//! symmetry combined with a scaling and is left to [`super::Transform`].
//!
//! [`Solid::scaled`] maps every element **exactly** or refuses: under a
//! uniform scaling every curve and surface stays in its class (radii and
//! lengths times `k`); along a direction planes and lines stay, circles and
//! ellipses become ellipses (or circles), cylinders and cones stay only when
//! their axis is along the direction, spheres and tori never (unless
//! `k = 1`). Nothing is approximated. As for [`super::Transform`], index `i`
//! of the result is index `i` of the input; the determinant is positive, so
//! loops and `reversed` flags stay.

use crate::brep::{Edge, EdgeId, Face, FaceId, Solid};
use crate::check::{check_body, Defect};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{End, MarchedCurve};
use crate::spline::PlanarSpline;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DMat2, DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// A scaling about `center` by a positive `factor`, in all directions or
/// along one direction only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scaling {
    center: DVec3,
    factor: f64,
    /// `None`: uniform. `Some(n)`: along the unit direction `n`.
    direction: Option<DVec3>,
}

/// Why a solid cannot be scaled.
#[derive(Clone, Debug, PartialEq)]
pub enum ScaleError {
    /// The surface of `face` would leave the kernel's surface classes.
    Surface { face: FaceId, what: &'static str },
    /// The curve of `edge` (an intersection curve on such a surface) would
    /// leave the kernel's classes.
    Curve { edge: EdgeId, what: &'static str },
    /// A vertex of the result lies outside the model space
    /// ([`tol::MODEL_SIZE`]).
    OutsideModel,
    /// The result fails the checker of its kind ([`check_body`]): scaled down so far that edges or
    /// radii fall below the tolerance (or the input was invalid).
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ScaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScaleError::Surface { face, what } => write!(f, "face {face}: {what}"),
            ScaleError::Curve { edge, what } => write!(f, "edge {edge}: {what}"),
            ScaleError::OutsideModel => write!(f, "the scaled solid leaves the model space"),
            ScaleError::InvalidResult(d) => write!(
                f,
                "the scaled solid is not valid ({} defects; scaled below the tolerance?)",
                d.len()
            ),
        }
    }
}

impl std::error::Error for ScaleError {}

pub const NOT_AXIAL: &str = "a cylinder or cone stays one only when scaled along its axis";
pub const NOT_UNIFORM: &str = "a sphere or torus stays one only under uniform scaling";

/// A curve's parameter map: affine `t ↦ a·t + b`, or the skeleton map of an
/// intersection curve.
pub enum ParamMap {
    Affine(f64, f64),
    Marched(Arc<MarchedCurve>, Arc<MarchedCurve>),
}

impl Scaling {
    /// Uniform scaling about `center`; `None` unless `factor > 0` and
    /// everything is finite.
    pub fn uniform(center: DVec3, factor: f64) -> Option<Scaling> {
        (center.is_finite() && factor.is_finite() && factor > 0.0).then_some(Scaling {
            center,
            factor,
            direction: None,
        })
    }

    /// Scaling along `direction` only, fixing the plane through `center`
    /// perpendicular to it. `None` for a zero direction, a factor that is not
    /// positive, or non-finite input.
    pub fn along(center: DVec3, direction: DVec3, factor: f64) -> Option<Scaling> {
        let n = direction.try_normalize()?;
        (center.is_finite() && factor.is_finite() && factor > 0.0).then_some(Scaling {
            center,
            factor,
            direction: Some(n),
        })
    }

    /// Scaling along the normal of `plane`, which stays fixed (Scaling with a
    /// plane reference).
    pub fn about_plane(plane: &Plane, factor: f64) -> Option<Scaling> {
        Scaling::along(plane.origin, plane.normal(), factor)
    }

    pub fn center(&self) -> DVec3 {
        self.center
    }

    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// The unit direction of a directional scaling, `None` when uniform.
    pub fn direction(&self) -> Option<DVec3> {
        self.direction
    }

    /// Whether angles are kept (uniform, or a factor of exactly 1).
    pub fn is_similarity(&self) -> bool {
        self.direction.is_none() || self.factor == 1.0
    }

    pub fn point(&self, p: DVec3) -> DVec3 {
        let d = p - self.center;
        match self.direction {
            None => self.center + d * self.factor,
            Some(n) => p + n * ((self.factor - 1.0) * d.dot(n)),
        }
    }

    /// A free vector (the linear part).
    pub fn vector(&self, v: DVec3) -> DVec3 {
        match self.direction {
            None => v * self.factor,
            Some(n) => v + n * ((self.factor - 1.0) * v.dot(n)),
        }
    }

    /// The largest factor by which a length grows.
    pub fn stretch(&self) -> f64 {
        match self.direction {
            None => self.factor,
            Some(_) => self.factor.max(1.0),
        }
    }

    /// The surface-parameter map for `surface` (before the scaling):
    /// `surface.scaled(s)` at `map_uv(surface, uv)` is `s.point(surface.eval(uv))`.
    /// `None` when the surface is not representable after the scaling.
    pub fn map_uv(&self, surface: &Surface, uv: DVec2) -> Option<DVec2> {
        self.surface(surface).ok().map(|(_, m)| m * uv)
    }

    /// The plane scaled, and its parameter map.
    fn plane(&self, p: &Plane) -> (Plane, DMat2) {
        let origin = self.point(p.origin);
        if self.direction.is_none() {
            let m = DMat2::from_diagonal(DVec2::splat(self.factor));
            return (Plane { origin, ..*p }, m);
        }
        let (lx, ly) = (self.vector(p.x), self.vector(p.y));
        let x = lx.normalize();
        let ly_x = ly.dot(x);
        let y = (ly - x * ly_x).normalize();
        let m = DMat2::from_cols(DVec2::new(lx.length(), 0.0), DVec2::new(ly_x, ly.dot(y)));
        (Plane { origin, x, y }, m)
    }

    /// The image of a surface frame when it is again an orthonormal frame up
    /// to a lateral factor (in `x`, `y`) and an axial one (in `z`), with
    /// those factors.
    fn frame(&self, f: &Frame) -> Option<(Frame, f64, f64)> {
        let origin = self.point(f.origin);
        if self.direction.is_none() {
            return Some((Frame { origin, ..*f }, self.factor, self.factor));
        }
        let (lx, ly, lz) = (self.vector(f.x), self.vector(f.y), self.vector(f.z));
        let z = lz.normalize();
        let (a, b) = (lx.length(), ly.length());
        let eps = tol::ANGULAR;
        let ok = lx.dot(z).abs() <= eps * a
            && ly.dot(z).abs() <= eps * b
            && lx.dot(ly).abs() <= eps * a * b
            && (a - b).abs() <= eps * a.max(b);
        if !ok {
            return None;
        }
        let x = (lx - z * lx.dot(z)).normalize();
        let frame = Frame {
            origin,
            x,
            y: z.cross(x),
            z,
        };
        Some((frame, 0.5 * (a + b), lz.length()))
    }

    /// The surface scaled, and its parameter map, or why it cannot be.
    fn surface(&self, s: &Surface) -> Result<(Surface, DMat2), &'static str> {
        let axial = |mu: f64| DMat2::from_diagonal(DVec2::new(1.0, mu));
        Ok(match *s {
            Surface::Plane(p) => {
                let (p, m) = self.plane(&p);
                (Surface::Plane(p), m)
            }
            Surface::Cylinder(c) => {
                let (frame, lat, ax) = self.frame(&c.frame).ok_or(NOT_AXIAL)?;
                let radius = c.radius * lat;
                (Surface::Cylinder(Cylinder { frame, radius }), axial(ax))
            }
            Surface::Cone(c) => {
                let (frame, lat, ax) = self.frame(&c.frame).ok_or(NOT_AXIAL)?;
                let half_angle = if self.is_similarity() {
                    c.half_angle
                } else {
                    (c.half_angle.tan() * lat / ax).atan()
                };
                let cone = Cone {
                    frame,
                    radius: c.radius * lat,
                    half_angle,
                };
                (Surface::Cone(cone), axial(ax))
            }
            Surface::Sphere(sp) => {
                let (frame, lat, _) = self.similar_frame(&sp.frame)?;
                let radius = sp.radius * lat;
                (Surface::Sphere(Sphere { frame, radius }), DMat2::IDENTITY)
            }
            Surface::Torus(t) => {
                let (frame, lat, _) = self.similar_frame(&t.frame)?;
                let torus = Torus {
                    frame,
                    major: t.major * lat,
                    minor: t.minor * lat,
                };
                (Surface::Torus(torus), DMat2::IDENTITY)
            }
            // The 2D curve scales with the lateral factor; heights with the
            // axial one.
            // Affine maps keep the parameters of a rational surface.
            Surface::Sweep(ref x) => (
                Surface::Sweep(Arc::new(x.map(|p| self.point(p), false))),
                DMat2::IDENTITY,
            ),
            Surface::Bspline(ref x) => (
                Surface::Bspline(Arc::new(x.map(|p| self.point(p), false))),
                DMat2::IDENTITY,
            ),
            Surface::Extrusion(ref x) => {
                let (frame, lat, ax) = self.frame(&x.frame).ok_or(NOT_AXIAL)?;
                let curve = x.curve.map_points(|q| q * lat);
                (
                    Surface::Extrusion(PlanarSpline::new(frame, curve)),
                    axial(ax),
                )
            }
        })
    }

    /// [`Scaling::frame`] with equal lateral and axial factors.
    fn similar_frame(&self, f: &Frame) -> Result<(Frame, f64, f64), &'static str> {
        match self.frame(f) {
            Some((frame, lat, ax)) if (lat - ax).abs() <= tol::ANGULAR * lat.max(ax) => {
                Ok((frame, lat, ax))
            }
            _ => Err(NOT_UNIFORM),
        }
    }

    /// The ellipse `center + a1·cos t + a2·sin t` (`a1`, `a2` conjugate
    /// semi-diameters, before the scaling) scaled, in principal axes, with
    /// its parameter shift; a circle when the axes come out equal.
    fn conic(&self, center: DVec3, a1: DVec3, a2: DVec3) -> (Curve, ParamMap) {
        let center = self.point(center);
        let (a1, a2) = (self.vector(a1), self.vector(a2));
        let (l1, l2) = (a1.length(), a2.length());
        let m = a1.dot(a2);
        // P(t' + φ) = c + p·cos t' + q·sin t' with p ⟂ q: t' = t − φ.
        let phi = if m.abs() <= tol::PARAM * l1 * l2 {
            0.0
        } else {
            0.5 * (2.0 * m).atan2(l1 * l1 - l2 * l2)
        };
        let (s, c) = phi.sin_cos();
        let p = a1 * c + a2 * s;
        let q = a2 * c - a1 * s;
        let a = p.length();
        let x = p / a;
        let y = (q - x * q.dot(x)).normalize();
        let b = q.dot(y);
        let curve = if (a - b).abs() <= tol::PARAM * a.max(b) {
            Curve::Circle(Circle {
                center,
                x,
                y,
                radius: 0.5 * (a + b),
            })
        } else {
            Curve::Ellipse(Ellipse { center, x, y, a, b })
        };
        (curve, ParamMap::Affine(1.0, -phi))
    }

    /// The curve scaled, and its parameter map, or why it cannot be.
    pub fn curve(&self, c: &Curve) -> Result<(Curve, ParamMap), &'static str> {
        let k = self.factor;
        Ok(match c {
            Curve::Line(l) => {
                let d = self.vector(l.dir);
                let a = d.length();
                let line = Line {
                    origin: self.point(l.origin),
                    dir: if self.direction.is_none() {
                        l.dir
                    } else {
                        d / a
                    },
                };
                (Curve::Line(line), ParamMap::Affine(a, 0.0))
            }
            Curve::Circle(ci) if self.direction.is_none() => (
                Curve::Circle(Circle {
                    center: self.point(ci.center),
                    radius: ci.radius * k,
                    ..*ci
                }),
                ParamMap::Affine(1.0, 0.0),
            ),
            Curve::Ellipse(e) if self.direction.is_none() => (
                Curve::Ellipse(Ellipse {
                    center: self.point(e.center),
                    a: e.a * k,
                    b: e.b * k,
                    ..*e
                }),
                ParamMap::Affine(1.0, 0.0),
            ),
            Curve::Circle(ci) => self.conic(ci.center, ci.x * ci.radius, ci.y * ci.radius),
            Curve::Ellipse(e) => self.conic(e.center, e.x * e.a, e.y * e.b),
            Curve::Intersection(m) => {
                let new = Arc::new(self.marched(m)?);
                let map = ParamMap::Marched(m.clone(), new.clone());
                (Curve::Intersection(new), map)
            }
            Curve::Bspline(b) => (
                Curve::Bspline(Arc::new(b.map_points(|p| self.point(p)))),
                ParamMap::Affine(1.0, 0.0),
            ),
            Curve::Spline(s) => {
                let (frame, lat, _) = self.frame(&s.frame).ok_or(NOT_AXIAL)?;
                let curve = s.curve.map_points(|q| q * lat);
                (
                    Curve::Spline(PlanarSpline::new(frame, curve)),
                    ParamMap::Affine(1.0, 0.0),
                )
            }
        })
    }

    fn marched(&self, m: &MarchedCurve) -> Result<MarchedCurve, &'static str> {
        let (a, ma) = self.surface(&m.a)?;
        let (b, mb) = self.surface(&m.b)?;
        let points: Vec<DVec3> = m.points.iter().map(|&p| self.point(p)).collect();
        let params = if self.direction.is_none() {
            m.params.iter().map(|t| t * self.factor).collect()
        } else {
            // Cumulative chord length of the new skeleton.
            let mut acc = 0.0;
            let mut out = Vec::with_capacity(points.len());
            for (i, p) in points.iter().enumerate() {
                if i > 0 {
                    acc += p.distance(points[i - 1]);
                }
                out.push(acc);
            }
            out
        };
        let end = |e: End| match e {
            End::Point(p) => End::Point(self.point(p)),
            other => other,
        };
        Ok(MarchedCurve {
            a,
            b,
            points,
            uv_a: m.uv_a.iter().map(|&q| ma * q).collect(),
            uv_b: m.uv_b.iter().map(|&q| mb * q).collect(),
            params,
            start: end(m.start),
            end: end(m.end),
            deviation: m.deviation * self.stretch(),
        })
    }

    /// The parameter on `new` of the image of the point at `t` on `old`.
    fn marched_param(&self, old: &MarchedCurve, new: &MarchedCurve, t: f64) -> f64 {
        if self.direction.is_none() {
            return t * self.factor;
        }
        let n = old.params.len();
        let [_, len] = old.range();
        let [_, len_new] = new.range();
        if n < 2 || len <= 0.0 {
            return t;
        }
        let (k, r) = if old.is_closed() {
            let k = (t / len).floor();
            (k, t - k * len)
        } else {
            (0.0, t.clamp(0.0, len))
        };
        let i = old.params.partition_point(|&p| p <= r).clamp(1, n - 1) - 1;
        let seg = old.params[i + 1] - old.params[i];
        let f = if seg > 0.0 {
            (r - old.params[i]) / seg
        } else {
            0.0
        };
        let seg_new = new.params[i + 1] - new.params[i];
        let est = k * len_new + new.params[i] + f * seg_new;
        if f <= 0.0 || f >= 1.0 {
            return est;
        }
        // Inside a chord the refined point is the foot in the plane normal
        // to the chord, which is not kept by an affinity: project the image.
        let target = self.point(old.eval(t));
        let (mut lo, mut hi) = (est - seg_new, est + seg_new);
        if !new.is_closed() {
            lo = lo.max(0.0);
            hi = hi.min(len_new);
        }
        new.project_in(target, lo, hi)
    }

    fn edge(&self, e: &Edge) -> Result<Edge, &'static str> {
        let (curve, map) = self.curve(&e.curve)?;
        let (t0, t1) = match map {
            ParamMap::Affine(a, b) => (a * e.t0 + b, a * e.t1 + b),
            ParamMap::Marched(old, new) => {
                let t0 = self.marched_param(&old, &new, e.t0);
                if e.is_closed() {
                    (t0, t0 + new.range()[1])
                } else {
                    (t0, self.marched_param(&old, &new, e.t1))
                }
            }
        };
        Ok(Edge {
            curve,
            t0,
            t1,
            gap: e.gap * self.stretch(),
            ..e.clone()
        })
    }
}

impl Solid {
    /// The body scaled by `s`, exactly, or the reason it cannot be. Vertex,
    /// edge, face, shell and lump `i` of the result is `i` of `self`; the
    /// result passes the checker of its kind (`check_solid` for a solid,
    /// `check_sheet` or `check_wire` for a surface or curve scaled by
    /// Surface Design's Scaling).
    pub fn scaled(&self, s: &Scaling) -> Result<Solid, ScaleError> {
        let faces = self
            .faces
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (surface, _) = s
                    .surface(&f.surface)
                    .map_err(|what| ScaleError::Surface { face: i, what })?;
                Ok(Face {
                    surface,
                    reversed: f.reversed,
                    loops: f.loops.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let vertices: Vec<DVec3> = self.vertices.iter().map(|&p| s.point(p)).collect();
        if vertices
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > tol::MODEL_SIZE)
        {
            return Err(ScaleError::OutsideModel);
        }
        let edges = self
            .edges
            .iter()
            .enumerate()
            .map(|(i, e)| {
                s.edge(e)
                    .map_err(|what| ScaleError::Curve { edge: i, what })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let r = Solid {
            vertices,
            edges,
            faces,
            shells: self.shells.clone(),
            lumps: self.lumps.clone(),
        };
        check_body(&r).map_err(ScaleError::InvalidResult)?;
        Ok(r)
    }
}
