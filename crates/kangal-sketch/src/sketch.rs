// SPDX-License-Identifier: AGPL-3.0-or-later
//! 2D sketch data. Coordinates are in the frame of the sketch support plane.

use crate::naming::FaceName;
use crate::refs::Positioning;
use crate::refs::{FeatureId, Reference};
pub use crate::sketch_pattern::{CurveStep, PatternAlong, PatternCopy, PatternLayout};
use glam::DVec2;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Serialize};

pub use kangal_kernel::profile::Curve2 as SketchEntity;

/// Identifies an element within its sketch. Never reused, stored in the file;
/// topological names and (later) constraints refer to elements by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ElementId(pub u32);

/// What an element is for (construction element, standard element or axis).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementRole {
    /// Part of the profile that features use (solid line).
    #[default]
    Standard,
    /// Helper geometry: constrained and snapped to like any other, but not part
    /// of the profile and hidden outside the Sketcher (dashed).
    Construction,
    /// The sketch's axis (a line, at most one per sketch): not part of the
    /// profile; revolutions use it (dash-dot).
    Axis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: ElementId,
    pub curve: SketchEntity,
    #[serde(default)]
    pub role: ElementRole,
    /// An infinite line (docs/design/sketch-infinite-line.md): a line that
    /// has no ends. Its two points lie [`INFINITE_HALF`] either side of where
    /// it was made, so picks, intersections and drawing see it as unbounded
    /// within any part; the solver keeps them on that spacing, so only the
    /// line's place and direction are free. It is never part of a profile and
    /// offers no end points. Only a line can be infinite.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub infinite: bool,
}

/// How far an infinite line's two stored points lie either side of the
/// point it was made through, mm (100 m: beyond any part).
pub const INFINITE_HALF: f64 = 1.0e5;

/// The line through `p` along `dir` that an infinite line stores: its two
/// points [`INFINITE_HALF`] either side of `p`. `None` without a direction.
pub fn infinite_line(p: DVec2, dir: DVec2) -> Option<SketchEntity> {
    let d = dir.try_normalize()? * INFINITE_HALF;
    Some(SketchEntity::Line { a: p - d, b: p + d })
}

impl Element {
    /// The element's points with the reference each stands for: a line's
    /// ends, a circle's centre, an arc's ends and centre, a point itself, a
    /// spline's interpolation points.
    /// An infinite line has none.
    pub fn points(&self) -> Vec<(Ref, DVec2)> {
        let id = self.id;
        if self.infinite {
            return Vec::new();
        }
        match self.curve {
            SketchEntity::Line { a, b } => vec![(Ref::start(id), a), (Ref::end(id), b)],
            SketchEntity::Circle { center, .. } => vec![(Ref::center(id), center)],
            SketchEntity::Arc { center, start, end } => vec![
                (Ref::start(id), start),
                (Ref::end(id), end),
                (Ref::center(id), center),
            ],
            SketchEntity::Point { p } => vec![(Ref::start(id), p)],
            SketchEntity::Spline {
                ref points,
                closed,
                ref shape,
                ..
            } => {
                let mut out = crate::spline::point_refs(id, points, closed);
                out.extend(crate::spline::handle_refs(id, shape));
                out
            }
            SketchEntity::Ellipse { center, arc, .. } => match arc {
                Some([s, e]) => vec![
                    (Ref::start(id), s),
                    (Ref::end(id), e),
                    (Ref::center(id), center),
                ],
                None => vec![(Ref::center(id), center)],
            },
        }
    }
}

/// What a sketch lies on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Support {
    /// A plane feature.
    Plane(FeatureId),
    /// A planar face of a feature's result, by topological name. The sketch
    /// follows the face when upstream edits move it.
    Face(FaceName),
    /// A plane of an axis system (features.md §18).
    Frame {
        system: FeatureId,
        part: crate::refs::FramePart,
    },
    /// The plane tangent to a face (curved or not) at the point of it nearest
    /// `at`, its normal out of the material, its origin at that point: a hole's
    /// positioning sketch on a curved face. `at` is where the face was clicked;
    /// the plane follows the face when upstream edits move or bend it.
    TangentAt { face: FaceName, at: [f64; 3] },
}

/// Supports compare by value; a support's point is never NaN.
impl Eq for Support {}

impl Support {
    /// The feature the sketch depends on.
    pub fn feature(&self) -> FeatureId {
        match self {
            Support::Plane(id) => *id,
            Support::Face(face) | Support::TangentAt { face, .. } => face.feature,
            Support::Frame { system, .. } => *system,
        }
    }

    /// The face the support lies on or touches, if any.
    pub fn face(&self) -> Option<FaceName> {
        match self {
            Support::Face(face) | Support::TangentAt { face, .. } => Some(*face),
            Support::Plane(_) | Support::Frame { .. } => None,
        }
    }

    /// What a selection box shows for the support.
    pub fn pick(self) -> crate::picking::Pick {
        use crate::picking::Pick;
        match self {
            Support::Plane(id) => Pick::Feature(id),
            Support::Face(face) | Support::TangentAt { face, .. } => Pick::Face(face),
            Support::Frame { system, part } => Pick::Frame(crate::refs::FrameRef::of(system, part)),
        }
    }

    /// The support a selection box's contents stand for.
    pub fn from_pick(pick: crate::picking::Pick) -> Option<Support> {
        use crate::picking::Pick;
        match pick {
            Pick::Feature(id) => Some(Support::Plane(id)),
            Pick::Face(face) => Some(Support::Face(face)),
            Pick::Frame(frame) => Support::of_frame(frame),
            _ => None,
        }
    }

    /// The support a selected plane, planar face or plane of an axis
    /// system stands for.
    pub fn of_item(item: &crate::picking::SelItem) -> Option<Support> {
        use crate::picking::SelItem;
        match item {
            SelItem::Feature(id) => Some(Support::Plane(*id)),
            SelItem::Sub {
                name: crate::naming::SubName::Face(face),
                ..
            } => Some(Support::Face(*face)),
            SelItem::Frame(frame) => Support::of_frame(*frame),
            _ => None,
        }
    }

    /// The support a selected plane of an axis system stands for.
    pub fn of_frame(frame: crate::refs::FrameRef) -> Option<Support> {
        match frame.system {
            Some(system) if frame.part.is_plane() => Some(Support::Frame {
                system,
                part: frame.part,
            }),
            _ => None,
        }
    }
}

/// Identifies a constraint within its sketch; never reused. The solver reports
/// redundant and conflicting constraints by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ConstraintId(pub u32);

/// Sketch geometry a constraint can refer to: an element, or the sketch's own
/// origin and axes (fixed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Geom {
    Element(ElementId),
    Origin,
    HAxis,
    VAxis,
}

/// Which part of the geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    /// A line's, an arc's or a spline's start point (the origin itself for
    /// `Geom::Origin`, the point itself for a point element).
    Start,
    End,
    /// A circle's or an arc's centre.
    Center,
    /// The curve itself: a line, an axis, a circle, an arc or a spline.
    Curve,
    /// A spline's interpolation point by index, other than its first and (open
    /// spline) last, which are `Start` and `End`.
    Through(u32),
    /// The tip of a spline's handle at the point with this index in its points:
    /// the curve leaves the point towards it.
    Handle(u32),
    /// The side of a circle or arc away from what a distance is measured to;
    /// `Curve` is the side towards it (`Distance` only).
    FarSide,
}

/// A point or curve of the sketch, as constraints see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ref {
    pub geom: Geom,
    pub part: Part,
}

impl Ref {
    pub fn curve(id: ElementId) -> Ref {
        Ref {
            geom: Geom::Element(id),
            part: Part::Curve,
        }
    }

    pub fn start(id: ElementId) -> Ref {
        Ref {
            geom: Geom::Element(id),
            part: Part::Start,
        }
    }

    pub fn end(id: ElementId) -> Ref {
        Ref {
            geom: Geom::Element(id),
            part: Part::End,
        }
    }

    pub fn center(id: ElementId) -> Ref {
        Ref {
            geom: Geom::Element(id),
            part: Part::Center,
        }
    }

    pub const ORIGIN: Ref = Ref {
        geom: Geom::Origin,
        part: Part::Start,
    };
    pub const H_AXIS: Ref = Ref {
        geom: Geom::HAxis,
        part: Part::Curve,
    };
    pub const V_AXIS: Ref = Ref {
        geom: Geom::VAxis,
        part: Part::Curve,
    };

    pub fn element(&self) -> Option<ElementId> {
        match self.geom {
            Geom::Element(id) => Some(id),
            _ => None,
        }
    }
}

/// The direction a directed distance is measured along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Measure {
    Horizontal,
    Vertical,
}

/// How the copy of one link of an offset meets the copy of the next link
/// (`ConstraintKind::Offset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffsetJoint {
    /// It does not: the copy ends square to its source (the normal through
    /// the source's end), like an open chain's free ends.
    Open,
    /// The sources meet without a kink: the copies meet on the common normal.
    Smooth,
    /// The sources meet in a corner: the copies meet where their carriers
    /// cross.
    Corner,
}

/// One element of an offset: a source, its copy and how the chain goes on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffsetLink {
    /// The source curve (a line, circle or arc).
    pub source: Ref,
    /// The copy, the same kind of curve.
    pub copy: Ref,
    /// The chain travels the source (and its copy) from its end to its start.
    pub reversed: bool,
    /// Line: +1 the copy is left of the source's own direction, -1 right.
    /// Circle or arc: +1 outside (larger radius), -1 inside.
    pub side: i8,
    /// How the copy meets the copy of the next link (the first after the last
    /// when the chain is closed).
    pub next: OffsetJoint,
}

/// A geometric or dimensional constraint (docs/design/solver.md §4). Fields
/// named `side`, `reversed` or `ccw` record which of two solutions the
/// constraint was created on, so the sketch never flips to the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ConstraintKind {
    /// Two points coincide, or a point lies on a line or circle.
    Coincident {
        a: Ref,
        b: Ref,
    },
    Horizontal {
        line: Ref,
    },
    Vertical {
        line: Ref,
    },
    /// Same direction, or opposite when `reversed`.
    Parallel {
        a: Ref,
        b: Ref,
        reversed: bool,
    },
    /// `b` turned +90° from `a` when `ccw`, −90° otherwise.
    Perpendicular {
        a: Ref,
        b: Ref,
        ccw: bool,
    },
    /// Line–circle: the circle on the `side` (+1 left, −1 right) of the line.
    /// Circle–circle: `side` +1 outside each other, −1 `b` inside `a`, −2 `a`
    /// inside `b`.
    Tangent {
        a: Ref,
        b: Ref,
        side: i8,
    },
    Concentric {
        a: Ref,
        b: Ref,
    },
    /// Equal lengths (lines) or radii (circles).
    Equal {
        a: Ref,
        b: Ref,
    },
    /// `point` at the middle of `line`.
    Midpoint {
        point: Ref,
        line: Ref,
    },
    /// `a` and `b` mirror images across `axis`: two points (`ccw` records
    /// which way the segment a → b turns from the axis), or two whole curves
    /// of the same kind (`Part::Curve`).
    Symmetric {
        a: Ref,
        b: Ref,
        axis: Ref,
        ccw: bool,
    },
    /// `point` as far from `a` as from `b`: two points, or two lines, where
    /// `side` says whether the signed distances agree (+1) or not (-1).
    Equidistant {
        point: Ref,
        a: Ref,
        b: Ref,
        side: i8,
    },
    /// `point` at a focus of `ellipse`: the first one lies towards the end
    /// of the longer semi-axis, the `second` opposite.
    Focus {
        point: Ref,
        ellipse: Ref,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        second: bool,
    },
    /// The spline runs on from curve `other` where its `end` meets an end of
    /// that curve: in its direction and with its curvature.
    SameCurvature {
        end: Ref,
        other: Ref,
    },
    /// The geometry stays where it was when fixed: the values of its unknowns
    /// (point 2, line 4, circle 3) in solver order.
    Fix {
        geom: Ref,
        values: Vec<f64>,
    },
    /// Dimension: between two points, a point and a line (on `side`), or two
    /// parallel lines.
    Distance {
        a: Ref,
        b: Ref,
        value: f64,
        side: i8,
    },
    /// Dimension: the distance between two points measured along the sketch
    /// H or V direction (the measure direction). `side` is the sign of
    /// `a - b` along that direction when the dimension was made (+1 or -1),
    /// so the points keep their order; a value of 0 means aligned.
    DirectedDistance {
        a: Ref,
        b: Ref,
        value: f64,
        side: i8,
        dir: Measure,
    },
    Length {
        line: Ref,
        value: f64,
    },
    /// Dimension: signed angle from `a` to `b`, radians.
    Angle {
        a: Ref,
        b: Ref,
        value: f64,
    },
    Radius {
        circle: Ref,
        value: f64,
    },
    Diameter {
        circle: Ref,
        value: f64,
    },
    /// Dimension: the first semi-axis of an ellipse (the semimajor
    /// axis).
    SemiMajor {
        ellipse: Ref,
        value: f64,
    },
    /// Dimension: the second semi-axis of an ellipse (the semiminor
    /// axis).
    SemiMinor {
        ellipse: Ref,
        value: f64,
    },
    /// Dimension: every copy of an offset chain stays at `value` from its
    /// source, one value for the whole chain (Offset tool). A line copy is
    /// parallel at that distance, an arc or circle copy concentric with its
    /// radius `value` larger or smaller; the copies' ends are where the
    /// offset puts them (`OffsetJoint`).
    Offset {
        links: Vec<OffsetLink>,
        value: f64,
    },
    /// Fix Together (docs/design/sketch-fix-together.md):
    /// the elements keep their shapes and their places relative to one
    /// another, as a rigid set that may still move and turn as a whole.
    /// `values` holds each element's unknowns (as a Fix stores them) when
    /// the set was made: the shape it keeps.
    FixTogether {
        elements: Vec<Ref>,
        values: Vec<Vec<f64>>,
    },
    /// Dimension: the angle an arc spans, from its start counter-clockwise
    /// to its end, radians (the angle on one arc). The arc
    /// length is a `Length` on the arc's curve.
    ArcAngle {
        arc: Ref,
        value: f64,
    },
    /// Dimension: the length of lines, arcs and open splines that run from
    /// end to end, all together (a belt, a wire, a sheet blank). Each
    /// element by its curve.
    ChainLength {
        elements: Vec<Ref>,
        value: f64,
    },
    /// The copies follow the original in a regular layout
    /// (`crate::sketch_pattern`). Around a centre it is a dimension: the
    /// angle from one copy to the next.
    Pattern {
        source: Vec<Ref>,
        copies: Vec<PatternCopy>,
        layout: PatternLayout,
    },
}

impl ConstraintKind {
    /// Every geometry reference of the constraint.
    pub fn refs(&self) -> Vec<Ref> {
        use ConstraintKind::*;
        match self {
            Coincident { a, b }
            | Parallel { a, b, .. }
            | Perpendicular { a, b, .. }
            | Tangent { a, b, .. }
            | Concentric { a, b }
            | Equal { a, b }
            | Distance { a, b, .. }
            | DirectedDistance { a, b, .. }
            | Angle { a, b, .. } => vec![*a, *b],
            Horizontal { line } | Vertical { line } | Length { line, .. } => vec![*line],
            ArcAngle { arc, .. } => vec![*arc],
            Midpoint { point, line } => vec![*point, *line],
            Symmetric { a, b, axis, .. } => vec![*a, *b, *axis],
            Equidistant { point, a, b, .. } => vec![*point, *a, *b],
            Focus { point, ellipse, .. } => vec![*point, *ellipse],
            SameCurvature { end, other } => vec![*end, *other],
            Fix { geom, .. } => vec![*geom],
            Radius { circle, .. } | Diameter { circle, .. } => vec![*circle],
            SemiMajor { ellipse, .. } | SemiMinor { ellipse, .. } => vec![*ellipse],
            Offset { links, .. } => links.iter().flat_map(|l| [l.source, l.copy]).collect(),
            FixTogether { elements, .. } | ChainLength { elements, .. } => elements.clone(),
            Pattern {
                source,
                copies,
                layout,
            } => source
                .iter()
                .chain(copies.iter().flat_map(|c| &c.elements))
                .copied()
                .chain(layout.refs())
                .collect(),
        }
    }

    /// Does the constraint carry a value the user can edit (a dimension)?
    pub fn value(&self) -> Option<f64> {
        use ConstraintKind::*;
        match self {
            Distance { value, .. }
            | DirectedDistance { value, .. }
            | Length { value, .. }
            | Angle { value, .. }
            | Radius { value, .. }
            | Diameter { value, .. }
            | SemiMajor { value, .. }
            | SemiMinor { value, .. }
            | ArcAngle { value, .. }
            | ChainLength { value, .. }
            | Offset { value, .. }
            | Pattern {
                layout: PatternLayout::Circle { value, .. },
                ..
            } => Some(*value),
            _ => None,
        }
    }

    /// Writes a dimension's value. An angle's value is never negative (as angle
    /// dimensions are shown): the sense it is measured in is the order of `a`
    /// and `b`, so a negative `v` (a measure taken the other way round) swaps
    /// them and keeps `-v`. The geometry it asks for is the same either way.
    pub fn set_value(&mut self, v: f64) {
        use ConstraintKind::*;
        match self {
            Angle { a, b, value } => {
                if v < 0.0 {
                    std::mem::swap(a, b);
                    *value = -v;
                } else {
                    *value = v;
                }
            }
            Distance { value, .. }
            | DirectedDistance { value, .. }
            | Length { value, .. }
            | Radius { value, .. }
            | Diameter { value, .. }
            | SemiMajor { value, .. }
            | SemiMinor { value, .. }
            | ArcAngle { value, .. }
            | ChainLength { value, .. }
            | Offset { value, .. }
            | Pattern {
                layout: PatternLayout::Circle { value, .. },
                ..
            } => *value = v,
            _ => {}
        }
    }

    /// Brings an angle stored with a negative value (built by
    /// code that measured it the other way round) to the one
    /// convention: the same angle, `a` and `b` swapped, the value positive.
    /// Anything else is left as it is.
    pub fn normalize(&mut self) {
        if let ConstraintKind::Angle { value, .. } = *self {
            if value < 0.0 {
                self.set_value(value);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: ConstraintId,
    pub kind: ConstraintKind,
    /// Where the user put a dimension's value, relative to the geometry it
    /// measures (`crate::sketch_label`), so it moves with it;
    /// `None` lets the view choose. [`Constraint::label_point`] gives it in
    /// sketch coordinates.
    #[serde(default)]
    pub label: Option<crate::sketch_label::Label>,
    /// Driving, or a reference (driven) dimension that only shows the
    /// geometry's value, in brackets. Absent: driving.
    #[serde(default, skip_serializing_if = "ConstraintMode::is_driving")]
    pub mode: ConstraintMode,
    /// Deactivated: kept in the sketch but not solved (Deactivate).
    /// Absent: active.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deactivated: bool,
    /// The number in the constraint's name (`Radius.13`), from one counter
    /// shared by every constraint of the part. 0
    /// (absent) until the document numbers it; a constraint outside a document
    /// is named by its id.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub number: u32,
    /// How far a dimension may be off its value when the part is made; the
    /// geometry is always at the value. Absent: none given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
    /// Unknown fields, kept for writing back.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// The limits of a dimension as deviations from its value: mm, or radians for
/// an angle (`+0.1 / -0.05` is `upper` 0.1, `lower` -0.05).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tolerance {
    pub upper: f64,
    pub lower: f64,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Whether a constraint drives the geometry or only reports it (Constraint
/// Definition: Reference).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConstraintMode {
    /// The constraint is solved: the geometry follows it.
    #[default]
    Driving,
    /// A dimension that follows the geometry: its value is measured after
    /// every solve and shown in brackets.
    Reference,
}

impl ConstraintMode {
    pub fn is_driving(&self) -> bool {
        *self == ConstraintMode::Driving
    }
}

impl Constraint {
    /// A new active, driving constraint, not numbered yet.
    pub fn new(id: ConstraintId, kind: ConstraintKind) -> Self {
        Constraint {
            id,
            kind,
            label: None,
            mode: ConstraintMode::Driving,
            deactivated: false,
            number: 0,
            tolerance: None,
            extra: Default::default(),
        }
    }

    /// Is the constraint one of the solved equations: active and driving?
    pub fn drives(&self) -> bool {
        !self.deactivated && self.mode.is_driving()
    }

    /// Is it a reference (driven) dimension?
    pub fn is_reference(&self) -> bool {
        self.mode == ConstraintMode::Reference
    }

    /// The number in its name: the part-wide number, or its id when it has
    /// none (a sketch outside a document).
    pub fn name_number(&self) -> u32 {
        if self.number == 0 {
            self.id.0
        } else {
            self.number
        }
    }

    /// `Radius.13`, as the tree names the constraint.
    pub fn name(&self) -> String {
        format!(
            "{}.{}",
            crate::constrain::constraint_kind_name(&self.kind),
            self.name_number()
        )
    }
}

/// How a linked element follows the 3D geometry it was made from
/// (docs/design/sketch-projection.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinkKind {
    /// Project 3D Elements: the source projected along the sketch
    /// plane's normal.
    Projection,
    /// Intersect 3D Elements: where the source meets the sketch
    /// plane.
    Intersection,
    /// Project 3D Silhouette Edges: the outlines of a curved face seen
    /// square to the sketch plane.
    Silhouette,
}

/// A sketch element made from 3D geometry and kept associative to it: the
/// update recomputes its curve from `source`; the solver treats it as fixed.
/// Isolating it removes the link and leaves ordinary geometry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// The element of this sketch the link drives.
    pub element: ElementId,
    pub kind: LinkKind,
    /// The 3D element: an edge, vertex or face by topological name, or a
    /// reference point, line or plane (or an origin plane) by id.
    pub source: Reference,
}

impl Support {
    /// The frame a sketch on this support has on `plane`, the plane it stands
    /// for (docs/design/sketch-frame.md). On a plane or
    /// a reference plane H and V are the plane's own axes, as its definition
    /// builds them, so they follow its parameters continuously; on a planar
    /// face, and with `face_framed` (a reference plane whose axes come from
    /// one, which say nothing about its definition), [`made_axes`]. The origin
    /// is the projection of the part origin. A plane of an axis system keeps
    /// that system's frame.
    pub fn sketch_frame(&self, plane: Plane, face_framed: bool) -> Plane {
        match self {
            // A tangent plane keeps its origin at the point it touches the face; H
            // and V as on a face.
            Support::TangentAt { .. } => Plane {
                origin: plane.origin,
                ..made_axes(&plane)
            },
            Support::Face(_) => made_axes(&plane),
            Support::Plane(_) if face_framed => made_axes(&plane),
            Support::Plane(_) => Plane {
                origin: projected_origin(&plane),
                ..plane
            },
            Support::Frame { .. } => plane,
        }
    }
}

/// The foot of the perpendicular from the part origin onto `plane`.
fn projected_origin(plane: &Plane) -> glam::DVec3 {
    match plane.normal().try_normalize() {
        Some(n) => n * plane.origin.dot(n),
        None => plane.origin,
    }
}

/// The frame on a planar face whose making says nothing (measured; a face of a pad gets its own, see
/// `build::made_face_frame`): the origin at the projection of the part
/// origin; on a face facing up or down (the normal within 45 degrees of z)
/// H is x projected onto it, else H is level, z x normal (a side face then
/// has V = +z: the -y face gets H +x, V +z); V = normal x H.
pub fn made_axes(plane: &Plane) -> Plane {
    let Some(n) = plane.normal().try_normalize() else {
        return *plane;
    };
    let h = if n.z.abs() >= std::f64::consts::FRAC_1_SQRT_2 {
        glam::DVec3::X - n * n.x
    } else {
        glam::DVec3::Z.cross(n)
    };
    let Some(h) = h.try_normalize() else {
        return *plane;
    };
    Plane {
        origin: n * plane.origin.dot(n),
        x: h,
        y: n.cross(h),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub support: Support,
    /// Where a positioned sketch puts its origin and axes; absent for a
    /// sliding one, which takes the implicit positioning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positioning: Option<Box<Positioning>>,
    pub elements: Vec<Element>,
    /// The id the next element will get.
    pub next_element: u32,
    pub constraints: Vec<Constraint>,
    /// The id the next constraint will get.
    pub next_constraint: u32,
    /// The elements made by Project / Intersect 3D Elements and by snapping
    /// to the solid, with what they follow. Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// Unknown fields, kept for writing back.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Sketch {
    pub fn new(support: Support) -> Self {
        Sketch {
            support,
            positioning: None,
            elements: Vec::new(),
            next_element: 1,
            constraints: Vec::new(),
            next_constraint: 1,
            links: Vec::new(),
            extra: Default::default(),
        }
    }

    /// The link that drives element `id`, if it is a projected or
    /// intersected element.
    pub fn link(&self, id: ElementId) -> Option<&Link> {
        self.links.iter().find(|l| l.element == id)
    }

    /// Is element `id` driven by 3D geometry (fixed, not draggable)?
    pub fn is_linked(&self, id: ElementId) -> bool {
        self.link(id).is_some()
    }

    /// The element already made from `source` by a link of `kind`, if any.
    pub fn linked_to(&self, kind: LinkKind, source: &Reference) -> Option<ElementId> {
        self.links
            .iter()
            .find(|l| l.kind == kind && l.source == *source)
            .map(|l| l.element)
    }

    /// Adds an element driven by `source`, with the given role.
    pub fn add_linked(
        &mut self,
        curve: SketchEntity,
        role: ElementRole,
        kind: LinkKind,
        source: Reference,
    ) -> ElementId {
        let id = self.add(curve);
        if let Some(e) = self.elements.iter_mut().find(|e| e.id == id) {
            e.role = role;
        }
        self.links.push(Link {
            element: id,
            kind,
            source,
        });
        id
    }

    /// Isolate: element `id` stops following its 3D source and
    /// becomes ordinary geometry where it stands. Returns whether it was
    /// linked.
    pub fn isolate(&mut self, id: ElementId) -> bool {
        let before = self.links.len();
        self.links.retain(|l| l.element != id);
        self.links.len() != before
    }

    pub fn constrain(&mut self, mut kind: ConstraintKind) -> ConstraintId {
        kind.normalize();
        if let ConstraintKind::SameCurvature { end, other } = &kind {
            crate::spline::hold_end(self, end, other);
        }
        let id = ConstraintId(self.next_constraint);
        self.next_constraint += 1;
        self.constraints.push(Constraint::new(id, kind));
        id
    }

    /// Adds a constraint whose value is shown at `label` (sketch
    /// coordinates; kept relative to its geometry).
    pub fn constrain_at(&mut self, kind: ConstraintKind, label: DVec2) -> ConstraintId {
        let id = self.constrain(kind);
        self.place_label(id, label);
        id
    }

    pub fn constraint(&self, id: ConstraintId) -> Option<&Constraint> {
        self.constraints.iter().find(|c| c.id == id)
    }

    /// Removes the constraint; returns whether it existed.
    pub fn unconstrain(&mut self, id: ConstraintId) -> bool {
        let before = self.constraints.len();
        self.constraints.retain(|c| c.id != id);
        self.constraints.len() != before
    }

    /// The constraints that refer to `element`.
    pub fn constraints_of(&self, element: ElementId) -> Vec<ConstraintId> {
        self.constraints
            .iter()
            .filter(|c| c.kind.refs().iter().any(|r| r.element() == Some(element)))
            .map(|c| c.id)
            .collect()
    }

    pub fn add(&mut self, curve: SketchEntity) -> ElementId {
        let id = ElementId(self.next_element);
        self.next_element += 1;
        self.elements.push(Element {
            id,
            curve,
            role: ElementRole::Standard,
            infinite: false,
        });
        id
    }

    /// Adds an infinite line through `p` along `dir`; `None` without a
    /// direction.
    pub fn add_infinite(&mut self, p: DVec2, dir: DVec2) -> Option<ElementId> {
        let id = self.add(infinite_line(p, dir)?);
        self.set_infinite(id);
        Some(id)
    }

    /// Makes line `id` infinite: its points are put [`INFINITE_HALF`]
    /// either side of its middle. Constraints on its ends go, as it has
    /// none. Returns whether it changed.
    pub fn set_infinite(&mut self, id: ElementId) -> bool {
        let Some(e) = self.elements.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        let SketchEntity::Line { a, b } = e.curve else {
            return false;
        };
        if e.infinite {
            return false;
        }
        let Some(line) = infinite_line((a + b) / 2.0, b - a) else {
            return false;
        };
        e.curve = line;
        e.infinite = true;
        self.constraints.retain(|c| {
            !c.kind
                .refs()
                .iter()
                .any(|r| r.element() == Some(id) && matches!(r.part, Part::Start | Part::End))
        });
        true
    }

    /// Is element `id` an infinite line?
    pub fn is_infinite(&self, id: ElementId) -> bool {
        self.element(id).is_some_and(|e| e.infinite)
    }

    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    /// The elements that make up the profile (standard ones), in order.
    pub fn profile_elements(&self) -> Vec<&Element> {
        self.elements
            .iter()
            .filter(|e| e.role == ElementRole::Standard && !e.infinite)
            .collect()
    }

    /// Gives an element a role. Only a line can be the axis, and a sketch has
    /// one axis: making a line the axis turns the previous one into
    /// construction geometry. Returns whether the role changed.
    pub fn set_role(&mut self, id: ElementId, role: ElementRole) -> bool {
        let Some(element) = self.element(id) else {
            return false;
        };
        if element.role == role {
            return false;
        }
        if role == ElementRole::Axis && !matches!(element.curve, SketchEntity::Line { .. }) {
            return false;
        }
        for e in &mut self.elements {
            if e.id == id {
                e.role = role;
            } else if role == ElementRole::Axis && e.role == ElementRole::Axis {
                e.role = ElementRole::Construction;
            }
        }
        true
    }

    /// Removes the element and the constraints that refer to it; returns
    /// whether it existed.
    pub fn remove(&mut self, id: ElementId) -> bool {
        let before = self.elements.len();
        self.elements.retain(|e| e.id != id);
        self.links.retain(|l| l.element != id);
        self.constraints.retain_mut(|c| {
            if !c.kind.refs().iter().any(|r| r.element() == Some(id)) {
                return true;
            }
            // A pattern goes on without the element.
            match crate::sketch_pattern::without(&c.kind, id) {
                Some(kind) => {
                    c.kind = kind;
                    true
                }
                None => false,
            }
        });
        self.elements.len() != before
    }

    pub fn curves(&self) -> Vec<SketchEntity> {
        self.elements.iter().map(|e| e.curve.clone()).collect()
    }

    /// Where the point `r` stands: an end, a centre, a point element, the
    /// origin. `None` for curves and axes.
    /// The semi-axis a SemiMajor / SemiMinor dimension measures: from the
    /// ellipse's centre to the end of that semi-axis.
    pub fn semi_axis(&self, kind: &ConstraintKind) -> Option<(DVec2, DVec2)> {
        let (r, major) = match kind {
            ConstraintKind::SemiMajor { ellipse, .. } => (ellipse, true),
            ConstraintKind::SemiMinor { ellipse, .. } => (ellipse, false),
            _ => return None,
        };
        let f = self.element(r.element()?)?.curve.ellipse_frame()?;
        let end = if major {
            f.center + f.u * f.a
        } else {
            f.center + f.v() * f.b
        };
        Some((f.center, end))
    }

    pub fn point(&self, r: &Ref) -> Option<DVec2> {
        let Geom::Element(id) = r.geom else {
            return (r.geom == Geom::Origin).then_some(DVec2::ZERO);
        };
        Some(match (&self.element(id)?.curve, r.part) {
            (SketchEntity::Line { a, .. }, Part::Start) => *a,
            (SketchEntity::Line { b, .. }, Part::End) => *b,
            (SketchEntity::Circle { center, .. }, Part::Center) => *center,
            (SketchEntity::Arc { start, .. }, Part::Start) => *start,
            (SketchEntity::Arc { end, .. }, Part::End) => *end,
            (SketchEntity::Arc { center, .. }, Part::Center) => *center,
            (SketchEntity::Point { p }, _) => *p,
            (SketchEntity::Spline { shape, .. }, Part::Handle(k)) => shape.handle(k as usize)?.tip,
            (SketchEntity::Spline { points, closed, .. }, part) => {
                points[crate::spline::point_index(part, points.len(), *closed)?]
            }
            (SketchEntity::Ellipse { center, .. }, Part::Center) => *center,
            (SketchEntity::Ellipse { arc: Some(a), .. }, Part::Start) => a[0],
            (SketchEntity::Ellipse { arc: Some(a), .. }, Part::End) => a[1],
            _ => return None,
        })
    }

    /// Points the cursor snaps to: line and arc ends, circle and arc centres,
    /// points and the origin.
    pub fn snap_points(&self) -> Vec<DVec2> {
        self.snap_targets().into_iter().map(|(_, p)| p).collect()
    }

    /// The points the cursor snaps to, with the reference each stands for, so
    /// tools can add a coincidence with what they snapped to.
    pub fn snap_targets(&self) -> Vec<(Ref, DVec2)> {
        let mut pts = vec![(Ref::ORIGIN, DVec2::ZERO)];
        for e in &self.elements {
            pts.extend(e.points());
        }
        pts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_never_reused() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let line = SketchEntity::Line {
            a: DVec2::ZERO,
            b: DVec2::X,
        };
        let a = s.add(line.clone());
        let b = s.add(line.clone());
        assert!(s.remove(a));
        assert!(!s.remove(a));
        let c = s.add(line.clone());
        assert_ne!(c, a);
        assert_ne!(c, b);
        assert_eq!(s.elements.len(), 2);
        assert!(s.element(b).is_some() && s.element(a).is_none());
    }
}
