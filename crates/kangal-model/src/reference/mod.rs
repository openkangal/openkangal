// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometrical sets and reference elements: Point, Line and Plane
//! (docs/design/features.md §16).
//!
//! A reference element is a feature whose definition names other geometry
//! (`doc::Reference`: a reference feature or origin plane, a face, edge or
//! vertex of a body by topological name, a sketch point or line) and whose
//! result is a point, a finite line or a plane in space ([`Resolved`]). It is
//! resolved by the update like any feature ([`resolve`]); every place that
//! takes a plane, a direction, an axis or a point reads the result through
//! [`feature_geometry`].
//!
//! This file holds what a reference resolves to and the entry points of the
//! resolver; `defs` the stored definitions, `axis_system` axis systems and
//! frames, `resolve` and `resolve_defs` the resolver, `planes` and
//! `curve_item` its geometry, `bitangent` lines tangent to two circles, `absolute_ref` the part's own elements.

mod absolute_ref;
mod axis_euler;
mod axis_system;
mod bitangent;
mod curve_item;
mod defs;
mod extent;
mod measured;
mod planes;
mod resolve;
mod resolve_defs;
mod sketch_position;

pub use absolute_ref::AbsoluteRef;
pub use axis_euler::{turned_axes, turns_of};
pub use axis_system::{
    complete_axes, frame_geometry, frame_part, frame_plane, AxisSystemDef, FramePart, FrameRef,
};
pub use defs::{LineDef, PlaneDef, PointDef};
pub use extent::part_extent;
pub(crate) use planes::symmetric_eigen;
pub use planes::{final_body, plane_axes_from_face, plane_between};

use crate::body::Body;
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::sketch::SketchEntity;
use crate::transformation::Geometry;
use curve_item::chained;
use glam::DVec3;
use kangal_kernel::brep::Surface;
use kangal_kernel::curve::Circle;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Lengths and distances below this are zero (mm).
const EPS: f64 = 1e-9;

/// A Geometrical Set: a container beside the bodies that holds non-solid
/// features (reference elements, sketches, wires and sheets). Stored as a
/// section of the flat feature list, like a body (features.md §12, §16); a set
/// in a set names the set it is in, and shows below it in the tree
/// (open-bodies.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeometricalSet {
    /// The set this one is in (its father); `None`: the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub father: Option<crate::doc::FeatureId>,
}

/// How far a line goes (the Length type): limited by its two ends, or
/// infinite on one side or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineLength {
    /// From its start to its end.
    #[default]
    Length,
    /// Infinite both ways: the start and end lengths are not used.
    Infinite,
    /// Infinite on the side of its start; the end length is used.
    InfiniteStart,
    /// Infinite on the side of its end; the start length is used.
    InfiniteEnd,
}

impl LineLength {
    pub fn is_default(&self) -> bool {
        *self == LineLength::Length
    }
}

/// How far an infinite side of a line reaches from its anchor (mm). A line
/// longer than any part is enough, and
/// a shorter reach keeps the line exact in the viewport's single-precision
/// coordinates and is far beyond any part.
pub const INFINITE_LINE_REACH: f64 = 1.0e5;

/// How a point on a curve is placed (Distance on curve / Ratio of
/// curve length).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveMeasure {
    /// A length along the curve from its start (its end when reversed).
    #[default]
    Distance,
    /// A ratio of the curve's length, 0 at the start, 1 at the end.
    Ratio,
}

/// What a reference element is in space, as the update resolved it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolved {
    Point(DVec3),
    /// A finite line from `start` to `end`.
    Line {
        start: DVec3,
        end: DVec3,
    },
    Plane(Plane),
    /// An axis system: its origin and right-handed orthonormal axes.
    Frame {
        origin: DVec3,
        x: DVec3,
        y: DVec3,
        z: DVec3,
    },
}

/// The geometry of one part of an axis system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartGeometry {
    Point(DVec3),
    /// An axis: a point on it and its unit direction (unbounded).
    Axis(DVec3, DVec3),
    Plane(Plane),
}

impl PartGeometry {
    /// The part as transformations and patterns see it.
    pub fn geometry(&self) -> Geometry {
        match *self {
            PartGeometry::Point(p) => Geometry::Point(p),
            PartGeometry::Axis(origin, dir) => Geometry::Line { origin, dir },
            PartGeometry::Plane(p) => Geometry::Plane(p),
        }
    }
}

impl Resolved {
    /// The element as transformations and patterns see it.
    pub fn geometry(&self) -> Geometry {
        match *self {
            Resolved::Point(p) => Geometry::Point(p),
            Resolved::Line { start, end } => match (end - start).try_normalize() {
                Some(dir) => Geometry::Line { origin: start, dir },
                None => Geometry::Other,
            },
            Resolved::Plane(p) => Geometry::Plane(p),
            Resolved::Frame { .. } => Geometry::Other,
        }
    }
}

/// What a reference stands for in space, as reference elements read it.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Point(DVec3),
    /// A finite straight line (an edge, a reference line, a sketch line).
    Segment(DVec3, DVec3),
    /// A circle or a circular arc from `t0` to `t1` (`t0 < t1`).
    Arc {
        circle: Circle,
        t0: f64,
        t1: f64,
    },
    Plane(Plane),
    /// The axis of a cylindrical or conical face: a point on it and its
    /// direction.
    Axis(DVec3, DVec3),
    /// The centre of a spherical face.
    Sphere(DVec3),
    /// Any other curve (an ellipse, a spline, an intersection curve), or a
    /// chain of curves (a wire feature: a polyline, an intersection): its
    /// pieces in order, each starting where the one before ends (S1b).
    Curve(Vec<kangal_kernel::wireframe::Piece>),
    Other,
}

/// What a reference element reads: the document, the update so far, and the
/// body a face, edge or vertex of a feature's result is looked up in (during
/// the update: the body that holds it, as it is at this point of the update
/// order; outside it: the final body).
pub struct Resolver<'a> {
    pub doc: &'a Document,
    pub built: &'a Build,
    pub body: &'a dyn Fn(FeatureId) -> Option<Arc<Body>>,
}

/// The resolved geometry of feature `id`: an origin plane, or a reference
/// element the update resolved. The one function every command and feature
/// uses to turn a selected reference feature into geometry.
pub fn feature_geometry(
    doc: &Document,
    built: &Build,
    id: FeatureId,
) -> Result<Resolved, &'static str> {
    if let Some(plane) = doc.plane(id) {
        return Ok(Resolved::Plane(plane));
    }
    if let Some(r) = built.resolved(id) {
        return Ok(r);
    }
    match doc.feature(id) {
        Some(f) if f.kind.is_reference_element() => Err("err_upstream"),
        _ => Err("err_ref_missing"),
    }
}

/// The plane of feature `id` (an origin plane or a reference plane).
pub fn plane_feature(doc: &Document, built: &Build, id: FeatureId) -> Result<Plane, &'static str> {
    match feature_geometry(doc, built, id)? {
        Resolved::Plane(p) => Ok(p),
        _ => Err("err_ref_no_plane"),
    }
}

/// Reference element `kind` resolved against the model as the last update
/// left it (a dialog's preview and its OK).
pub fn resolve_now(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
) -> Result<Resolved, &'static str> {
    let body = final_body(built);
    Resolver {
        doc,
        built,
        body: &body,
    }
    .resolve(kind)
}

/// Is `reference` a straight curve (a line or a straight edge), as the model
/// is shown now?
pub fn is_straight(cx: &dyn crate::command::ModelCx, reference: &Reference) -> bool {
    let body = final_body(cx.build());
    let resolver = Resolver {
        doc: cx.doc(),
        built: cx.build(),
        body: &body,
    };
    matches!(
        resolver.item(reference),
        Ok(Item::Segment(..) | Item::Axis(..))
    )
}

/// The one curve of a sketch, which a click on the whole sketch stands for in
/// a curve box: its only line, circle or arc of the profile. Points,
/// construction geometry and the axis do not count; a sketch of no curve or
/// of several curves is refused with the reason.
pub fn sketch_curve(
    doc: &Document,
    sketch: FeatureId,
) -> Result<crate::sketch::ElementId, &'static str> {
    let s = doc.sketch(sketch).ok_or("err_ref_missing")?;
    let curves: Vec<_> = s
        .profile_elements()
        .into_iter()
        .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        .collect();
    match curves.as_slice() {
        [one] => Ok(one.id),
        [] => Err("err_ref_sketch_no_curve"),
        _ => Err("err_ref_sketch_curves"),
    }
}

/// Does the selected `item` suit a reference element's box of `filter`
/// (features.md §16), as the model is shown now?
pub fn accepts(
    cx: &dyn crate::command::ModelCx,
    filter: crate::command::SelFilter,
    item: &crate::command::SelItem,
) -> bool {
    use crate::command::{SelFilter, SelItem};
    match item {
        // A sketch in a curve box stands for its curve (a sketch counts as
        // a curve): the box takes it and the dialog says when the sketch has no
        // single curve.
        SelItem::Feature(id)
            if filter == SelFilter::RefCurve
                && cx.doc().sketch(*id).is_some()
                && cx.active_sketch() != Some(*id) =>
        {
            return true;
        }
        // A feature stands for itself only when it is geometry.
        SelItem::Feature(id) => {
            let geometry = cx.doc().plane(*id).is_some()
                || cx
                    .doc()
                    .feature(*id)
                    .is_some_and(|f| f.kind.is_reference_element() || f.kind.is_geometry_feature());
            if !geometry {
                return false;
            }
        }
        // Elements of a sketch shown in Part Design, not the one edited.
        SelItem::Element { sketch, .. } if cx.active_sketch() == Some(*sketch) => return false,
        SelItem::Element { .. } | SelItem::Sub { .. } | SelItem::Frame(_) => {}
        _ => return false,
    }
    let Some(reference) = crate::transformation::reference_of(item) else {
        return false;
    };
    let body = final_body(cx.build());
    let resolver = Resolver {
        doc: cx.doc(),
        built: cx.build(),
        body: &body,
    };
    if filter == SelFilter::RefSurface {
        return match resolver.curved_face(&reference) {
            Ok(Some(face)) => matches!(
                face.surface,
                Surface::Cylinder(_) | Surface::Cone(_) | Surface::Sphere(_) | Surface::Torus(_)
            ),
            Ok(None) => matches!(resolver.item(&reference), Ok(Item::Plane(_))),
            Err(_) => false,
        };
    }
    if filter == SelFilter::AnySurface {
        return match resolver.curved_face(&reference) {
            Ok(face) => face.is_some() || resolver.plane(&reference).is_ok(),
            Err(_) => false,
        };
    }
    let Ok(got) = resolver.item(&reference) else {
        return false;
    };
    match filter {
        SelFilter::RefPoint => matches!(got, Item::Point(_)),
        SelFilter::RefCurve => match got {
            Item::Segment(..) | Item::Arc { .. } => true,
            Item::Curve(chain) => chained(&chain),
            _ => false,
        },
        SelFilter::RefCenter => match got {
            Item::Arc { .. } | Item::Axis(..) | Item::Sphere(_) => true,
            Item::Curve(chain) => curve_item::ellipse_center(&chain).is_some(),
            _ => false,
        },
        SelFilter::RefTouched => matches!(got, Item::Arc { .. } | Item::Point(_)),
        SelFilter::RefLine => matches!(got, Item::Segment(..) | Item::Axis(..)),
        SelFilter::RefAxis => {
            matches!(got, Item::Point(_) | Item::Segment(..) | Item::Axis(..))
        }
        _ => false,
    }
}
