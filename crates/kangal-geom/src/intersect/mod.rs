// SPDX-License-Identifier: AGPL-3.0-or-later
//! Intersections of analytic curves and surfaces
//! (docs/design/intersections.md).
//!
//! | Entry point | Pairs |
//! |-------------|-------|
//! | [`curve_surface`], [`curve_surface_in`] | {line, circle, ellipse} × {plane, cylinder, cone, sphere, torus} |
//! | [`curve_curve`], [`curve_curve_in`], [`min_distance`] | {line, circle, ellipse} × {line, circle, ellipse} |
//! | [`surface_surface`] | every pair of {plane, cylinder, cone, sphere, torus} |
//!
//! Every result lies on both inputs within [`tol::LINEAR`]; tangency and
//! coincidence are classified explicitly ([`Contact`]); nothing returns NaN or
//! panics on valid input. What cannot be decided is an error
//! ([`IsectError::Uncertain`]), never a silently dropped branch.

mod curve_curve;
mod curve_surface;
mod implicit;
mod known_contact;
mod marched;
pub(crate) mod marched_digest;
mod marched_samples;
pub mod poly;
mod sampled;
mod ssi_analytic;
mod ssi_extrusion;
mod ssi_extrusion_quadric;
mod ssi_general;
mod ssi_graph;
mod ssi_revolved;
mod surface_surface;

pub use curve_curve::{curve_curve, curve_curve_in, min_distance};
pub use curve_surface::{curve_surface, curve_surface_in};
pub use implicit::signed_distance;
pub(crate) use known_contact::KnownContact;
pub use marched::normal_curvature;
pub use marched::{refine_point, sine_and_gap, End, MarchedCurve, Tangency};
pub use ssi_analytic::{analytic, coincident};
pub use surface_surface::surface_surface;
pub(crate) use surface_surface::{forget, surface_surface_beside};

use crate::curve::Curve;
use crate::tol;
use glam::{DVec2, DVec3};

/// How two entities meet at a point or along a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// They cross: the curve passes from one side of the surface to the
    /// other (curve / surface), the curves cross (coplanar curves) or meet at
    /// an angle (curves in space), the surfaces cross along the curve.
    Transversal,
    /// They touch without crossing (within the tolerance band), with parallel
    /// tangents / normals.
    Tangent,
    /// At a cone apex, where the surface normal is undefined. Topologically
    /// the caller must decide with the apex vertex.
    Singular,
}

/// A point where a curve meets a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveSurfaceHit {
    /// Curve parameter (periodic curves: in `[0, 2π)` for the unbounded
    /// entry, in the range for the bounded one).
    pub t: f64,
    pub point: DVec3,
    /// Surface parameters of the point (`u = 0` at a pole).
    pub uv: DVec2,
    pub contact: Contact,
    /// Angle between the curve tangent and the surface (0 = tangent).
    pub angle: f64,
    /// The parameter interval around `t` where the curve is within `LINEAR`
    /// of the surface. Wide for tangent and grazing contacts; booleans may
    /// treat its ends as the extent of the contact.
    pub band: [f64; 2],
}

/// Result of a curve / surface intersection.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveSurfaceResult {
    pub hits: Vec<CurveSurfaceHit>,
    /// `Some(range)` when the curve lies in the surface over the whole
    /// (queried) range; then `hits` is empty.
    pub on_surface: Option<[f64; 2]>,
}

/// A point where two curves meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveCurveHit {
    pub ta: f64,
    pub tb: f64,
    /// Midpoint of the two curve points (they are within `LINEAR`).
    pub point: DVec3,
    pub contact: Contact,
    /// Interval of `ta` where the curves are within `LINEAR` of each other
    /// (as far as it could be bounded; wide for tangent contacts).
    pub band_a: [f64; 2],
}

/// The curves share a carrier over these parameter intervals, with
/// `tb = sign·ta + offset` (exact for lines, circles and ellipses).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overlap {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub sign: f64,
    pub offset: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CurveCurveResult {
    pub hits: Vec<CurveCurveHit>,
    pub overlaps: Vec<Overlap>,
}

/// An axis-aligned box: the region of interest of a surface / surface
/// intersection (general intersection curves are traced only inside it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: DVec3,
    pub max: DVec3,
}

impl Aabb {
    pub fn new(a: DVec3, b: DVec3) -> Aabb {
        Aabb {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// The cube of half-size `h` around `c`.
    pub fn around(c: DVec3, h: f64) -> Aabb {
        Aabb::new(c - DVec3::splat(h), c + DVec3::splat(h))
    }

    pub fn diagonal(&self) -> f64 {
        (self.max - self.min).length()
    }

    pub fn center(&self) -> DVec3 {
        0.5 * (self.min + self.max)
    }

    pub fn contains(&self, p: DVec3, margin: f64) -> bool {
        p.cmpge(self.min - DVec3::splat(margin)).all()
            && p.cmple(self.max + DVec3::splat(margin)).all()
    }

    /// Distance from `p` to the box (0 inside).
    pub fn distance(&self, p: DVec3) -> f64 {
        (p - p.clamp(self.min, self.max)).length()
    }

    pub fn is_valid(&self) -> bool {
        self.min.is_finite() && self.max.is_finite() && self.min.cmple(self.max).all()
    }
}

/// The surfaces of an intersection share all their points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coincidence {
    /// Same surface, normals in the same direction.
    Same,
    /// Same surface, opposite normals.
    Opposite,
}

/// The geometry of an intersection curve.
#[derive(Clone, Debug, PartialEq)]
pub enum IsectGeom {
    /// An exact curve over `range` (`t0 ≤ t1`, possibly infinite for lines;
    /// a full period for closed circles and ellipses).
    Exact { curve: Curve, range: [f64; 2] },
    /// A traced curve: polyline skeleton refined onto both surfaces on
    /// evaluation (see [`MarchedCurve`]).
    Marched(Box<MarchedCurve>),
}

/// A branch of a surface / surface intersection.
#[derive(Clone, Debug, PartialEq)]
pub struct IsectCurve {
    pub geom: IsectGeom,
    /// `Transversal`: the surfaces cross along the curve. `Tangent`: they
    /// touch along all of it (e.g. a cylinder inside a cylinder of the same
    /// radius… along a line, a sphere inscribed in a cylinder along a circle).
    pub contact: Contact,
}

impl IsectCurve {
    /// A point of the curve at its parameter `t`.
    pub fn eval(&self, t: f64) -> DVec3 {
        match &self.geom {
            IsectGeom::Exact { curve, .. } => curve.eval(t),
            IsectGeom::Marched(m) => m.eval(t),
        }
    }

    /// Parameter range (`[0, length]` for marched curves).
    pub fn range(&self) -> [f64; 2] {
        match &self.geom {
            IsectGeom::Exact { range, .. } => *range,
            IsectGeom::Marched(m) => m.range(),
        }
    }
}

/// What a point of a surface / surface intersection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    /// The surfaces touch at this point only.
    Isolated,
    /// Branches meet here (a tangent crossing, a cone apex): curve ends.
    Junction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsectPoint {
    pub point: DVec3,
    pub uv_a: DVec2,
    pub uv_b: DVec2,
    pub kind: PointKind,
}

/// Result of a surface / surface intersection.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceSurface {
    Coincident(Coincidence),
    /// Curves and points (both possibly empty: no intersection).
    Curves {
        curves: Vec<IsectCurve>,
        points: Vec<IsectPoint>,
    },
}

impl SurfaceSurface {
    pub fn curves(&self) -> &[IsectCurve] {
        match self {
            SurfaceSurface::Curves { curves, .. } => curves,
            SurfaceSurface::Coincident(_) => &[],
        }
    }

    pub fn points(&self) -> &[IsectPoint] {
        match self {
            SurfaceSurface::Curves { points, .. } => points,
            SurfaceSurface::Coincident(_) => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IsectError {
    InvalidCurve(&'static str),
    InvalidSurface(&'static str),
    /// A parameter range that is not finite, reversed, or longer than a
    /// period.
    InvalidRange,
    InvalidRegion,
    /// The configuration could not be decided within the tolerances (e.g.
    /// surfaces tangent along a curve that is not an analytic special case,
    /// marching that could not pass a near-singular place). `near` is a
    /// point of the trouble.
    Uncertain {
        reason: &'static str,
        near: DVec3,
    },
    /// The caller stopped the operation ([`crate::interrupt`]).
    Stopped,
}

impl std::fmt::Display for IsectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IsectError::InvalidCurve(e) => write!(f, "invalid curve: {e}"),
            IsectError::InvalidSurface(e) => write!(f, "invalid surface: {e}"),
            IsectError::InvalidRange => write!(f, "invalid parameter range"),
            IsectError::InvalidRegion => write!(f, "invalid region"),
            IsectError::Stopped => write!(f, "stopped"),
            IsectError::Uncertain { reason, near } => {
                write!(f, "undecided intersection near {near}: {reason}")
            }
        }
    }
}

impl std::error::Error for IsectError {}

/// Whether two unit directions are parallel (either sense).
pub(crate) fn parallel(a: DVec3, b: DVec3) -> bool {
    a.cross(b).length() <= tol::ANGULAR
}

#[cfg(test)]
mod tests_nurbs;

#[cfg(test)]
pub(crate) mod tests {
    use crate::curve::{Circle, Curve, Ellipse, Line};
    use crate::geom::{Frame, Plane};
    use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
    use glam::DVec3;

    fn mv(f: &Frame, p: DVec3) -> DVec3 {
        f.to_world(p)
    }

    fn mvd(f: &Frame, d: DVec3) -> DVec3 {
        f.x * d.x + f.y * d.y + f.z * d.z
    }

    fn mvf(f: &Frame, g: &Frame) -> Frame {
        Frame {
            origin: mv(f, g.origin),
            x: mvd(f, g.x),
            y: mvd(f, g.y),
            z: mvd(f, g.z),
        }
    }

    /// The curve moved by the rigid motion local → world of `f`.
    pub fn move_curve(c: &Curve, f: &Frame) -> Curve {
        match c {
            Curve::Line(l) => Curve::Line(Line {
                origin: mv(f, l.origin),
                dir: mvd(f, l.dir),
            }),
            Curve::Circle(k) => Curve::Circle(Circle {
                center: mv(f, k.center),
                x: mvd(f, k.x),
                y: mvd(f, k.y),
                radius: k.radius,
            }),
            Curve::Ellipse(e) => Curve::Ellipse(Ellipse {
                center: mv(f, e.center),
                x: mvd(f, e.x),
                y: mvd(f, e.y),
                a: e.a,
                b: e.b,
            }),
            // A rigid motion keeps the parameters of both surfaces.
            Curve::Intersection(m) => {
                let mut m = (**m).clone();
                m.a = move_surface(&m.a, f);
                m.b = move_surface(&m.b, f);
                for p in &mut m.points {
                    *p = mv(f, *p);
                }
                if let super::End::Point(p) = &mut m.start {
                    *p = mv(f, *p);
                }
                if let super::End::Point(p) = &mut m.end {
                    *p = mv(f, *p);
                }
                Curve::Intersection(std::sync::Arc::new(m))
            }
            Curve::Spline(s) => Curve::Spline(crate::spline::PlanarSpline {
                frame: mvf(f, &s.frame),
                curve: s.curve.clone(),
            }),
            Curve::Bspline(b) => Curve::Bspline(std::sync::Arc::new(b.map_points(|p| mv(f, p)))),
        }
    }

    pub fn move_surface(s: &Surface, f: &Frame) -> Surface {
        match s {
            Surface::Plane(p) => Surface::Plane(Plane {
                origin: mv(f, p.origin),
                x: mvd(f, p.x),
                y: mvd(f, p.y),
            }),
            Surface::Cylinder(c) => Surface::Cylinder(Cylinder {
                frame: mvf(f, &c.frame),
                ..*c
            }),
            Surface::Cone(c) => Surface::Cone(Cone {
                frame: mvf(f, &c.frame),
                ..*c
            }),
            Surface::Sphere(c) => Surface::Sphere(Sphere {
                frame: mvf(f, &c.frame),
                ..*c
            }),
            Surface::Torus(c) => Surface::Torus(Torus {
                frame: mvf(f, &c.frame),
                ..*c
            }),
            Surface::Extrusion(s) => Surface::Extrusion(crate::spline::PlanarSpline {
                frame: mvf(f, &s.frame),
                curve: s.curve.clone(),
            }),
            Surface::Sweep(x) => Surface::Sweep(std::sync::Arc::new(x.map(|p| mv(f, p), false))),
            Surface::Bspline(x) => {
                Surface::Bspline(std::sync::Arc::new(x.map(|p| mv(f, p), false)))
            }
        }
    }
}
