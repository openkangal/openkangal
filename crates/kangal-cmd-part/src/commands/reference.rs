// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Point, Line, Plane and Axis System Definition dialogs
//! (docs/design/features.md §16, §18); Insert Geometrical Set is in
//! `geometrical_set.rs`.
//!
//! One dialog type for the three reference elements. Its first row is the
//! element's type (the Point / Line / Plane type list); only the boxes
//! and values of that type follow. The boxes take what was selected before
//! the tool started when that gives the type unambiguously (two points
//! selected, then Line: Point-Point), and what is clicked afterwards. An
//! empty box is never an error: the note says what is still missing and OK
//! is refused with a reason. The preview is the element itself, drawn
//! through the model.

mod boxes;
mod grips;

use super::axis_system;
use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::grip::Grip;
use crate::i18n::{tr, Lang};
use crate::reference::part_extent;
use crate::reference::{self, CurveMeasure, LineDef, LineLength, PlaneDef, PointDef, Resolved};
use boxes::{boxes, BoxDef};
use glam::DVec3;
use kangal_kernel::geom::Mesh;

/// The note row: what is missing, or why the values make no element.
const NOTE: &str = "f_ref_state";

/// Point type Tangent on curve: its index in the point type list.
const TANGENT_ON_CURVE: usize = 5;

/// The reference a pick in box `b` stores. A sketch in a curve box stands for
/// its one curve (a sketch is taken as a curve); a sketch of no curve or of
/// several is refused with the reason. A box that takes a whole sketch
/// (Through planar curve) keeps the sketch.
fn box_reference(cx: &Cx, b: &BoxDef, item: &SelItem) -> Result<Reference, &'static str> {
    let filter = b.filter;
    if let SelItem::Feature(sketch) = item {
        if filter == SelFilter::RefCurve && !b.whole_sketch && cx.doc.sketch(*sketch).is_some() {
            let element = reference::sketch_curve(&cx.doc, *sketch)?;
            let curve = SelItem::Element {
                sketch: *sketch,
                id: element,
            };
            if !cx.accepts(filter, &curve) {
                return Err("err_ref_not_curve");
            }
            return Ok(Reference::Element {
                sketch: *sketch,
                element,
            });
        }
    }
    crate::transformation::reference_of(item).ok_or("err_ref_missing")
}

/// Which reference element the dialog defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Point,
    Line,
    Plane,
    AxisSystem,
}

/// The options of the type rows, in the order of the definitions.
pub const POINT_TYPES: &[&str] = &[
    "pt_type_coordinates",
    "pt_type_on_curve",
    "pt_type_on_plane",
    "pt_type_center",
    "pt_type_between",
    "pt_type_tangent_on_curve",
    "pt_type_on_surface",
    "pt_type_middle",
    "pt_type_middle_body",
    "pt_type_nearest",
];
pub const LINE_TYPES: &[&str] = &[
    "ln_type_point_point",
    "ln_type_point_direction",
    "ln_type_normal",
    "ln_type_angle_curve",
    "ln_type_tangent",
    "ln_type_bisecting",
    "ln_type_bitangent",
];
pub const PLANE_TYPES: &[&str] = &[
    "pl_type_offset",
    "pl_type_parallel_point",
    "pl_type_angle",
    "pl_type_three_points",
    "pl_type_two_lines",
    "pl_type_point_line",
    "pl_type_tangent",
    "pl_type_normal_curve",
    "pl_type_equation",
    "pl_type_mean",
    "pl_type_through_curve",
    "pl_type_between",
];
/// The options of a line's Length type row, in `LineLength` order.
pub const LINE_LENGTHS: &[&str] = &[
    "ln_length_length",
    "ln_length_infinite",
    "ln_length_infinite_start",
    "ln_length_infinite_end",
];
/// The options of On curve's measure row, in `CurveMeasure` order.
pub const CURVE_MEASURES: &[&str] = &["pt_measure_distance", "pt_measure_ratio"];

/// The Point / Line / Plane Definition dialog; also used to redefine one.
pub struct RefCommand {
    kind: Kind,
    editing: Option<FeatureId>,
    /// The type: an index into the kind's type list.
    ty: usize,
    /// What the boxes hold, by box key (a box of the same key keeps its
    /// contents across a change of type).
    held: Vec<(&'static str, Reference)>,
    /// The box the next pick fills.
    active: usize,
    // Values; each type reads its own.
    xyz: DVec3,
    measure: CurveMeasure,
    distance: f64,
    /// A point on a surface: the way walked square to the first.
    across: Option<f64>,
    curve_ratio: f64,
    h: f64,
    v: f64,
    between_ratio: f64,
    reversed: bool,
    /// Point-Point's extensions.
    pp_start: f64,
    pp_end: f64,
    /// Point-Direction's and Normal's ends along the line.
    start: f64,
    end: f64,
    /// A line's Length type and Mirrored extent (every line type).
    length: LineLength,
    mirrored: bool,
    offset: f64,
    angle: f64,
    /// Angle/Normal to curve's angle.
    line_angle: f64,
    /// Tangent on curve's and Bisecting's second solution.
    other: bool,
    /// Which of the bi-tangent lines, from 1.
    solution: u32,
    /// Equation's A, B, C, D.
    equation: [f64; 4],
    /// Axis System's Reverse of X, Y, Z.
    axis: axis_system::Values,
    /// What the values make, as of the last update.
    result: Outcome<Resolved>,
    /// The preview: a plane's patch or a line, as of the last update.
    mesh: Option<Mesh>,
    /// What the boxes show, as of the last update.
    shown: Vec<(&'static str, Pick)>,
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl RefCommand {
    pub fn new(kind: Kind) -> Self {
        RefCommand {
            kind,
            editing: None,
            ty: 0,
            held: Vec::new(),
            active: 0,
            xyz: DVec3::ZERO,
            measure: CurveMeasure::Distance,
            distance: 10.0,
            across: None,
            curve_ratio: 0.5,
            h: 0.0,
            v: 0.0,
            between_ratio: 0.5,
            reversed: false,
            pp_start: 0.0,
            pp_end: 0.0,
            start: 0.0,
            end: 50.0,
            length: LineLength::Length,
            mirrored: false,
            offset: 20.0,
            angle: 45f64.to_radians(),
            line_angle: 90f64.to_radians(),
            other: false,
            solution: 1,
            equation: [0.0, 0.0, 1.0, 0.0],
            axis: Default::default(),
            result: Outcome::Missing("err_ref_box_empty"),
            mesh: None,
            shown: Vec::new(),
            refused: None,
        }
    }

    /// Redefines the reference element `id`.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<Self> {
        // An external reference has no definition to edit (it is an
        // explicit copy, in-context.md).
        if matches!(
            kind,
            FeatureKind::RefPoint(PointDef::Explicit { .. })
                | FeatureKind::RefLine(LineDef::Explicit { .. })
                | FeatureKind::RefPlane(PlaneDef::Explicit { .. })
        ) {
            return None;
        }
        let mut c = match kind {
            FeatureKind::RefPoint(_) => Self::new(Kind::Point),
            FeatureKind::RefLine(_) => Self::new(Kind::Line),
            FeatureKind::RefPlane(_) => Self::new(Kind::Plane),
            FeatureKind::AxisSystem(_) => Self::new(Kind::AxisSystem),
            _ => return None,
        };
        c.editing = Some(id);
        let mut held: Vec<(&'static str, Reference)> = Vec::new();
        let mut put = |key: &'static str, r: &Reference| c_put(&mut held, key, r.clone());
        match kind {
            FeatureKind::RefPoint(d) => match d {
                PointDef::Coordinates { x, y, z, reference } => {
                    if let Some(r) = reference {
                        put("f_pt_ref_point", r);
                    }
                    c.ty = 0;
                    c.xyz = DVec3::new(*x, *y, *z);
                }
                PointDef::OnCurve {
                    curve,
                    measure,
                    distance,
                    ratio,
                    reversed,
                } => {
                    put("f_pt_curve", curve);
                    c.ty = 1;
                    c.measure = *measure;
                    c.distance = *distance;
                    c.curve_ratio = *ratio;
                    c.reversed = *reversed;
                }
                PointDef::OnPlane {
                    plane,
                    h,
                    v,
                    reference,
                } => {
                    put("f_pt_plane", plane);
                    if let Some(r) = reference {
                        put("f_pt_ref_point", r);
                    }
                    c.ty = 2;
                    c.h = *h;
                    c.v = *v;
                }
                PointDef::Center { element } => {
                    put("f_pt_center_of", element);
                    c.ty = 3;
                }
                PointDef::Between {
                    first,
                    second,
                    ratio,
                    reversed,
                } => {
                    put("f_pt_first", first);
                    put("f_pt_second", second);
                    c.ty = 4;
                    c.between_ratio = *ratio;
                    c.reversed = *reversed;
                }
                PointDef::TangentOnCurve {
                    curve,
                    direction,
                    other,
                } => {
                    put("f_pt_curve", curve);
                    put("f_pt_direction", direction);
                    c.ty = 5;
                    c.other = *other;
                }
                PointDef::OnSurface {
                    surface,
                    direction,
                    distance,
                    reference,
                    across,
                } => {
                    put("f_pt_surface", surface);
                    if let Some(r) = direction {
                        put("f_pt_direction", r);
                    }
                    if let Some(r) = reference {
                        put("f_pt_ref_point", r);
                    }
                    c.ty = 6;
                    c.distance = *distance;
                    c.across = *across;
                }
                PointDef::Middle { face, whole } => {
                    put("f_pt_face", face);
                    c.ty = if *whole { 8 } else { 7 };
                }
                PointDef::Nearest { first, second } => {
                    put("f_pt_on", first);
                    put("f_pt_near", second);
                    c.ty = 9;
                }
                PointDef::Explicit { .. } => return None,
            },
            FeatureKind::RefLine(d) => match d {
                LineDef::PointPoint {
                    first,
                    second,
                    start,
                    end,
                    ..
                } => {
                    put("f_ln_first", first);
                    put("f_ln_second", second);
                    c.ty = 0;
                    c.pp_start = *start;
                    c.pp_end = *end;
                }
                LineDef::PointDirection {
                    point,
                    direction,
                    start,
                    end,
                    reversed,
                    ..
                } => {
                    put("f_ln_point", point);
                    put("f_ln_direction", direction);
                    c.ty = 1;
                    (c.start, c.end, c.reversed) = (*start, *end, *reversed);
                }
                LineDef::Normal {
                    point,
                    surface,
                    start,
                    end,
                    reversed,
                    ..
                } => {
                    put("f_ln_point", point);
                    put("f_ln_surface", surface);
                    c.ty = 2;
                    (c.start, c.end, c.reversed) = (*start, *end, *reversed);
                }
                LineDef::AngleToCurve {
                    curve,
                    support,
                    point,
                    angle,
                    start,
                    end,
                    reversed,
                    ..
                } => {
                    put("f_ln_curve", curve);
                    if let Some(r) = support {
                        put("f_ln_support", r);
                    }
                    put("f_ln_point", point);
                    c.ty = 3;
                    c.line_angle = *angle;
                    (c.start, c.end, c.reversed) = (*start, *end, *reversed);
                }
                LineDef::TangentToCurve {
                    curve,
                    point,
                    start,
                    end,
                    reversed,
                    ..
                } => {
                    put("f_ln_curve", curve);
                    put("f_ln_point", point);
                    c.ty = 4;
                    (c.start, c.end, c.reversed) = (*start, *end, *reversed);
                }
                LineDef::Bisecting {
                    first,
                    second,
                    point,
                    other,
                    start,
                    end,
                    reversed,
                    ..
                } => {
                    put("f_ln_line1", first);
                    put("f_ln_line2", second);
                    if let Some(r) = point {
                        put("f_ln_point", r);
                    }
                    c.ty = 5;
                    c.other = *other;
                    (c.start, c.end, c.reversed) = (*start, *end, *reversed);
                }
                LineDef::Bitangent {
                    first,
                    second,
                    solution,
                    start,
                    end,
                    ..
                } => {
                    put("f_ln_circle1", first);
                    put("f_ln_circle2", second);
                    c.ty = 6;
                    c.solution = *solution;
                    (c.pp_start, c.pp_end) = (*start, *end);
                }
                LineDef::Explicit { .. } => return None,
            },
            _ => {}
        }
        if let FeatureKind::RefLine(d) = kind {
            (c.length, c.mirrored) = d.extent();
        }
        match kind {
            FeatureKind::RefPlane(d) => match d {
                PlaneDef::Offset {
                    plane,
                    offset,
                    reversed,
                } => {
                    put("f_pl_reference", plane);
                    c.ty = 0;
                    c.offset = *offset;
                    c.reversed = *reversed;
                }
                PlaneDef::ParallelThroughPoint { plane, point } => {
                    put("f_pl_reference", plane);
                    put("f_pl_point", point);
                    c.ty = 1;
                }
                PlaneDef::Angle { axis, plane, angle } => {
                    put("f_pl_axis", axis);
                    put("f_pl_reference", plane);
                    c.ty = 2;
                    c.angle = *angle;
                }
                PlaneDef::ThreePoints {
                    first,
                    second,
                    third,
                } => {
                    put("f_pl_point1", first);
                    put("f_pl_point2", second);
                    put("f_pl_point3", third);
                    c.ty = 3;
                }
                PlaneDef::TwoLines { first, second } => {
                    put("f_pl_line1", first);
                    put("f_pl_line2", second);
                    c.ty = 4;
                }
                PlaneDef::PointLine { point, line } => {
                    put("f_pl_point", point);
                    put("f_pl_line", line);
                    c.ty = 5;
                }
                PlaneDef::Tangent { surface, point } => {
                    put("f_pl_surface", surface);
                    put("f_pl_point", point);
                    c.ty = 6;
                }
                PlaneDef::NormalToCurve { curve, point } => {
                    put("f_pl_curve", curve);
                    if let Some(r) = point {
                        put("f_pl_point", r);
                    }
                    c.ty = 7;
                }
                PlaneDef::Equation {
                    a,
                    b,
                    c: cc,
                    d,
                    point,
                } => {
                    if let Some(r) = point {
                        put("f_pl_point", r);
                    }
                    c.ty = 8;
                    c.equation = [*a, *b, *cc, *d];
                }
                PlaneDef::MeanThroughPoints { points } => {
                    // Several in one box: pushed, not put (put replaces).
                    held.extend(points.iter().map(|r| ("f_pl_points", r.clone())));
                    c.ty = 9;
                }
                PlaneDef::ThroughCurve { curve } => {
                    put("f_pl_planar_curve", curve);
                    c.ty = 10;
                }
                PlaneDef::Between {
                    first,
                    second,
                    ratio,
                } => {
                    put("f_pl_plane1", first);
                    put("f_pl_plane2", second);
                    c.ty = 11;
                    c.between_ratio = *ratio;
                }
                PlaneDef::Explicit { .. } => return None,
            },
            FeatureKind::AxisSystem(def) => (c.ty, held) = c.axis.load(def),
            _ => {}
        }
        c.held = held;
        c.active = c.first_empty().unwrap_or(0);
        Some(c)
    }

    fn types(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Point => POINT_TYPES,
            Kind::Line => LINE_TYPES,
            Kind::Plane => PLANE_TYPES,
            Kind::AxisSystem => axis_system::TYPES,
        }
    }

    fn type_key(&self) -> &'static str {
        match self.kind {
            Kind::Point => "f_pt_type",
            Kind::Line => "f_ln_type",
            Kind::Plane => "f_pl_type",
            Kind::AxisSystem => "f_as_type",
        }
    }

    fn boxes(&self) -> &'static [BoxDef] {
        boxes(self.kind, self.ty)
    }

    fn get(&self, key: &str) -> Option<&Reference> {
        self.held.iter().find(|h| h.0 == key).map(|h| &h.1)
    }

    /// The first required box that is empty, else the first empty one.
    fn first_empty(&self) -> Option<usize> {
        let boxes = self.boxes();
        let empty = |b: &BoxDef| self.get(b.key).is_none();
        boxes
            .iter()
            .position(|b| !b.optional && empty(b))
            .or_else(|| boxes.iter().position(empty))
    }

    /// The feature data, or the key of the first box still missing.
    fn definition(&self) -> Result<FeatureKind, &'static str> {
        let need = |key: &'static str| self.get(key).cloned().ok_or(key);
        let opt = |key: &str| self.get(key).cloned();
        Ok(match (self.kind, self.ty) {
            (Kind::Point, 0) => FeatureKind::RefPoint(PointDef::Coordinates {
                x: self.xyz.x,
                y: self.xyz.y,
                z: self.xyz.z,
                reference: opt("f_pt_ref_point"),
            }),
            (Kind::Point, 1) => FeatureKind::RefPoint(PointDef::OnCurve {
                curve: need("f_pt_curve")?,
                measure: self.measure,
                distance: self.distance,
                ratio: self.curve_ratio,
                reversed: self.reversed,
            }),
            (Kind::Point, 2) => FeatureKind::RefPoint(PointDef::OnPlane {
                plane: need("f_pt_plane")?,
                h: self.h,
                v: self.v,
                reference: opt("f_pt_ref_point"),
            }),
            (Kind::Point, 3) => FeatureKind::RefPoint(PointDef::Center {
                element: need("f_pt_center_of")?,
            }),
            (Kind::Point, 4) => FeatureKind::RefPoint(PointDef::Between {
                first: need("f_pt_first")?,
                second: need("f_pt_second")?,
                ratio: self.between_ratio,
                reversed: self.reversed,
            }),
            (Kind::Point, 5) => FeatureKind::RefPoint(PointDef::TangentOnCurve {
                curve: need("f_pt_curve")?,
                direction: need("f_pt_direction")?,
                other: self.other,
            }),
            (Kind::Point, 7 | 8) => FeatureKind::RefPoint(PointDef::Middle {
                face: need("f_pt_face")?,
                whole: self.ty == 8,
            }),
            (Kind::Point, 9) => FeatureKind::RefPoint(PointDef::Nearest {
                first: need("f_pt_on")?,
                second: need("f_pt_near")?,
            }),
            (Kind::Point, _) => FeatureKind::RefPoint(PointDef::OnSurface {
                surface: need("f_pt_surface")?,
                direction: opt("f_pt_direction"),
                distance: self.distance,
                reference: opt("f_pt_ref_point"),
                across: self.across,
            }),
            (Kind::Line, 0) => FeatureKind::RefLine(LineDef::PointPoint {
                first: need("f_ln_first")?,
                second: need("f_ln_second")?,
                start: self.pp_start,
                end: self.pp_end,
                length: self.length,
                mirrored: self.mirrored,
            }),
            (Kind::Line, 1) => FeatureKind::RefLine(LineDef::PointDirection {
                point: need("f_ln_point")?,
                direction: need("f_ln_direction")?,
                start: self.start,
                end: self.end,
                length: self.length,
                mirrored: self.mirrored,
                reversed: self.reversed,
            }),
            (Kind::Line, 2) => FeatureKind::RefLine(LineDef::Normal {
                point: need("f_ln_point")?,
                surface: need("f_ln_surface")?,
                start: self.start,
                end: self.end,
                length: self.length,
                mirrored: self.mirrored,
                reversed: self.reversed,
            }),
            (Kind::Line, 3) => FeatureKind::RefLine(LineDef::AngleToCurve {
                curve: need("f_ln_curve")?,
                support: opt("f_ln_support"),
                point: need("f_ln_point")?,
                angle: self.line_angle,
                start: self.start,
                end: self.end,
                length: self.length,
                mirrored: self.mirrored,
                reversed: self.reversed,
            }),
            (Kind::Line, 4) => FeatureKind::RefLine(LineDef::TangentToCurve {
                curve: need("f_ln_curve")?,
                point: need("f_ln_point")?,
                start: self.start,
                end: self.end,
                length: self.length,
                mirrored: self.mirrored,
                reversed: self.reversed,
            }),
            (Kind::Line, 6) => FeatureKind::RefLine(LineDef::Bitangent {
                first: need("f_ln_circle1")?,
                second: need("f_ln_circle2")?,
                solution: self.solution,
                start: self.pp_start,
                end: self.pp_end,
                length: self.length,
                mirrored: self.mirrored,
            }),
            (Kind::Line, _) => FeatureKind::RefLine(LineDef::Bisecting {
                first: need("f_ln_line1")?,
                second: need("f_ln_line2")?,
                point: opt("f_ln_point"),
                other: self.other,
                start: self.start,
                end: self.end,
                length: self.length,
                mirrored: self.mirrored,
                reversed: self.reversed,
            }),
            (Kind::Plane, 0) => FeatureKind::RefPlane(PlaneDef::Offset {
                plane: need("f_pl_reference")?,
                offset: self.offset,
                reversed: self.reversed,
            }),
            (Kind::Plane, 1) => FeatureKind::RefPlane(PlaneDef::ParallelThroughPoint {
                plane: need("f_pl_reference")?,
                point: need("f_pl_point")?,
            }),
            (Kind::Plane, 2) => FeatureKind::RefPlane(PlaneDef::Angle {
                axis: need("f_pl_axis")?,
                plane: need("f_pl_reference")?,
                angle: self.angle,
            }),
            (Kind::Plane, 3) => FeatureKind::RefPlane(PlaneDef::ThreePoints {
                first: need("f_pl_point1")?,
                second: need("f_pl_point2")?,
                third: need("f_pl_point3")?,
            }),
            (Kind::Plane, 4) => FeatureKind::RefPlane(PlaneDef::TwoLines {
                first: need("f_pl_line1")?,
                second: need("f_pl_line2")?,
            }),
            (Kind::Plane, 5) => FeatureKind::RefPlane(PlaneDef::PointLine {
                point: need("f_pl_point")?,
                line: need("f_pl_line")?,
            }),
            (Kind::Plane, 6) => FeatureKind::RefPlane(PlaneDef::Tangent {
                surface: need("f_pl_surface")?,
                point: need("f_pl_point")?,
            }),
            (Kind::Plane, 7) => FeatureKind::RefPlane(PlaneDef::NormalToCurve {
                curve: need("f_pl_curve")?,
                point: opt("f_pl_point"),
            }),
            (Kind::Plane, 8) => {
                let [a, b, c, d] = self.equation;
                FeatureKind::RefPlane(PlaneDef::Equation {
                    a,
                    b,
                    c,
                    d,
                    point: opt("f_pl_point"),
                })
            }
            (Kind::Plane, 10) => FeatureKind::RefPlane(PlaneDef::ThroughCurve {
                curve: need("f_pl_planar_curve")?,
            }),
            (Kind::Plane, 11) => FeatureKind::RefPlane(PlaneDef::Between {
                first: need("f_pl_plane1")?,
                second: need("f_pl_plane2")?,
                ratio: self.between_ratio,
            }),
            (Kind::Plane, _) => {
                let points: Vec<Reference> = self
                    .held
                    .iter()
                    .filter(|h| h.0 == "f_pl_points")
                    .map(|h| h.1.clone())
                    .collect();
                if points.is_empty() {
                    return Err("f_pl_points");
                }
                FeatureKind::RefPlane(PlaneDef::MeanThroughPoints { points })
            }
            (Kind::AxisSystem, ty) => FeatureKind::AxisSystem(self.axis.definition(ty, opt)),
        })
    }

    fn base(&self) -> &'static str {
        match self.kind {
            Kind::Point => "Point",
            Kind::Line => "Line",
            Kind::Plane => "Plane",
            Kind::AxisSystem => "Axis System",
        }
    }

    /// What the values make now, with the checks OK makes: no reference to
    /// the element itself, no cycle in the update order, and the element
    /// resolves.
    fn compute(&self, cx: &Cx) -> Outcome<Resolved> {
        let kind = match self.definition() {
            Ok(kind) => kind,
            Err(missing) => return Outcome::Missing(missing),
        };
        if let Some(me) = self.editing {
            if kind.depends_on().contains(&me) {
                return Outcome::Failed("err_ref_self".into());
            }
        }
        // Where the element goes, the update order must stay acyclic (a
        // plane on a face of a pad sketched on that plane).
        let mut trial = cx.doc.without_history();
        let id = match self.editing {
            Some(id) => {
                if let Some(f) = trial.feature_mut(id) {
                    f.kind = kind.clone();
                }
                id
            }
            None => trial.add(self.base(), kind.clone()),
        };
        if trial.update_order().1.contains(&id) {
            return Outcome::Failed("err_ref_cycle".into());
        }
        Outcome::of(reference::resolve_now(&cx.doc, &cx.build, &kind).map_err(Failure::from))
    }

    /// Fills the boxes from what was selected before the tool started, when
    /// the selection gives one type: the first type (in list order) whose
    /// boxes take every selected item, each box the first unused item that
    /// suits it, every required box filled. Returns whether it did.
    fn adopt_selection(&mut self, cx: &Cx) -> bool {
        let items: Vec<SelItem> = cx.selection.clone();
        if items.is_empty() {
            return false;
        }
        for ty in 0..self.types().len() {
            let mut used = vec![false; items.len()];
            let mut fill: Vec<(&'static str, Reference)> = Vec::new();
            let mut complete = true;
            for b in boxes(self.kind, ty) {
                if b.several {
                    for i in 0..items.len() {
                        if !used[i] && cx.accepts(b.filter, &items[i]) {
                            if let Ok(r) = box_reference(cx, b, &items[i]) {
                                used[i] = true;
                                fill.push((b.key, r));
                            }
                        }
                    }
                    complete &= fill.iter().any(|f| f.0 == b.key) || b.optional;
                    continue;
                }
                let found = (0..items.len()).find(|&i| {
                    !used[i]
                        && cx.accepts(b.filter, &items[i])
                        && box_reference(cx, b, &items[i]).is_ok()
                });
                match found {
                    Some(i) => {
                        used[i] = true;
                        if let Ok(r) = box_reference(cx, b, &items[i]) {
                            fill.push((b.key, r));
                        }
                    }
                    None if b.optional => {}
                    None => complete = false,
                }
            }
            if complete && used.iter().all(|u| *u) {
                self.ty = ty;
                self.held = fill;
                self.active = self.first_empty().unwrap_or(0);
                return true;
            }
        }
        false
    }

    fn value_rows(&self) -> Vec<Field> {
        let len = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let reversed = |key| Field {
            key,
            value: FieldValue::Bool(self.reversed),
        };
        match (self.kind, self.ty) {
            (Kind::Point, 0) => vec![
                len("f_pt_x", self.xyz.x),
                len("f_pt_y", self.xyz.y),
                len("f_pt_z", self.xyz.z),
            ],
            (Kind::Point, 1) => vec![
                Field {
                    key: "f_pt_measure",
                    value: FieldValue::Choice {
                        options: CURVE_MEASURES,
                        selected: match self.measure {
                            CurveMeasure::Distance => 0,
                            CurveMeasure::Ratio => 1,
                        },
                    },
                },
                match self.measure {
                    CurveMeasure::Distance => len("f_pt_distance", self.distance),
                    CurveMeasure::Ratio => Field {
                        key: "f_pt_ratio",
                        value: FieldValue::Number(self.curve_ratio),
                    },
                },
                reversed("f_pt_reversed"),
            ],
            (Kind::Point, 2) => vec![len("f_pt_h", self.h), len("f_pt_v", self.v)],
            (Kind::Point, 3 | 7..=9) => Vec::new(),
            (Kind::Point, 5) => vec![Field {
                key: "f_pt_other",
                value: FieldValue::Bool(self.other),
            }],
            (Kind::Point, 6) => {
                let mut rows = vec![
                    len("f_pt_distance", self.distance),
                    Field {
                        key: "f_pt_walk",
                        value: FieldValue::Bool(self.across.is_some()),
                    },
                ];
                rows.extend(self.across.map(|v| len("f_pt_across", v)));
                rows
            }
            (Kind::Point, _) => vec![
                Field {
                    key: "f_pt_ratio",
                    value: FieldValue::Number(self.between_ratio),
                },
                Field {
                    key: "f_pt_middle",
                    value: FieldValue::Button { enabled: true },
                },
                reversed("f_pt_reversed"),
            ],
            (Kind::Line, 0) => self.extent_rows(self.pp_start, self.pp_end),
            (Kind::Line, 6) => [Field {
                key: "f_ln_solution",
                value: FieldValue::Count(self.solution as usize),
            }]
            .into_iter()
            .chain(self.extent_rows(self.pp_start, self.pp_end))
            .collect(),
            (Kind::Line, 3) => [
                Field {
                    key: "f_ln_angle",
                    value: FieldValue::Angle(self.line_angle),
                },
                Field {
                    key: "f_ln_normal",
                    value: FieldValue::Button { enabled: true },
                },
            ]
            .into_iter()
            .chain(self.extent_rows(self.start, self.end))
            .chain([reversed("f_ln_reversed")])
            .collect(),
            (Kind::Line, 5) => [Field {
                key: "f_ln_other",
                value: FieldValue::Bool(self.other),
            }]
            .into_iter()
            .chain(self.extent_rows(self.start, self.end))
            .chain([reversed("f_ln_reversed")])
            .collect(),
            (Kind::Line, _) => self
                .extent_rows(self.start, self.end)
                .into_iter()
                .chain([reversed("f_ln_reversed")])
                .collect(),
            (Kind::Plane, 0) => vec![len("f_pl_offset", self.offset), reversed("f_pl_reversed")],
            (Kind::Plane, 2) => vec![
                Field {
                    key: "f_pl_angle",
                    value: FieldValue::Angle(self.angle),
                },
                Field {
                    key: "f_pl_normal",
                    value: FieldValue::Button { enabled: true },
                },
            ],
            (Kind::Plane, 8) => ["f_pl_a", "f_pl_b", "f_pl_c"]
                .iter()
                .zip(self.equation)
                .map(|(&key, v)| Field {
                    key,
                    value: FieldValue::Number(v),
                })
                .chain([len("f_pl_d", self.equation[3])])
                .collect(),
            (Kind::Plane, 11) => vec![Field {
                key: "f_pl_ratio",
                value: FieldValue::Number(self.between_ratio),
            }],
            (Kind::Plane, _) => Vec::new(),
            (Kind::AxisSystem, ty) => self.axis.rows(ty),
        }
    }

    /// A line's Start and End rows as its Length type uses them, then the
    /// Length type and, for a limited line, Mirrored extent (the start then
    /// follows the end: its row goes).
    fn extent_rows(&self, start: f64, end: f64) -> Vec<Field> {
        let len = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let mut rows = Vec::new();
        let limited = self.length == LineLength::Length;
        if matches!(self.length, LineLength::InfiniteEnd) || (limited && !self.mirrored) {
            rows.push(len("f_ln_start", start));
        }
        if matches!(self.length, LineLength::InfiniteStart) || limited {
            rows.push(len("f_ln_end", end));
        }
        rows.push(Field {
            key: "f_ln_length_type",
            value: FieldValue::Choice {
                options: LINE_LENGTHS,
                selected: match self.length {
                    LineLength::Length => 0,
                    LineLength::Infinite => 1,
                    LineLength::InfiniteStart => 2,
                    LineLength::InfiniteEnd => 3,
                },
            },
        });
        if limited {
            rows.push(Field {
                key: "f_ln_mirrored",
                value: FieldValue::Bool(self.mirrored),
            });
        }
        rows
    }

    /// The preview mesh of a resolved element: a plane's patch sized to the
    /// part, a line.
    pub(crate) fn preview_mesh(cx: &Cx, r: &Resolved) -> Option<Mesh> {
        let mut mesh = Mesh::default();
        match *r {
            Resolved::Point(_) => return None,
            // The three axes, a third of the part's size long.
            Resolved::Frame { origin, x, y, z } => {
                let (_, half) = part_extent(cx);
                for d in [x, y, z] {
                    mesh.edges.push([origin, origin + d * (half * 0.3)]);
                    mesh.edge_of.push(0);
                }
            }
            Resolved::Line { start, end } => {
                mesh.edges.push([start, end]);
                mesh.edge_of.push(0);
            }
            Resolved::Plane(p) => {
                let (centre, half) = part_extent(cx);
                let n = p.normal();
                let c = centre - n * n.dot(centre - p.origin);
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                    .map(|(u, v)| c + p.x * (u * half) + p.y * (v * half));
                mesh.push_tri(corners[0], corners[1], corners[2], 0);
                mesh.push_tri(corners[0], corners[2], corners[3], 0);
                for i in 0..4 {
                    mesh.edges.push([corners[i], corners[(i + 1) % 4]]);
                    mesh.edge_of.push(0);
                }
            }
        }
        Some(mesh)
    }
}

fn c_put(held: &mut Vec<(&'static str, Reference)>, key: &'static str, r: Reference) {
    held.retain(|h| h.0 != key);
    held.push((key, r));
}

impl Command for RefCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Point => "ref_point",
            Kind::Line => "ref_line",
            Kind::Plane => "ref_plane",
            Kind::AxisSystem => "axis_system",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.boxes().get(self.active) {
            Some(b) if self.get(b.key).is_none() => b.prompt,
            _ => "prompt_ref_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        self.own_grips(cx)
    }

    fn request(&self) -> Request {
        Request {
            pick: self.boxes().get(self.active).map(|b| b.filter),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.boxes()
            .iter()
            .flat_map(|b| self.held.iter().filter(move |h| h.0 == b.key))
            .filter_map(|h| crate::transformation::item_of(&h.1))
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.adopt_selection(cx) {
            // The selection is taken: it is not offered again box by box.
            cx.selection.clear();
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: self.type_key(),
            value: FieldValue::Choice {
                options: self.types(),
                selected: self.ty,
            },
        }];
        for (i, b) in self.boxes().iter().enumerate() {
            rows.push(Field {
                key: b.key,
                value: FieldValue::Slot {
                    filled: match self.held.iter().filter(|h| h.0 == b.key).count() {
                        0 => None,
                        1 => self.shown.iter().find(|s| s.0 == b.key).map(|s| s.1),
                        n => Some(Pick::Several(n)),
                    },
                    active: i == self.active,
                },
            });
        }
        rows.extend(self.value_rows());
        // What is missing, why the values make no element, or why the last
        // pick was refused.
        if self.refused.is_some() || !matches!(self.result, Outcome::Made(_)) {
            rows.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != NOTE {
            return String::new();
        }
        if let Some(refused) = &self.refused {
            return refused.text(lang);
        }
        match &self.result {
            Outcome::Missing(box_key) => tr(lang, "ref_missing").replace("{}", tr(lang, box_key)),
            Outcome::Failed(failure) => failure.text(lang),
            Outcome::Made(_) => String::new(),
            Outcome::Noted(_, note) => note.text(lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.shown = self
            .held
            .iter()
            .map(|(k, r)| (*k, crate::transformation::pick_of(cx, r)))
            .collect();
        self.result = self.compute(cx);
        self.mesh = self.result.made().and_then(|r| Self::preview_mesh(cx, r));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (k, FieldValue::Choice { selected, .. }) if k == self.type_key() => {
                if selected < self.types().len() && selected != self.ty {
                    self.ty = selected;
                    self.active = self.first_empty().unwrap_or(0);
                }
            }
            ("f_pt_measure", FieldValue::Choice { selected, .. }) => {
                self.measure = if selected == 1 {
                    CurveMeasure::Ratio
                } else {
                    CurveMeasure::Distance
                }
            }
            ("f_pt_x", FieldValue::Length(v)) => self.xyz.x = v,
            ("f_pt_y", FieldValue::Length(v)) => self.xyz.y = v,
            ("f_pt_z", FieldValue::Length(v)) => self.xyz.z = v,
            ("f_pt_distance", FieldValue::Length(v)) => self.distance = v,
            ("f_pt_walk", FieldValue::Bool(b)) => self.across = b.then_some(0.0),
            ("f_pt_across", FieldValue::Length(v)) => self.across = Some(v),
            ("f_pt_ratio", FieldValue::Number(v)) if (self.kind, self.ty) == (Kind::Point, 1) => {
                self.curve_ratio = v
            }
            ("f_pt_ratio" | "f_pl_ratio", FieldValue::Number(v)) => self.between_ratio = v,
            ("f_pt_h", FieldValue::Length(v)) => self.h = v,
            ("f_pt_v", FieldValue::Length(v)) => self.v = v,
            ("f_ln_solution", FieldValue::Count(n)) => self.solution = n.clamp(1, 4) as u32,
            ("f_ln_start", FieldValue::Length(v)) if matches!(self.ty, 0 | 6) => self.pp_start = v,
            ("f_ln_end", FieldValue::Length(v)) if matches!(self.ty, 0 | 6) => self.pp_end = v,
            ("f_ln_start", FieldValue::Length(v)) => self.start = v,
            ("f_ln_end", FieldValue::Length(v)) => self.end = v,
            ("f_pl_offset", FieldValue::Length(v)) => self.offset = v,
            ("f_pl_angle", FieldValue::Angle(v)) => self.angle = v,
            ("f_ln_angle", FieldValue::Angle(v)) => self.line_angle = v,
            ("f_pt_other" | "f_ln_other", FieldValue::Bool(v)) => self.other = v,
            ("f_ln_length_type", FieldValue::Choice { selected, .. }) => {
                self.length = match selected {
                    1 => LineLength::Infinite,
                    2 => LineLength::InfiniteStart,
                    3 => LineLength::InfiniteEnd,
                    _ => LineLength::Length,
                }
            }
            ("f_ln_mirrored", FieldValue::Bool(v)) => self.mirrored = v,
            ("f_pl_a", FieldValue::Number(v)) => self.equation[0] = v,
            ("f_pl_b", FieldValue::Number(v)) => self.equation[1] = v,
            ("f_pl_c", FieldValue::Number(v)) => self.equation[2] = v,
            ("f_pl_d", FieldValue::Length(v)) => self.equation[3] = v,
            ("f_pt_reversed" | "f_ln_reversed" | "f_pl_reversed", FieldValue::Bool(v)) => {
                self.reversed = v
            }
            (k, FieldValue::Slot { filled, active }) => {
                let Some(i) = self.boxes().iter().position(|b| b.key == k) else {
                    return;
                };
                if filled.is_none() {
                    let key = self.boxes()[i].key;
                    self.held.retain(|h| h.0 != key);
                }
                if active || filled.is_none() {
                    self.active = i;
                }
            }
            (k, value) if self.kind == Kind::AxisSystem => self.axis.set(k, &value),
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            // Between: the middle point.
            "f_pt_middle" => self.between_ratio = 0.5,
            // Angle/Normal to plane: normal to the reference plane.
            "f_pl_normal" => self.angle = 90f64.to_radians(),
            // Angle/Normal to curve: normal to the curve.
            "f_ln_normal" => self.line_angle = 90f64.to_radians(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(b) = self.boxes().get(self.active).copied() else {
            return Flow::Continue;
        };
        if !cx.accepts(b.filter, item) {
            return Flow::Continue;
        }
        self.refused = None;
        let r = match box_reference(cx, &b, item) {
            Ok(r) => r,
            Err(why) => {
                self.refused = Some(Failure::from(why));
                return Flow::Continue;
            }
        };
        // Tangent on curve needs a circle or an arc: a straight curve is
        // tangent to its own direction everywhere.
        if (self.kind, self.ty, b.key) == (Kind::Point, TANGENT_ON_CURVE, "f_pt_curve")
            && reference::is_straight(cx, &r)
        {
            self.refused = Some(Failure::from("err_point_tangent_straight"));
            return Flow::Continue;
        }
        if b.several {
            // A pick of one it holds takes that one out; others add.
            let had = self.held.len();
            self.held.retain(|h| !(h.0 == b.key && h.1 == r));
            if self.held.len() == had {
                self.held.push((b.key, r));
            }
            return Flow::Continue;
        }
        c_put(&mut self.held, b.key, r);
        // On to the next empty box (the dialog moves on as the boxes fill).
        if let Some(next) = self.first_empty() {
            self.active = next;
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.mesh.clone()
    }

    fn overlay(&self) -> Overlay {
        match self.result.made() {
            Some(Resolved::Point(p)) => Overlay {
                points: vec![*p],
                ..Default::default()
            },
            Some(Resolved::Line { start, end }) => Overlay {
                points: vec![*start, *end],
                lines: vec![[*start, *end]],
                ..Default::default()
            },
            Some(Resolved::Frame { origin, .. }) => Overlay {
                points: vec![*origin],
                ..Default::default()
            },
            _ => Overlay::default(),
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let kind = self.definition().map_err(|_| "err_ref_box_empty")?;
        // The values must make the element now; the note says why not.
        self.compute(cx).ready()?;
        feature::commit(cx, self.editing, self.base(), kind);
        Ok(Flow::Finish)
    }
}
