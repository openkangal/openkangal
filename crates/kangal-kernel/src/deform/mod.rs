// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies bent, twisted, tapered, stretched, sheared or pulled softly out of
//! shape (docs/design/surface-options.md §6): a smooth map of space applied
//! to every face, edge and vertex.
//!
//! The faces and edges stay the ones they were, in number and order. Every
//! surface becomes the cubic B-spline surface through the mapped points of a
//! grid over the same parameters, every edge the curve through its mapped
//! points; the grids are doubled until edges lie on their faces within the
//! modelling tolerance.

mod bulge;
mod carry;
mod fit;
mod local;
mod raised;
#[cfg(test)]
mod tests;

pub use bulge::{bulged, BulgeError, Bulged};
pub use carry::{soft, Carried, CarryPair};
pub use raised::{raised, RaiseError};

use crate::brep::{Edge, Solid};
use crate::check::{check_body, Defect};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::uv::{edge_samples, loop_uv};
use glam::{DMat3, DQuat, DVec3};
use std::fmt;
use std::sync::Arc;

/// A map of space. The first ones act along an axis: its start stays where it
/// is, the value is reached at its end, and beyond both ends the map carries
/// on as between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deformation {
    /// The axis becomes an arc of this angle (radians) towards `axis.side`,
    /// as long as it was.
    Bend { axis: Axis, angle: f64 },
    /// Turned about the axis by this angle (radians) at its end.
    Twist { axis: Axis, angle: f64 },
    /// This many times as wide about the axis at its end.
    Taper { axis: Axis, factor: f64 },
    /// This many times as long along the axis.
    Stretch { axis: Axis, factor: f64 },
    /// Moved to `axis.side` by this length at the end of the axis.
    Shear { axis: Axis, offset: f64 },
    /// Moved by `vector` at `center`, less and less further out, not at all
    /// from `radius` on.
    Pull {
        center: DVec3,
        radius: f64,
        vector: DVec3,
    },
}

/// The axis of a deformation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub start: DVec3,
    /// Unit direction.
    pub dir: DVec3,
    pub length: f64,
    /// Unit direction across the axis: where a bend or a shear goes.
    pub side: DVec3,
}

impl Axis {
    /// From `start` to `end`; `side` is laid square to it (any direction
    /// across when it runs along it). `None` without a length.
    pub fn new(start: DVec3, end: DVec3, side: DVec3) -> Option<Axis> {
        let length = start.distance(end);
        let dir = (end - start).try_normalize()?;
        let side = side - dir * side.dot(dir);
        (length > crate::tol::LINEAR).then(|| Axis {
            start,
            dir,
            length,
            side: if side.length() > 1e-9 {
                side.normalize()
            } else {
                dir.any_orthonormal_vector()
            },
        })
    }

    /// The share of the length `p` is at, and its offset from the axis.
    fn split(&self, p: DVec3) -> (f64, DVec3) {
        let z = (p - self.start).dot(self.dir);
        (z / self.length, p - self.start - self.dir * z)
    }
}

impl Deformation {
    /// Where the point `p` goes.
    pub fn point(&self, p: DVec3) -> DVec3 {
        match self {
            Deformation::Bend { axis, angle } => {
                if angle.abs() < 1e-9 {
                    return p;
                }
                let (t, off) = axis.split(p);
                let radius = axis.length / angle;
                let x = off.dot(axis.side);
                let across = off - axis.side * x;
                let (s, c) = (angle * t).sin_cos();
                axis.start
                    + across
                    + axis.side * (radius - (radius - x) * c)
                    + axis.dir * ((radius - x) * s)
            }
            Deformation::Twist { axis, angle } => {
                let (t, off) = axis.split(p);
                p - off + DQuat::from_axis_angle(axis.dir, angle * t) * off
            }
            Deformation::Taper { axis, factor } => {
                let (t, off) = axis.split(p);
                p + off * ((factor - 1.0) * t)
            }
            Deformation::Stretch { axis, factor } => {
                let (t, _) = axis.split(p);
                p + axis.dir * ((factor - 1.0) * t * axis.length)
            }
            Deformation::Shear { axis, offset } => {
                let (t, _) = axis.split(p);
                p + axis.side * (offset * t)
            }
            Deformation::Pull {
                center,
                radius,
                vector,
            } => {
                let r = p.distance_squared(*center) / (radius * radius);
                if r >= 1.0 {
                    return p;
                }
                p + *vector * (1.0 - r).powi(4)
            }
        }
    }

    fn valid(&self) -> bool {
        match self {
            Deformation::Bend { angle, .. } | Deformation::Twist { angle, .. } => angle.is_finite(),
            Deformation::Taper { factor, .. } | Deformation::Stretch { factor, .. } => {
                factor.is_finite() && *factor > 0.0
            }
            Deformation::Shear { offset, .. } => offset.is_finite(),
            Deformation::Pull {
                center,
                radius,
                vector,
            } => center.is_finite() && vector.is_finite() && radius.is_finite() && *radius > 0.0,
        }
    }
}

/// Does `map` turn space inside out at `p`?
fn folds(map: &dyn Fn(DVec3) -> DVec3, p: DVec3) -> bool {
    let h = 1e-4;
    let d = |a: DVec3| (map(p + a * h) - map(p - a * h)) / (2.0 * h);
    let m = DMat3::from_cols(d(DVec3::X), d(DVec3::Y), d(DVec3::Z));
    !(m.determinant() > 1e-4)
}

/// Why a body cannot be deformed.
#[derive(Clone, Debug, PartialEq)]
pub enum DeformError {
    /// A value is not a number, or a factor or radius is not above zero.
    BadValue,
    /// The body would turn inside out: bent tighter than it is thick,
    /// tapered to nothing, pulled through itself.
    Folds,
    /// A face or an edge cannot be followed closely enough: this far off
    /// (mm).
    NotFitted {
        deviation: f64,
    },
    /// One place of the start curves is to go to two.
    Pairs {
        at: DVec3,
    },
    /// A face has no place in the plane of its parameters.
    Face {
        face: usize,
    },
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for DeformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeformError::BadValue => write!(f, "a value cannot be used"),
            DeformError::Folds => write!(f, "the body would turn inside out"),
            DeformError::NotFitted { deviation } => {
                write!(f, "a face is followed only within {deviation:.6}")
            }
            DeformError::Pairs { at } => write!(f, "{at} is to go to two places"),
            DeformError::Face { face } => write!(f, "face {face} has no parameters"),
            DeformError::InvalidResult(d) => write!(f, "{}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for DeformError {}

/// Samples of an edge where its face's parameters are looked for.
const SEGMENTS: usize = 48;

/// `body` (a solid, a sheet or a wire) with `how` applied to it. Vertex,
/// edge and face `i` are those of `body`. Passes [`check_body`].
pub fn deformed(body: &Solid, how: &Deformation) -> Result<Solid, DeformError> {
    if !how.valid() {
        return Err(DeformError::BadValue);
    }
    // A pull may leave the places looked at where they are and dent the
    // face between them.
    let forms = match how {
        Deformation::Pull { .. } => Forms::Fitted,
        _ => Forms::FlatKept,
    };
    mapped(body, &|p| how.point(p), forms)
}

/// [`deformed`] with any map of space. Its forms are made finer only where
/// they stray, so `map` may change its bend at places ([`local`]).
pub fn deformed_by(body: &Solid, map: &dyn Fn(DVec3) -> DVec3) -> Result<Solid, DeformError> {
    mapped(body, map, Forms::Local)
}

/// The curve of `e` with `map` applied to it, over the parameters it had.
pub(crate) fn mapped_edge(e: &Edge, map: &dyn Fn(DVec3) -> DVec3) -> Result<Curve, DeformError> {
    fit::edge(e, map).map(|c| Curve::Bspline(Arc::new(c)))
}

/// How the surfaces of a mapped body are made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Forms {
    /// B-splines through ever more points everywhere.
    Fitted,
    /// [`Forms::Fitted`], but a face that comes out flat is a plane: the ends
    /// of a twisted tooth. Planes in one plane meet exactly.
    FlatKept,
    /// B-splines made finer only where they stray ([`local`]).
    Local,
}

fn mapped(body: &Solid, map: &dyn Fn(DVec3) -> DVec3, forms: Forms) -> Result<Solid, DeformError> {
    let locally = forms == Forms::Local;
    if body.vertices.iter().any(|p| folds(map, *p)) {
        return Err(DeformError::Folds);
    }
    let mut out = body.clone();
    for v in &mut out.vertices {
        *v = map(*v);
    }
    for e in &mut out.edges {
        *e = Edge {
            curve: Curve::Bspline(Arc::new(if locally {
                local::edge(e, map)?
            } else {
                fit::edge(e, map)?
            })),
            ..e.clone()
        };
    }
    let samples = edge_samples(body, SEGMENTS);
    for (k, face) in body.faces.iter().enumerate() {
        let mut lo = glam::DVec2::INFINITY;
        let mut hi = glam::DVec2::NEG_INFINITY;
        for lp in &face.loops {
            let uv = loop_uv(face, lp, &samples).map_err(|_| DeformError::Face { face: k })?;
            for q in uv {
                lo = lo.min(q.uv);
                hi = hi.max(q.uv);
            }
        }
        let area = fit::Area::of(&face.surface, lo, hi);
        if area.inside(8).any(|uv| folds(map, face.surface.eval(uv))) {
            return Err(DeformError::Folds);
        }
        if forms == Forms::FlatKept {
            if let Some(flat) = fit::plane(&face.surface, &area, map) {
                out.faces[k].surface = Surface::Plane(flat);
                continue;
            }
        }
        let s = if locally {
            local::surface(&face.surface, &area, map)?
        } else {
            fit::surface(&face.surface, &area, map)?
        };
        out.faces[k].surface = Surface::Bspline(Arc::new(s));
    }
    check_body(&out).map_err(DeformError::InvalidResult)?;
    Ok(out)
}
