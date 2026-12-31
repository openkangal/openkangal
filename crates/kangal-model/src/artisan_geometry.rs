// SPDX-License-Identifier: AGPL-3.0-or-later
//! The geometry that flows on Artisan wires (artisan-core.md §12): a
//! kernel body (a wire, a sheet or a solid) behind the engine's opaque
//! [`Geometry`] handle, and, for planar curves, the profile they lie in.
//!
//! A curve made in a plane (a circle, a rectangle, a sketch's curves, a
//! planar polyline) keeps its 2D profile ([`Profile`]): the extrusion and
//! revolution nodes make a solid from it exactly as a Pad or a Shaft does
//! from a sketch (`profile::find_loops`, `profile::regions`, `prism`,
//! `revolve`). Every shape passes its kernel checker when it is made.

pub use crate::artisan_planar::{profile_of_pieces, profile_on};
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_artisan::hash::Fnv;
use kangal_artisan::{Geometry, GeometryData, GeometryKind, Value};
use kangal_kernel::body as kbody;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::tol;
use kangal_kernel::transform::Scaling;
use kangal_kernel::transform::Transform;
use kangal_kernel::wireframe::Piece;
use std::any::Any;

/// Curves in a plane, in its coordinates: what a sketch would hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub plane: Plane,
    pub curves: Vec<Curve2>,
}

/// A curve, surface or body: a kernel body that passes its checker.
#[derive(Debug)]
pub struct Shape {
    pub kind: GeometryKind,
    pub solid: Solid,
    /// The 2D curves of a planar curve (none for surfaces and bodies).
    pub profile: Option<Profile>,
    hash: u64,
    bounds: Option<(DVec3, DVec3)>,
    /// The bounds hold every point exactly (no free-form face or curve
    /// whose box was sampled).
    exact_bounds: bool,
}

impl Shape {
    /// The shape of `solid`, checked as its kind.
    pub fn new(
        kind: GeometryKind,
        solid: Solid,
        profile: Option<Profile>,
    ) -> Result<Shape, String> {
        let checked = match kind {
            GeometryKind::Curve => kangal_kernel::check_wire(&solid),
            GeometryKind::Surface => kangal_kernel::check_sheet(&solid),
            GeometryKind::Body => kangal_kernel::check_solid(&solid),
            other => return Err(format!("a {} is no exact geometry", other.name())),
        };
        if let Err(defects) = checked {
            return Err(format!(
                "the {} is not valid: {}",
                kind.name(),
                kangal_kernel::check::said(&defects)
            ));
        }
        let mut h = Fnv::new();
        h.str(kind.name());
        h.str(&format!("{solid:?}"));
        h.str(&format!("{profile:?}"));
        let (bounds, exact_bounds) = bounds_of(&solid);
        Ok(Shape {
            kind,
            solid,
            profile,
            hash: h.finish(),
            bounds,
            exact_bounds,
        })
    }

    /// The kind a kernel body is (a point body is no shape).
    pub fn of_body(solid: Solid) -> Result<Shape, String> {
        let kind = match solid.kind() {
            Some(kangal_kernel::brep::BodyKind::Solid) => GeometryKind::Body,
            Some(kangal_kernel::brep::BodyKind::Sheet) => GeometryKind::Surface,
            Some(kangal_kernel::brep::BodyKind::Wire) => GeometryKind::Curve,
            _ => return Err("the element holds no curve, surface or body".into()),
        };
        let profile = if kind == GeometryKind::Curve {
            profile_of_pieces(&pieces(&solid))
        } else {
            None
        };
        Shape::new(kind, solid, profile)
    }

    /// The curve of a profile: its curves lifted into space.
    pub fn of_profile(profile: Profile) -> Result<Shape, String> {
        let pieces: Vec<Piece> = profile
            .curves
            .iter()
            .filter_map(|c| crate::wireframe::lift(&profile.plane, c))
            .collect();
        if pieces.is_empty() {
            return Err("the profile has no curve".into());
        }
        let wire = kbody::wire(&pieces).map_err(|e| format!("no curve could be made: {e}"))?;
        Shape::new(GeometryKind::Curve, wire, Some(profile))
    }

    /// The curve of free 3D pieces (with their profile when they are
    /// planar lines and arcs).
    pub fn of_pieces(pieces: &[Piece]) -> Result<Shape, String> {
        let wire = kbody::wire(pieces).map_err(|e| format!("no curve could be made: {e}"))?;
        let profile = profile_of_pieces(pieces);
        Shape::new(GeometryKind::Curve, wire, profile)
    }

    pub fn into_value(self) -> Value {
        Value::Geometry(Geometry::new(self))
    }

    /// The box and whether it is exact.
    pub fn bounds(&self) -> Option<(DVec3, DVec3, bool)> {
        self.bounds.map(|(a, b)| (a, b, self.exact_bounds))
    }

    /// The shape moved by `t` (a rigid motion or a mirror).
    pub fn transformed(&self, t: &Transform) -> Result<Shape, String> {
        let solid = self.solid.transformed(t);
        // The profile's frame is carried as it is (a mirror leaves it
        // left-handed in space): its 2D curves stay what they are.
        let profile = self.profile.as_ref().map(|p| Profile {
            plane: Plane {
                origin: t.point(p.plane.origin),
                x: t.direction(p.plane.x),
                y: t.direction(p.plane.y),
            },
            curves: p.curves.clone(),
        });
        Shape::new(self.kind, solid, profile)
    }

    /// The shape scaled about a point (uniform scaling only).
    pub fn scaled(&self, center: DVec3, factor: f64) -> Result<Shape, String> {
        let s = Scaling::uniform(center, factor)
            .ok_or("the factor must be a positive finite number")?;
        let solid = self
            .solid
            .scaled(&s)
            .map_err(|e| format!("it cannot be scaled: {e}"))?;
        let profile = self.profile.as_ref().map(|p| Profile {
            plane: Plane {
                origin: s.point(p.plane.origin),
                x: p.plane.x,
                y: p.plane.y,
            },
            curves: p.curves.iter().map(|c| scale_curve2(c, factor)).collect(),
        });
        Shape::new(self.kind, solid, profile)
    }
}

impl GeometryData for Shape {
    fn kind(&self) -> GeometryKind {
        self.kind
    }

    fn content_hash(&self) -> u64 {
        self.hash
    }

    fn summary(&self) -> String {
        let s = &self.solid;
        let size = self
            .bounds
            .map(|(a, b)| {
                let d = b - a;
                format!(", box {:.3} x {:.3} x {:.3} mm", d.x, d.y, d.z)
            })
            .unwrap_or_default();
        match self.kind {
            GeometryKind::Curve => format!(
                "curve: {} edge{}, length {:.3} mm{}",
                s.edges.len(),
                if s.edges.len() == 1 { "" } else { "s" },
                length(s),
                if self.profile.is_some() {
                    ", planar"
                } else {
                    ""
                }
            ),
            GeometryKind::Surface => format!("surface: {} faces{size}", s.faces.len()),
            // `new` lets no field or mesh in.
            _ => format!(
                "body: {} lump{}, {} faces{size}",
                s.lumps.len(),
                if s.lumps.len() == 1 { "" } else { "s" },
                s.faces.len()
            ),
        }
    }

    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.bounds
    }

    fn is_finite(&self) -> bool {
        self.solid.vertices.iter().all(|p| p.is_finite())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The shape a value holds, if it is one of ours.
pub fn shape_of(v: &Value) -> Option<&Shape> {
    v.geometry()?.downcast::<Shape>()
}

fn scale_curve2(c: &Curve2, k: f64) -> Curve2 {
    match c {
        Curve2::Line { a, b } => Curve2::Line {
            a: *a * k,
            b: *b * k,
        },
        Curve2::Circle { center, radius } => Curve2::Circle {
            center: *center * k,
            radius: radius * k,
        },
        Curve2::Arc { center, start, end } => Curve2::Arc {
            center: *center * k,
            start: *start * k,
            end: *end * k,
        },
        Curve2::Point { p } => Curve2::Point { p: *p * k },
        Curve2::Ellipse {
            center,
            major,
            minor,
            arc,
        } => Curve2::Ellipse {
            center: *center * k,
            major: *major * k,
            minor: minor * k,
            arc: arc.map(|[s, e]| [s * k, e * k]),
        },
        Curve2::Spline {
            points,
            closed,
            start_tangent,
            end_tangent,
            shape,
        } => Curve2::Spline {
            points: points.iter().map(|p| *p * k).collect(),
            closed: *closed,
            start_tangent: *start_tangent,
            end_tangent: *end_tangent,
            shape: shape.mapped(points, |p| p * k),
        },
    }
}

/// The edges of a wire as pieces, in stored order.
pub fn pieces(solid: &Solid) -> Vec<Piece> {
    solid
        .edges
        .iter()
        .map(|e| (e.curve.clone(), [e.t0, e.t1]))
        .collect()
}

/// The total length of a wire's edges.
pub fn length(solid: &Solid) -> f64 {
    solid
        .edges
        .iter()
        .map(|e| kangal_kernel::wireframe::length(&e.curve, e.t0, e.t1))
        .sum()
}

/// `c`, given in plane `from`, in the coordinates of plane `to`; None when
/// the planes are not the same plane.
pub fn curve_into(c: &Curve2, from: &Plane, to: &Plane) -> Option<Curve2> {
    let (nf, nt) = (from.normal(), to.normal());
    if nf.cross(nt).length() > 1e-9 || (from.origin - to.origin).dot(nt).abs() > tol::LINEAR {
        return None;
    }
    let p = |q: DVec2| to.project(from.point(q, 0.0));
    let v = |q: DVec2| {
        let w = from.x * q.x + from.y * q.y;
        DVec2::new(w.dot(to.x), w.dot(to.y))
    };
    let flipped = nf.dot(nt) < 0.0;
    Some(match c {
        Curve2::Line { a, b } => Curve2::Line { a: p(*a), b: p(*b) },
        Curve2::Circle { center, radius } => Curve2::Circle {
            center: p(*center),
            radius: *radius,
        },
        Curve2::Arc { center, start, end } => {
            let (s, e) = if flipped { (end, start) } else { (start, end) };
            Curve2::Arc {
                center: p(*center),
                start: p(*s),
                end: p(*e),
            }
        }
        Curve2::Point { p: q } => Curve2::Point { p: p(*q) },
        Curve2::Ellipse {
            center,
            major,
            minor,
            arc,
        } => Curve2::Ellipse {
            center: p(*center),
            major: v(*major),
            minor: *minor,
            arc: arc.map(|[s, e]| if flipped { [p(e), p(s)] } else { [p(s), p(e)] }),
        },
        Curve2::Spline {
            points,
            closed,
            start_tangent,
            end_tangent,
            shape,
        } => Curve2::Spline {
            points: points.iter().map(|q| p(*q)).collect(),
            closed: *closed,
            start_tangent: start_tangent.map(v),
            end_tangent: end_tangent.map(v),
            shape: shape.mapped(points, p),
        },
    })
}

/// The box of a body, and whether it is exact: with a spline, a free-form
/// face or a marched edge some of it was found by a search.
fn bounds_of(solid: &Solid) -> (Option<(DVec3, DVec3)>, bool) {
    match kangal_kernel::extents::extents(solid) {
        Some(e) => (Some(e.corners()), e.exact),
        None => (None, true),
    }
}
