// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Measure Item and Measure Between report (docs/design/measure.md):
//! the readings of one selected element, and the minimum distance and angle
//! between two. The values come from the exact geometry
//! (`kangal_kernel::measure`); this module chooses what to show for each kind
//! of element and lays it out as dialog rows and a view overlay.

mod detail;
mod kept;
pub mod reach;
pub mod readings;
mod refine;
pub mod wall;

use crate::command::{Field, FieldValue, ModelCx, Overlay, Pick, SelItem, Unit};
use crate::naming::SubRef;
use crate::sketch::{Geom, SketchEntity};
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::curve::{Circle, Curve, Line};
use kangal_kernel::geom::Plane;
use kangal_kernel::measure::{self, Closest, Target, Unbounded};
use kangal_kernel::profile::arc_sweep;
use kangal_kernel::surface::Surface;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Which measure a kept measure is (measure.md "Keep measure").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeasureMode {
    /// Measure Item: the readings of one element.
    Item,
    /// Measure Between: the distance and angle between two elements.
    Between,
}

/// How Measure Between takes a selected element: the selection mode
/// lists of the Measure Between dialog, one per selection (measure.md
/// "Selection modes"). A kept measure stores them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selection {
    /// The elements as they are bounded (a face by its edges).
    #[default]
    Any,
    /// The unbounded geometry the elements lie on ([`infinite`]): the axis
    /// of a cylindrical or conical face, the plane of a planar face, the
    /// line of a straight edge, the centre of a circle or a sphere.
    Infinite,
    /// The centre of the element ([`reach::center`]).
    Center,
    /// The middle of an edge or curve along its length.
    Middle,
}

impl Selection {
    /// The options of the dialog's selection mode rows (i18n keys), in the order
    /// of [`Selection::from_index`].
    pub const OPTIONS: &'static [&'static str] = &[
        "m_sel_any",
        "m_sel_infinite",
        "m_sel_center",
        "m_sel_middle",
    ];

    const ALL: [Selection; 4] = [
        Selection::Any,
        Selection::Infinite,
        Selection::Center,
        Selection::Middle,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Option<Selection> {
        Selection::ALL.get(i).copied()
    }

    /// Whether both are Any geometry (what a file leaves out).
    pub fn are_any(both: &[Selection; 2]) -> bool {
        *both == [Selection::Any; 2]
    }
}

/// A kept measure: the mode and the references it measures (one for Item, two
/// for Between). Its values are computed again at every update: from the final
/// model, or where it stands when a formula reads it (values.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeasureDef {
    pub mode: MeasureMode,
    pub references: Vec<crate::doc::Reference>,
    /// Between: how each element is taken.
    #[serde(default, skip_serializing_if = "Selection::are_any")]
    pub selection: [Selection; 2],
    /// Between: the least or the greatest distance.
    #[serde(default, skip_serializing_if = "MeasureReach::is_least")]
    pub reach: MeasureReach,
    /// The axis system the coordinates are given in; `None`: the part's axes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes: Option<crate::doc::Reference>,
    /// The last feature above it: a formula reads the measure as the bodies
    /// are just after this one. `None`: the last feature made before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<crate::doc::FeatureId>,
    /// What it read at the last update, by path, while a formula, a rule or a
    /// check reads it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub values: std::collections::BTreeMap<String, f64>,
}

impl MeasureDef {
    /// The number of references the mode takes.
    pub fn arity(mode: MeasureMode) -> usize {
        match mode {
            MeasureMode::Item => 1,
            MeasureMode::Between => 2,
        }
    }
}

/// The elements a kept measure measures, resolved against `built` (the
/// final model of the update); an error when a reference is lost.
pub fn kept_elements(
    doc: &crate::doc::Document,
    built: &crate::build::Build,
    def: &MeasureDef,
) -> Result<Vec<Element>, &'static str> {
    if def.references.len() != MeasureDef::arity(def.mode) {
        return Err("err_measure_lost");
    }
    def.references
        .iter()
        .map(|r| {
            crate::transformation::item_of(r)
                .and_then(|item| element_in(doc, built, &item))
                .ok_or("err_measure_lost")
        })
        .chain(def.axes.iter().map(|r| {
            crate::transformation::item_of(r)
                .and_then(|item| axes_of(doc, built, &item))
                .map(Element::Axes)
                .ok_or("err_measure_axes_lost")
        }))
        .collect()
}

/// Half length of a sketch axis when it is measured (it is unbounded): 10 m
/// each way from the sketch origin.
pub const AXIS_HALF_LENGTH: f64 = 1.0e4;

pub use detail::{details, has_holes};
pub use kept::{solid_mass_properties, solid_properties};
pub use refine::{axes_of, between_as, item_in, MeasureReach, Taken};

/// A selected element, resolved against the current build.
#[derive(Clone, Debug)]
pub enum Element {
    Point(DVec3),
    /// A bounded curve: an edge or a sketch curve.
    Curve {
        curve: Curve,
        range: [f64; 2],
    },
    /// A face of a body's solid.
    Face {
        solid: Solid,
        face: usize,
    },
    /// A whole body.
    Body(Solid),
    /// A plane feature (unbounded).
    Plane(Plane),
    /// An imported mesh (import/mesh.rs): its area, and its volume and
    /// centre of gravity when it is closed, from its triangles.
    Mesh(crate::import::mesh::MeshProperties),
    /// The axes of the axis system a kept measure is given in (never
    /// measured itself: an axis system stands for its origin).
    Axes(kangal_kernel::geom::Frame),
}

/// The selection box contents for a selected item.
pub fn pick_of(cx: &dyn ModelCx, item: &SelItem) -> Option<Pick> {
    Some(match item {
        SelItem::Feature(id) => Pick::Feature(*id),
        SelItem::Sub { feature, name } => {
            let sub = cx.build().shape(*feature)?.resolve(name).ok()?;
            Pick::Sub(*feature, sub)
        }
        // An element of a sketch shown in Part Design, or of the sketch
        // being edited.
        SelItem::Element { sketch, id } if cx.active_sketch() != Some(*sketch) => {
            Pick::Element(*sketch, *id)
        }
        SelItem::Element { id, .. } => Pick::Sketch(crate::sketch::Ref::curve(*id)),
        SelItem::Point { at, .. } => Pick::Sketch(*at),
        SelItem::Constraint { .. } => return None,
        SelItem::Frame(frame) => Pick::Frame(*frame),
    })
}

/// The element a selected item stands for, as the model is now.
pub fn element_of(cx: &dyn ModelCx, item: &SelItem) -> Option<Element> {
    element_in(cx.doc(), cx.build(), item)
}

/// [`element_of`] against a document and a build.
pub fn element_in(
    doc: &crate::doc::Document,
    built: &crate::build::Build,
    item: &SelItem,
) -> Option<Element> {
    let sketch_plane = |id| crate::build::sketch_plane(doc, built, id).ok();
    match item {
        SelItem::Feature(id) => {
            // An origin plane or a reference element (features.md §16).
            match crate::reference::feature_geometry(doc, built, *id) {
                Ok(crate::reference::Resolved::Plane(plane)) => return Some(Element::Plane(plane)),
                Ok(crate::reference::Resolved::Point(p)) => return Some(Element::Point(p)),
                Ok(crate::reference::Resolved::Line { start, end }) => {
                    return Some(Element::Curve {
                        curve: Curve::Line(kangal_kernel::curve::Line::through(start, end)),
                        range: [0.0, start.distance(end)],
                    })
                }
                Ok(crate::reference::Resolved::Frame { origin, .. }) => {
                    return Some(Element::Point(origin))
                }
                Err(_) => {}
            }
            // A kept measure is not geometry.
            if matches!(
                doc.feature(*id).map(|f| &f.kind),
                Some(crate::doc::FeatureKind::Measure(_))
            ) {
                return None;
            }
            if let Some(crate::doc::FeatureKind::Mesh(m)) = doc.feature(*id).map(|f| &f.kind) {
                return Some(Element::Mesh(m.properties()));
            }
            built
                .shape(*id)
                .map(|shape| Element::Body(shape.solid.clone()))
        }
        SelItem::Sub { feature, name } => {
            let shape = built.shape(*feature)?;
            let solid = &shape.solid;
            Some(match shape.resolve(name).ok()? {
                SubRef::Vertex(v) => Element::Point(*solid.vertices.get(v)?),
                SubRef::Edge(e) => {
                    let e = solid.edges.get(e)?;
                    Element::Curve {
                        curve: e.curve.clone(),
                        range: [e.t0, e.t1],
                    }
                }
                SubRef::Face(f) => Element::Face {
                    solid: solid.clone(),
                    face: f,
                },
            })
        }
        SelItem::Element { sketch, id } => {
            let plane = sketch_plane(*sketch)?;
            let entity = doc.sketch(*sketch)?.element(*id)?.curve.clone();
            Some(sketch_curve(&plane, &entity))
        }
        SelItem::Point { sketch, at } => {
            let plane = sketch_plane(*sketch)?;
            match at.geom {
                Geom::HAxis | Geom::VAxis => {
                    let dir = if at.geom == Geom::HAxis {
                        plane.x
                    } else {
                        plane.y
                    };
                    Some(Element::Curve {
                        curve: Curve::Line(Line {
                            origin: plane.origin,
                            dir,
                        }),
                        range: [-AXIS_HALF_LENGTH, AXIS_HALF_LENGTH],
                    })
                }
                _ => {
                    let p = doc.sketch(*sketch)?.point(at)?;
                    Some(Element::Point(plane.point(p, 0.0)))
                }
            }
        }
        SelItem::Constraint { .. } => None,
        // An axis is unbounded: measured like a sketch axis.
        SelItem::Frame(frame) => {
            match crate::reference::frame_geometry(doc, built, *frame).ok()? {
                crate::reference::PartGeometry::Point(p) => Some(Element::Point(p)),
                crate::reference::PartGeometry::Axis(origin, dir) => Some(Element::Curve {
                    curve: Curve::Line(Line { origin, dir }),
                    range: [-AXIS_HALF_LENGTH, AXIS_HALF_LENGTH],
                }),
                crate::reference::PartGeometry::Plane(p) => Some(Element::Plane(p)),
            }
        }
    }
}

/// A sketch element in space.
fn sketch_curve(plane: &Plane, e: &SketchEntity) -> Element {
    let at = |p| plane.point(p, 0.0);
    match *e {
        SketchEntity::Line { a, b } => {
            let (p, q) = (at(a), at(b));
            let len = p.distance(q);
            if len <= 0.0 {
                return Element::Point(p);
            }
            Element::Curve {
                curve: Curve::Line(Line::through(p, q)),
                range: [0.0, len],
            }
        }
        SketchEntity::Circle { center, radius } => Element::Curve {
            curve: Curve::Circle(Circle {
                center: at(center),
                x: plane.x,
                y: plane.y,
                radius,
            }),
            range: [0.0, TAU],
        },
        SketchEntity::Arc { center, start, end } => {
            let d = start - center;
            let t0 = d.y.atan2(d.x).rem_euclid(TAU);
            Element::Curve {
                curve: Curve::Circle(Circle {
                    center: at(center),
                    x: plane.x,
                    y: plane.y,
                    radius: d.length(),
                }),
                range: [t0, t0 + arc_sweep(center, start, end)],
            }
        }
        SketchEntity::Point { p } => Element::Point(at(p)),
        SketchEntity::Ellipse { center, .. } => match e.exact_curve() {
            Some(c) => {
                let range = c.domain();
                Element::Curve {
                    curve: Curve::Spline(kangal_kernel::spline::PlanarSpline::new(
                        kangal_kernel::geom::Frame {
                            origin: plane.origin,
                            x: plane.x,
                            y: plane.y,
                            z: plane.normal(),
                        },
                        c,
                    )),
                    range,
                }
            }
            None => Element::Point(at(center)),
        },
        SketchEntity::Spline { ref points, .. } => match e.spline_curve() {
            Some(c) => {
                let range = c.domain();
                Element::Curve {
                    curve: Curve::Spline(kangal_kernel::spline::PlanarSpline::new(
                        kangal_kernel::geom::Frame {
                            origin: plane.origin,
                            x: plane.x,
                            y: plane.y,
                            z: plane.normal(),
                        },
                        c,
                    )),
                    range,
                }
            }
            None => Element::Point(at(points.first().copied().unwrap_or_default())),
        },
    }
}

/// The readings of one element: its kind, the rows to show and where the
/// view shows its main value.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub rows: Vec<Field>,
    pub overlay: Overlay,
}

fn reading(key: &'static str, value: f64, unit: Unit, exact: bool) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value,
            unit,
            approx: !exact,
        },
    }
}

fn point(key: &'static str, v: DVec3, exact: bool) -> Field {
    Field {
        key,
        value: FieldValue::ReadingPoint {
            v: v.to_array(),
            approx: !exact,
        },
    }
}

fn info(key: &'static str, text: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Info(text),
    }
}

fn accuracy(exact: bool) -> Field {
    info("f_m_accuracy", if exact { "m_exact" } else { "m_numeric" })
}

/// The overlay of one element: a point and its main value beside it.
fn label(d: crate::units::NumberFormat, at: DVec3, prefix: &str, field: &Field) -> Overlay {
    Overlay {
        handles: Vec::new(),
        points: vec![at],
        lines: Vec::new(),
        labels: vec![(
            at,
            format!(
                "{prefix}{}",
                field.value.reading_text_in(&d).unwrap_or_default()
            ),
        )],
        curves: Vec::new(),
        ..Default::default()
    }
}

/// The readings of an element (Measure Item).
pub fn item(element: &Element) -> Report {
    item_with(
        element,
        crate::units::NumberFormat::metric(crate::command::READING_DECIMALS),
    )
}

/// [`item`] with `d` decimals in the labels drawn in the view (Options).
pub fn item_with(element: &Element, d: crate::units::NumberFormat) -> Report {
    match element {
        Element::Point(p) => {
            let c = point("f_m_coordinates", *p, true);
            Report {
                overlay: label(d, *p, "", &c),
                rows: vec![info("f_m_kind", "m_kind_vertex"), c, accuracy(true)],
            }
        }
        Element::Curve { curve, range } => curve_item(d, curve, *range),
        Element::Face { solid, face } => face_item(d, solid, *face),
        Element::Body(solid) if solid.kind() != Some(BodyKind::Solid) => open_body_item(d, solid),
        Element::Body(solid) => match solid_properties(solid) {
            Some(p) => {
                let volume = reading("f_m_volume", p.volume, Unit::Volume, p.exact);
                // The surface area is the outer skin, as is usual
                // (CO-3); the walls of closed voids are their own row.
                let mut rows = vec![
                    info("f_m_kind", "m_kind_body"),
                    volume.clone(),
                    reading("f_m_surface_area", p.area, Unit::Area, p.exact),
                ];
                if p.cavity_area > 0.0 {
                    rows.push(reading(
                        "f_m_cavity_area",
                        p.cavity_area,
                        Unit::Area,
                        p.exact,
                    ));
                }
                rows.push(point("f_m_cog", p.centroid, p.exact));
                rows.push(accuracy(p.exact));
                Report {
                    overlay: label(d, p.centroid, "", &volume),
                    rows,
                }
            }
            None => not_available(),
        },
        Element::Mesh(p) => {
            let area = reading("f_m_surface_area", p.area, Unit::Area, false);
            let mut rows = vec![info("f_m_kind", "m_kind_mesh")];
            let at = match (p.volume, p.centroid) {
                (Some(v), Some(c)) => {
                    rows.push(reading("f_m_volume", v, Unit::Volume, false));
                    rows.push(area.clone());
                    rows.push(point("f_m_cog", c, false));
                    c
                }
                _ => {
                    rows.push(area.clone());
                    rows.push(info("f_m_volume", "m_no_volume_mesh"));
                    DVec3::ZERO
                }
            };
            rows.push(accuracy(false));
            Report {
                overlay: label(d, at, "", &area),
                rows,
            }
        }
        Element::Axes(f) => Report {
            overlay: Overlay::default(),
            rows: refine::axes_rows(f),
        },
        Element::Plane(pl) => Report {
            overlay: Overlay::default(),
            rows: vec![
                info("f_m_kind", "m_kind_plane"),
                point("f_m_origin", pl.origin, true),
                point("f_m_normal", pl.normal(), true),
                accuracy(true),
            ],
        },
    }
}

/// The readings of a body that is not a solid (an Extract's result,
/// surfaces S0): a sheet's area, centre of area and boundary length, a
/// wire's length, a point body's points. Volume is refused in words: a
/// sheet bounds no volume (open-bodies.md).
fn open_body_item(d: crate::units::NumberFormat, body: &Solid) -> Report {
    match body.kind() {
        Some(BodyKind::Sheet) => match sheet_properties(body) {
            Some(p) => {
                let area = reading("f_m_area", p.area, Unit::Area, p.exact);
                Report {
                    overlay: label(d, p.centroid, "", &area),
                    rows: vec![
                        info("f_m_kind", "m_kind_sheet"),
                        area,
                        reading(
                            "f_m_boundary_length",
                            p.boundary_length,
                            Unit::Length,
                            p.exact,
                        ),
                        point("f_m_center_of_area", p.centroid, p.exact),
                        info("f_m_volume", "m_no_volume_sheet"),
                        accuracy(p.exact),
                    ],
                }
            }
            None => not_available(),
        },
        Some(BodyKind::Wire) => {
            let (length, exact) = wire_length(body);
            let len = reading("f_m_length", length, Unit::Length, exact);
            let at = crate::body::bounds(body).map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.0);
            Report {
                overlay: label(d, at, "", &len),
                rows: vec![
                    info("f_m_kind", "m_kind_wire"),
                    len,
                    info("f_m_volume", "m_no_volume_wire"),
                    accuracy(exact),
                ],
            }
        }
        Some(BodyKind::Point) => match body.vertices[..] {
            [p] => item_with(&Element::Point(p), d),
            _ => Report {
                overlay: Overlay::default(),
                rows: vec![
                    info("f_m_kind", "m_kind_points"),
                    info("f_m_volume", "m_no_volume_wire"),
                    accuracy(true),
                ],
            },
        },
        _ => not_available(),
    }
}

/// Area, centre of area and boundary length of a body's faces
/// (`kangal_kernel::measure::sheet_properties`): what a sheet is measured by.
pub fn sheet_properties(body: &Solid) -> Option<measure::SheetProperties> {
    measure::sheet_properties(body)
}

/// The length of a body's edges (a wire's length), seams left out, and
/// whether it is exact.
pub fn wire_length(body: &Solid) -> (f64, bool) {
    body.edges
        .iter()
        .filter(|e| !e.seam)
        .map(|e| measure::curve_length(&e.curve, e.t0, e.t1))
        .fold((0.0, true), |(sum, exact), l| {
            (sum + l.value, exact && l.exact)
        })
}

fn not_available() -> Report {
    Report {
        rows: vec![info("f_m_note", "m_not_available_item")],
        overlay: Overlay::default(),
    }
}

fn curve_item(d: crate::units::NumberFormat, curve: &Curve, range: [f64; 2]) -> Report {
    let length = measure::curve_length(curve, range[0], range[1]);
    let len = reading("f_m_length", length.value, Unit::Length, length.exact);
    let mid = curve.eval(0.5 * (range[0] + range[1]));
    let (start, end) = (curve.eval(range[0]), curve.eval(range[1]));
    match curve {
        Curve::Line(l) => Report {
            overlay: label(d, mid, "", &len),
            rows: vec![
                info("f_m_kind", "m_kind_line"),
                len,
                point("f_m_direction", l.dir, true),
                point("f_m_start", start, true),
                point("f_m_end", end, true),
                accuracy(true),
            ],
        },
        Curve::Circle(c) => {
            let span = range[1] - range[0];
            let full = span >= TAU - 1e-9;
            let radius = reading("f_m_radius", c.radius, Unit::Length, true);
            let mut rows = vec![
                info(
                    "f_m_kind",
                    if full { "m_kind_circle" } else { "m_kind_arc" },
                ),
                radius,
                reading("f_m_diameter", 2.0 * c.radius, Unit::Length, true),
                len,
                point("f_m_center", c.center, true),
                point("f_m_axis", c.normal(), true),
            ];
            if !full {
                rows.push(reading("f_m_arc_angle", span, Unit::Angle, true));
            }
            rows.push(accuracy(true));
            Report {
                overlay: label(d, mid, "R ", &radius),
                rows,
            }
        }
        Curve::Ellipse(e) => Report {
            overlay: label(d, mid, "", &len),
            rows: vec![
                info("f_m_kind", "m_kind_ellipse"),
                len,
                reading("f_m_semi_major", e.a.max(e.b), Unit::Length, true),
                reading("f_m_semi_minor", e.a.min(e.b), Unit::Length, true),
                point("f_m_center", e.center, true),
                accuracy(false),
            ],
        },
        Curve::Intersection(_) => Report {
            overlay: label(d, mid, "", &len),
            rows: vec![info("f_m_kind", "m_kind_curve"), len, accuracy(false)],
        },
        Curve::Bspline(_) => Report {
            overlay: label(d, mid, "", &len),
            rows: vec![
                info("f_m_kind", "m_kind_bspline"),
                len,
                point("f_m_start", start, true),
                point("f_m_end", end, true),
                accuracy(length.exact),
            ],
        },
        Curve::Spline(_) => Report {
            overlay: label(d, mid, "", &len),
            rows: vec![
                info("f_m_kind", "m_kind_spline"),
                len,
                point("f_m_start", start, true),
                point("f_m_end", end, true),
                accuracy(length.exact),
            ],
        },
    }
}

/// The point of the axis `origin + t·dir` nearest `p`.
fn on_axis(origin: DVec3, dir: DVec3, p: DVec3) -> DVec3 {
    origin + dir * dir.dot(p - origin)
}

fn face_item(d: crate::units::NumberFormat, solid: &Solid, face: usize) -> Report {
    let (Some(f), Some(props)) = (solid.faces.get(face), measure::face_properties(solid, face))
    else {
        return not_available();
    };
    let area = reading("f_m_area", props.area, Unit::Area, props.exact);
    let exact = props.exact;
    let (kind, mut rows, overlay) = match f.surface {
        Surface::Plane(_) => {
            let normal = f.plane().map_or(DVec3::Z, |p| p.normal());
            (
                "m_kind_plane",
                vec![
                    area,
                    reading(
                        "f_m_perimeter",
                        props.perimeter,
                        Unit::Length,
                        props.perimeter_exact,
                    ),
                    point("f_m_normal", normal, true),
                    point("f_m_area_center", props.centroid, exact),
                ],
                label(d, props.centroid, "", &area),
            )
        }
        Surface::Cylinder(c) => {
            let radius = reading("f_m_radius", c.radius, Unit::Length, true);
            let at = on_axis(c.frame.origin, c.frame.z, props.centroid);
            (
                "m_kind_cylinder",
                vec![
                    radius,
                    reading("f_m_diameter", 2.0 * c.radius, Unit::Length, true),
                    point("f_m_axis", c.frame.z, true),
                    point("f_m_axis_point", at, true),
                    area,
                ],
                label(d, at, "R ", &radius),
            )
        }
        Surface::Cone(c) => {
            let half = reading("f_m_half_angle", c.half_angle.abs(), Unit::Angle, true);
            (
                "m_kind_cone",
                vec![
                    half,
                    point("f_m_apex", c.apex(), true),
                    point("f_m_axis", c.frame.z, true),
                    area,
                ],
                label(d, props.centroid, "", &area),
            )
        }
        Surface::Sphere(s) => {
            let radius = reading("f_m_radius", s.radius, Unit::Length, true);
            (
                "m_kind_sphere",
                vec![
                    radius,
                    reading("f_m_diameter", 2.0 * s.radius, Unit::Length, true),
                    point("f_m_center", s.frame.origin, true),
                    area,
                ],
                label(d, s.frame.origin, "R ", &radius),
            )
        }
        Surface::Torus(t) => (
            "m_kind_torus",
            vec![
                reading("f_m_major_radius", t.major, Unit::Length, true),
                reading("f_m_minor_radius", t.minor, Unit::Length, true),
                point("f_m_center", t.frame.origin, true),
                point("f_m_axis", t.frame.z, true),
                area,
            ],
            label(d, t.frame.origin, "", &area),
        ),
        Surface::Extrusion(ref x) => (
            "m_kind_extrusion",
            vec![point("f_m_direction", x.frame.z, true), area],
            label(d, props.centroid, "", &area),
        ),
        Surface::Sweep(_) => (
            "m_kind_sweep",
            vec![area],
            label(d, props.centroid, "", &area),
        ),
        Surface::Bspline(_) => (
            "m_kind_nurbs",
            vec![area],
            label(d, props.centroid, "", &area),
        ),
    };
    rows.insert(0, info("f_m_kind", kind));
    rows.push(accuracy(exact));
    Report { rows, overlay }
}

/// A direction an angle can be measured with.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    /// A line or an axis (undirected).
    Line(DVec3),
    /// A plane, by its normal.
    Plane(DVec3),
}

fn direction(e: &Element) -> Option<Direction> {
    match e {
        Element::Curve {
            curve: Curve::Line(l),
            ..
        } => Some(Direction::Line(l.dir)),
        Element::Plane(p) => Some(Direction::Plane(p.normal())),
        Element::Face { solid, face } => match solid.faces.get(*face)?.surface {
            Surface::Plane(p) => Some(Direction::Plane(p.normal())),
            Surface::Cylinder(c) => Some(Direction::Line(c.frame.z)),
            Surface::Cone(c) => Some(Direction::Line(c.frame.z)),
            _ => None,
        },
        _ => None,
    }
}

/// The angle between two elements, in `[0, π/2]`: between lines and axes,
/// between planes, between a line and a plane. `None` where it is not
/// defined.
fn angle(a: &Element, b: &Element) -> Option<f64> {
    angle_of(direction(a)?, direction(b)?)
}

/// The angle between two directions, in `[0, π/2]`.
fn angle_of(a: Direction, b: Direction) -> Option<f64> {
    let between = |u: DVec3, v: DVec3| u.normalize().dot(v.normalize()).abs().min(1.0).acos();
    Some(match (a, b) {
        (Direction::Line(u), Direction::Line(v)) | (Direction::Plane(u), Direction::Plane(v)) => {
            between(u, v)
        }
        (Direction::Line(u), Direction::Plane(n)) | (Direction::Plane(n), Direction::Line(u)) => {
            std::f64::consts::FRAC_PI_2 - between(u, n)
        }
    })
}

fn target(e: &Element) -> Option<Target<'_>> {
    Some(match e {
        Element::Point(p) => Target::Point(*p),
        Element::Curve { curve, range } => Target::Curve {
            curve: curve.clone(),
            range: *range,
        },
        Element::Face { solid, face } => Target::Face { solid, face: *face },
        Element::Plane(p) => Target::Plane(*p),
        Element::Body(_) | Element::Mesh(_) | Element::Axes(_) => return None,
    })
}

/// The minimum distance between two elements, with the closest points.
pub fn distance(a: &Element, b: &Element) -> Option<Closest> {
    measure::closest(&target(a)?, &target(b)?)
}

/// What Measure Between reports for two elements.
pub fn between(a: &Element, b: &Element) -> Report {
    between_with(
        a,
        b,
        crate::units::NumberFormat::metric(crate::command::READING_DECIMALS),
    )
}

/// [`between`] with `d` decimals in the label drawn in the view (Options).
pub fn between_with(a: &Element, b: &Element, decimals: crate::units::NumberFormat) -> Report {
    match distance(a, b) {
        Some(c) => between_report(c, angle(a, b), decimals),
        None => Report {
            rows: vec![info("f_m_note", "m_not_available")],
            overlay: Overlay::default(),
        },
    }
}

/// The unbounded element `e` lies on, as Measure Between takes it in the
/// "Any geometry, infinite" mode: a point stays a point; a straight edge,
/// sketch line or reference line is its infinite line; a circle or arc is
/// its centre; a planar face or a plane is its infinite plane; a
/// cylindrical or conical face is its axis; a spherical face is its centre.
/// `None` for what has no such geometry (other curves and faces, bodies):
/// it is measured as it is bounded.
pub fn infinite(e: &Element) -> Option<Unbounded> {
    Some(match e {
        Element::Point(p) => Unbounded::Point(*p),
        Element::Curve { curve, range } => match curve {
            Curve::Line(l) => Unbounded::Line {
                origin: curve.eval(0.5 * (range[0] + range[1])),
                dir: l.dir,
            },
            Curve::Circle(c) => Unbounded::Point(c.center),
            _ => return None,
        },
        Element::Plane(p) => Unbounded::Plane(*p),
        Element::Face { solid, face } => {
            let f = solid.faces.get(*face)?;
            // A point of the face's boundary: where the closest points are
            // put when many pairs are closest (parallel axes or planes).
            let on_face = f
                .loops
                .first()
                .and_then(|l| l.first())
                .and_then(|ce| solid.edges.get(ce.edge))
                .map(|e| e.curve.eval(e.t0));
            match f.surface {
                Surface::Plane(p) => Unbounded::Plane(Plane {
                    origin: on_face.unwrap_or(p.origin),
                    ..p
                }),
                Surface::Cylinder(c) => Unbounded::Line {
                    origin: on_face
                        .map_or(c.frame.origin, |q| on_axis(c.frame.origin, c.frame.z, q)),
                    dir: c.frame.z,
                },
                Surface::Cone(c) => Unbounded::Line {
                    origin: on_face
                        .map_or(c.frame.origin, |q| on_axis(c.frame.origin, c.frame.z, q)),
                    dir: c.frame.z,
                },
                Surface::Sphere(s) => Unbounded::Point(s.frame.origin),
                _ => return None,
            }
        }
        Element::Body(_) | Element::Mesh(_) | Element::Axes(_) => return None,
    })
}

/// An unbounded element as a measured element (for a pair whose other
/// element has no unbounded geometry): a line becomes a segment
/// [`AXIS_HALF_LENGTH`] each way from its origin.
fn bounded(u: Unbounded) -> Element {
    match u {
        Unbounded::Point(p) => Element::Point(p),
        Unbounded::Plane(p) => Element::Plane(p),
        Unbounded::Line { origin, dir } => Element::Curve {
            curve: Curve::Line(Line {
                origin,
                dir: dir.normalize(),
            }),
            range: [-AXIS_HALF_LENGTH, AXIS_HALF_LENGTH],
        },
    }
}

fn unbounded_direction(u: &Unbounded) -> Option<Direction> {
    match u {
        Unbounded::Point(_) => None,
        Unbounded::Line { dir, .. } => Some(Direction::Line(*dir)),
        Unbounded::Plane(p) => Some(Direction::Plane(p.normal())),
    }
}

/// What Measure Between reports for two elements, each taken in its
/// selection mode (`selection[0]` for `a`), with `decimals` in the view's
/// label. Two unbounded elements are measured in closed form; an unbounded
/// line against an element that has no unbounded geometry, or is taken as
/// it is bounded, is measured as a segment [`AXIS_HALF_LENGTH`] each way.
pub fn between_in(
    selection: [Selection; 2],
    a: &Element,
    b: &Element,
    decimals: crate::units::NumberFormat,
) -> Report {
    if selection == [Selection::Any; 2] {
        return between_with(a, b, decimals);
    }
    // Points and plane features are unbounded in either mode.
    let taken = |selection: Selection, e: &Element| match (selection, e) {
        (Selection::Infinite, _) | (Selection::Any, Element::Point(_) | Element::Plane(_)) => {
            infinite(e)
        }
        // A centre or middle is a point by now (`refine`).
        _ => None,
    };
    match (taken(selection[0], a), taken(selection[1], b)) {
        (Some(ua), Some(ub)) => match measure::closest_unbounded(&ua, &ub) {
            Some(c) => between_report(
                c,
                unbounded_direction(&ua)
                    .zip(unbounded_direction(&ub))
                    .and_then(|(x, y)| angle_of(x, y)),
                decimals,
            ),
            None => between_with(a, b, decimals),
        },
        (ua, ub) => {
            let a = ua.map_or_else(|| a.clone(), bounded);
            let b = ub.map_or_else(|| b.clone(), bounded);
            between_with(&a, &b, decimals)
        }
    }
}

/// The rows and the drawing of a Measure Between result.
fn between_report(c: Closest, angle: Option<f64>, decimals: crate::units::NumberFormat) -> Report {
    let d = reading("f_m_distance", c.distance, Unit::Length, c.exact);
    let mut rows = vec![d];
    if let Some(angle) = angle {
        rows.push(reading("f_m_angle", angle, Unit::Angle, true));
    }
    let delta = c.b - c.a;
    rows.push(reading("f_m_dx", delta.x, Unit::Length, c.exact));
    rows.push(reading("f_m_dy", delta.y, Unit::Length, c.exact));
    rows.push(reading("f_m_dz", delta.z, Unit::Length, c.exact));
    rows.push(point("f_m_point_1", c.a, c.exact));
    rows.push(point("f_m_point_2", c.b, c.exact));
    if c.distance <= kangal_kernel::tol::LINEAR {
        rows.push(info("f_m_note", "m_intersect"));
    }
    rows.push(accuracy(c.exact));
    let overlay = Overlay {
        handles: Vec::new(),
        points: vec![c.a, c.b],
        lines: if c.distance > 0.0 {
            vec![[c.a, c.b]]
        } else {
            Vec::new()
        },
        labels: vec![(
            0.5 * (c.a + c.b),
            rows[0].value.reading_text_in(&decimals).unwrap_or_default(),
        )],
        curves: Vec::new(),
        ..Default::default()
    };
    Report { rows, overlay }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};

    fn value(r: &Report, key: &str) -> FieldValue {
        r.rows
            .iter()
            .find(|f| f.key == key)
            .unwrap_or_else(|| panic!("no {key} in {:?}", r.rows))
            .value
    }

    fn num(r: &Report, key: &str) -> (f64, bool) {
        match value(r, key) {
            FieldValue::Reading { value, approx, .. } => (value, approx),
            other => panic!("{key}: {other:?}"),
        }
    }

    fn kind(r: &Report) -> &'static str {
        match value(r, "f_m_kind") {
            FieldValue::Info(k) => k,
            other => panic!("{other:?}"),
        }
    }

    #[track_caller]
    fn exact(r: &Report, key: &str, expected: f64) {
        let (v, approx) = num(r, key);
        assert!(!approx, "{key} is approximate");
        assert!(
            (v - expected).abs() <= 1e-9 * (1.0 + expected.abs()),
            "{key}: {v} vs {expected}"
        );
    }

    fn face_of(s: &Solid, f: fn(&Surface) -> bool) -> Element {
        let face = (0..s.faces.len())
            .find(|&i| f(&s.faces[i].surface))
            .unwrap();
        Element::Face {
            solid: s.clone(),
            face,
        }
    }

    #[test]
    fn every_kind_of_element_has_its_readings() {
        let point = item(&Element::Point(DVec3::new(1.0, 2.0, 3.0)));
        assert_eq!(kind(&point), "m_kind_vertex");
        assert_eq!(
            value(&point, "f_m_coordinates").reading_text().unwrap(),
            "(1, 2, 3)"
        );

        let line = item(&Element::Curve {
            curve: Curve::Line(Line::through(DVec3::ZERO, DVec3::new(3.0, 4.0, 0.0))),
            range: [0.0, 5.0],
        });
        assert_eq!(kind(&line), "m_kind_line");
        exact(&line, "f_m_length", 5.0);
        assert_eq!(
            value(&line, "f_m_direction").reading_text().unwrap(),
            "(0.6, 0.8, 0)"
        );

        let circle = Curve::Circle(Circle {
            center: DVec3::new(0.0, 0.0, 4.0),
            x: DVec3::X,
            y: DVec3::Y,
            radius: 10.0,
        });
        let full = item(&Element::Curve {
            curve: circle.clone(),
            range: [0.0, TAU],
        });
        assert_eq!(kind(&full), "m_kind_circle");
        exact(&full, "f_m_radius", 10.0);
        exact(&full, "f_m_diameter", 20.0);
        exact(&full, "f_m_length", TAU * 10.0);
        let arc = item(&Element::Curve {
            curve: circle,
            range: [1.0, 2.5],
        });
        assert_eq!(kind(&arc), "m_kind_arc");
        exact(&arc, "f_m_arc_angle", 1.5);
        exact(&arc, "f_m_length", 15.0);

        let ellipse = item(&Element::Curve {
            curve: Curve::Ellipse(kangal_kernel::curve::Ellipse {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                a: 3.0,
                b: 2.0,
            }),
            range: [0.0, TAU],
        });
        assert_eq!(kind(&ellipse), "m_kind_ellipse");
        let (len, approx) = num(&ellipse, "f_m_length");
        assert!(approx && (len - 15.865_439_589_290_59).abs() < 1e-9);
        assert_eq!(
            value(&ellipse, "f_m_accuracy"),
            FieldValue::Info("m_numeric")
        );

        let f = Frame::WORLD;
        let bx = make_box(&f, 80.0, 50.0, 20.0).unwrap();
        let top = item(&face_of(
            &bx,
            |s| matches!(s, Surface::Plane(p) if p.origin.z > 10.0),
        ));
        assert_eq!(kind(&top), "m_kind_plane");
        exact(&top, "f_m_area", 4000.0);
        exact(&top, "f_m_perimeter", 260.0);
        assert_eq!(
            value(&top, "f_m_area_center").reading_text().unwrap(),
            "(40, 25, 20)"
        );
        assert_eq!(
            value(&top, "f_m_normal").reading_text().unwrap(),
            "(0, 0, 1)"
        );

        let cyl = make_cylinder(&f, 10.0, 20.0).unwrap();
        let side = item(&face_of(&cyl, |s| matches!(s, Surface::Cylinder(_))));
        assert_eq!(kind(&side), "m_kind_cylinder");
        exact(&side, "f_m_radius", 10.0);
        exact(&side, "f_m_area", TAU * 10.0 * 20.0);
        assert_eq!(
            value(&side, "f_m_axis").reading_text().unwrap(),
            "(0, 0, 1)"
        );

        let cone = make_cone(&f, 3.0, 1.0, 4.0).unwrap();
        let c = item(&face_of(&cone, |s| matches!(s, Surface::Cone(_))));
        assert_eq!(kind(&c), "m_kind_cone");
        exact(&c, "f_m_half_angle", (2.0f64 / 4.0).atan());
        exact(&c, "f_m_area", std::f64::consts::PI * 4.0 * 20f64.sqrt());

        let sphere = make_sphere(&f, 2.0).unwrap();
        let s = item(&face_of(&sphere, |s| matches!(s, Surface::Sphere(_))));
        assert_eq!(kind(&s), "m_kind_sphere");
        exact(&s, "f_m_radius", 2.0);
        exact(&s, "f_m_area", 16.0 * std::f64::consts::PI);

        let torus = make_torus(&f, 5.0, 1.0).unwrap();
        let t = item(&face_of(&torus, |s| matches!(s, Surface::Torus(_))));
        assert_eq!(kind(&t), "m_kind_torus");
        exact(&t, "f_m_major_radius", 5.0);
        exact(&t, "f_m_minor_radius", 1.0);

        let body = item(&Element::Body(bx));
        assert_eq!(kind(&body), "m_kind_body");
        exact(&body, "f_m_volume", 80_000.0);
        exact(&body, "f_m_surface_area", 2.0 * (4000.0 + 1600.0 + 1000.0));
        assert_eq!(
            value(&body, "f_m_cog").reading_text().unwrap(),
            "(40, 25, 10)"
        );
        assert_eq!(value(&body, "f_m_accuracy"), FieldValue::Info("m_exact"));
    }

    #[test]
    fn between_reports_distance_angle_and_components() {
        let p = |o: DVec3, n: DVec3| Plane {
            origin: o,
            x: n.any_orthonormal_vector(),
            y: n.cross(n.any_orthonormal_vector()),
        };
        let a = Element::Plane(p(DVec3::ZERO, DVec3::Z));
        let b = Element::Point(DVec3::new(3.0, 4.0, 12.0));
        let r = between(&a, &b);
        exact(&r, "f_m_distance", 12.0);
        exact(&r, "f_m_dz", 12.0);
        exact(&r, "f_m_dx", 0.0);
        assert!(r.rows.iter().all(|f| f.key != "f_m_angle"));
        assert_eq!(r.overlay.points.len(), 2);
        assert_eq!(r.overlay.lines.len(), 1);
        assert_eq!(r.overlay.labels[0].1, "12 mm");

        // A line at 30 degrees to the plane.
        let dir = DVec3::new(30f64.to_radians().cos(), 0.0, 30f64.to_radians().sin());
        let line = Element::Curve {
            curve: Curve::Line(Line {
                origin: DVec3::new(0.0, 0.0, 1.0),
                dir,
            }),
            range: [0.0, 10.0],
        };
        let r = between(&line, &a);
        exact(&r, "f_m_angle", 30f64.to_radians());
        exact(&r, "f_m_distance", 1.0);
        // Two planes at 45 degrees cross: distance 0, angle 45.
        let c = Element::Plane(p(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0).normalize()));
        let r = between(&a, &c);
        exact(&r, "f_m_distance", 0.0);
        exact(&r, "f_m_angle", 45f64.to_radians());
        assert_eq!(value(&r, "f_m_note"), FieldValue::Info("m_intersect"));
        // A body is not measured between.
        let bx = make_box(&Frame::WORLD, 1.0, 1.0, 1.0).unwrap();
        let r = between(&Element::Body(bx), &a);
        assert_eq!(value(&r, "f_m_note"), FieldValue::Info("m_not_available"));
    }
}
