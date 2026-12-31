// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that take curves, surfaces and bodies apart and put surfaces right
//! (artisan-core.md §18): pieces, near, copied faces, untrim, healing, invert
//! and the cylinder surface. Each calls the operation of the command.

use crate::artisan_geometry::{shape_of, Shape};
use crate::artisan_nodes::{
    input_shape, list, list_shapes, node, num, opt, port, set_shape, shape,
};
use crate::artisan_solids::{choice, face_ids};
use crate::i18n::{tr, Lang};
use crate::shaping::{nearest_cell, untrimmed};
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef, OptionSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::body::{extract_faces, surface_patch};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::geom::Frame;
use kangal_kernel::gsd_ops::Continuity;
use kangal_kernel::heal::{heal_with, HealSpec};
use kangal_kernel::measure::{closest, Target};
use kangal_kernel::sew::{disassemble, Cell};
use kangal_kernel::surface::{Cylinder, Surface};
use kangal_kernel::tol;
use std::f64::consts::TAU;

const LAID: [GeometryKind; 2] = [GeometryKind::Curve, GeometryKind::Surface];

fn cells_of(c: &Call, single: bool) -> Result<Vec<Cell>, String> {
    input_shape(c, 0, &LAID, |s| {
        disassemble(&s.solid, single).map_err(|e| format!("it does not come apart: {e}"))
    })
}

fn pieces(c: &mut Call) -> Result<(), String> {
    let cells = cells_of(c, c.option_bool("single"))?;
    let made: Result<Vec<Value>, String> = cells
        .into_iter()
        .map(|x| Ok(Shape::of_body(x.body)?.into_value()))
        .collect();
    c.set_list(0, made?);
    Ok(())
}

/// How far `p` is from a point or from a curve, surface or body.
fn away(to: &Value, p: DVec3) -> f64 {
    if let Value::Point(q) = to {
        return q.distance(p);
    }
    let Some(s) = shape_of(to) else {
        return f64::INFINITY;
    };
    let from = Target::Point(p);
    let curves = s.solid.edges.iter().filter_map(|e| {
        let curve = e.curve.clone();
        let range = [e.t0, e.t1];
        closest(&Target::Curve { curve, range }, &from)
    });
    let faces = (0..s.solid.faces.len()).filter_map(|face| {
        let solid = &s.solid;
        closest(&Target::Face { solid, face }, &from)
    });
    curves
        .chain(faces)
        .map(|found| found.distance)
        .fold(f64::INFINITY, f64::min)
}

fn near(c: &mut Call) -> Result<(), String> {
    let cells = cells_of(c, false)?;
    let to = c.list(1);
    if to.is_empty() {
        return Err("a point, curve, surface or body to be near to is needed".into());
    }
    let to_all = |p: DVec3| to.iter().map(|v| away(v, p)).fold(f64::INFINITY, f64::min);
    let furthest = c.option_bool("furthest");
    let pick = nearest_cell(&cells, to_all, furthest).ok_or("the element has no piece")?;
    let kept = cells.into_iter().nth(pick).map(|x| x.body);
    set_shape(
        c,
        0,
        Shape::of_body(kept.ok_or("the element has no piece")?),
    )
}

fn copied_faces(c: &mut Call) -> Result<(), String> {
    let kinds = [GeometryKind::Surface, GeometryKind::Body];
    let solid = input_shape(c, 0, &kinds, |s| Ok(s.solid.clone()))?;
    let mut faces = face_ids(c, 1, &solid)?;
    if c.option_bool("others") {
        faces = (0..solid.faces.len())
            .filter(|f| !faces.contains(f))
            .collect();
    }
    if faces.is_empty() {
        c.warn("no face to copy");
        return Ok(());
    }
    let made = extract_faces(&solid, &faces).map_err(|e| format!("the faces: {e}"))?;
    set_shape(c, 0, Shape::of_body(made.sheet))
}

fn untrim(c: &mut Call) -> Result<(), String> {
    let kinds = [GeometryKind::Surface, GeometryKind::Body];
    let solid = input_shape(c, 0, &kinds, |s| Ok(s.solid.clone()))?;
    let mut faces = face_ids(c, 1, &solid)?;
    if faces.is_empty() {
        faces = (0..solid.faces.len()).collect();
    }
    let given = faces.iter().map(|f| (&solid, *f));
    let made = untrimmed(given, c.option_bool("holes_only"))
        .map_err(|f| tr(Lang::En, f.key).to_owned())?;
    set_shape(c, 0, Shape::of_body(made))
}

fn healing(c: &mut Call) -> Result<(), String> {
    let given = list_shapes(c, 0)?;
    if given.is_empty() {
        c.warn("no surface to heal");
        return Ok(());
    }
    let parts: Vec<&Solid> = given.iter().map(|g| &shape(g).solid).collect();
    let spec = HealSpec {
        distance: c.num(1)?,
        tangency_angle: c.num(2)?,
        continuity: choice(
            c,
            "continuity",
            &[
                ("point", Continuity::Point),
                ("tangent", Continuity::Tangent),
            ],
        )?,
        ..HealSpec::default()
    };
    let made = heal_with(&parts, &spec).map_err(|e| format!("no healing: {e}"))?;
    let report = &made.report;
    if !report.open.is_empty() {
        let n = report.open.len();
        c.warn(format!(
            "{n} free edges come near another one but are not joined"
        ));
    }
    if !report.left.is_empty() {
        let n = report.left.len();
        c.warn(format!("{n} edges could not be made smooth"));
    }
    c.set(1, num(report.moved));
    set_shape(c, 0, Shape::of_body(made.joined.body))
}

fn invert(c: &mut Call) -> Result<(), String> {
    let mut solid = input_shape(c, 0, &LAID, |s| Ok(s.solid.clone()))?;
    if solid.kind() == Some(BodyKind::Wire) {
        solid.invert_wire();
    } else {
        solid.invert_faces();
    }
    set_shape(c, 0, Shape::of_body(solid))
}

fn cylinder(c: &mut Call) -> Result<(), String> {
    let (origin, axis) = (c.vec3(0)?, c.vec3(1)?);
    let (radius, first, second) = (c.num(2)?, c.num(3)?, c.num(4)?);
    let axis = axis.try_normalize().ok_or("the direction has no length")?;
    if !radius.is_finite() || radius <= tol::LINEAR {
        return Err(format!("the radius must be above zero (it is {radius})"));
    }
    if !(first + second).is_finite() || first + second <= tol::LINEAR {
        return Err("the two lengths together must be above zero".into());
    }
    let hint = if axis.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let frame = Frame::new(origin, axis, hint).ok_or("the direction cannot be used")?;
    let surface = Surface::Cylinder(Cylinder { frame, radius });
    let made = surface_patch(&surface, [0.0, TAU], [-second, first])
        .map_err(|e| format!("no cylinder: {e}"))?;
    set_shape(c, 0, Shape::of_body(made))
}

// ---- The registry ----

fn yes_no(name: &'static str, summary: &'static str) -> OptionSpec {
    opt(name, Value::Bool(false), summary)
}

fn apart_nodes() -> Vec<NodeDef> {
    let given = || port("geometry", T::Geometry, "The curve or surface.");
    vec![
        node(
            "geometry.pieces@1",
            "Pieces",
            Group::Topology,
            "Takes a curve or surface apart into the pieces that hang together, as Disassemble does.",
            vec![given()],
            vec![list("pieces", T::Geometry, "The pieces.")],
            vec![yes_no("single", "Every curve or face on its own.")],
            pieces,
        ),
        node(
            "geometry.near@1",
            "Near",
            Group::Topology,
            "Keeps the piece of a curve or surface that is nearest to something else.",
            vec![
                given(),
                list("to", T::Any, "Points, curves, surfaces or bodies to be near to."),
            ],
            vec![port("geometry", T::Geometry, "The kept piece.")],
            vec![yes_no("furthest", "Keep the piece furthest away instead.")],
            near,
        ),
        node(
            "surface.faces@1",
            "Copy faces",
            Group::Surfaces,
            "Copies faces of a body or surface into one surface, as Extract does.",
            vec![
                port("geometry", T::Geometry, "The body or surface."),
                list("faces", T::Integer, "The indices of the faces."),
            ],
            vec![port("surface", T::Surface, "The copied faces.")],
            vec![yes_no("others", "Copy all the other faces instead.")],
            copied_faces,
        ),
    ]
}

fn repair_nodes() -> Vec<NodeDef> {
    let length = |name, v: f64, summary| port(name, T::Number, summary).default(num(v));
    vec![
        node(
            "surface.untrim@1",
            "Untrim",
            Group::Surfaces,
            "Gives faces back without their borders, or without their holes only.",
            vec![
                port("geometry", T::Geometry, "The surface or body."),
                list(
                    "faces",
                    T::Integer,
                    "The indices of the faces (none: every face).",
                )
                .optional(),
            ],
            vec![port(
                "surface",
                T::Surface,
                "The whole faces, side by side.",
            )],
            vec![yes_no(
                "holes_only",
                "Close the holes and keep the outer border.",
            )],
            untrim,
        ),
        node(
            "surface.heal@1",
            "Healing",
            Group::Surfaces,
            "Joins surfaces and closes the gaps between them, or smooths the edges they meet at.",
            vec![
                list("surfaces", T::Surface, "The surfaces."),
                length(
                    "gap",
                    kangal_kernel::sew::MERGE_DISTANCE,
                    "Gaps up to this are closed, in mm.",
                ),
                length(
                    "angle",
                    0.5f64.to_radians(),
                    "Edges up to this angle are smoothed, in radians.",
                ),
            ],
            vec![
                port("surface", T::Surface, "The healed surface."),
                port("moved", T::Number, "The most a face moved, in mm."),
            ],
            vec![opt(
                "continuity",
                Value::Text("point".into()),
                "What is put right: point (gaps) or tangent (edges too).",
            )],
            healing,
        ),
        node(
            "geometry.invert@1",
            "Invert",
            Group::Surfaces,
            "Lets a curve run the other way, or a surface show its other side.",
            vec![port("geometry", T::Geometry, "The curve or surface.")],
            vec![port("geometry", T::Geometry, "The same, inverted.")],
            vec![],
            invert,
        ),
        node(
            "surface.cylinder@1",
            "Cylinder",
            Group::Surfaces,
            "Lays a round tube surface about a line, open at both ends.",
            vec![
                port("point", T::Point, "A point on the axis.").default(Value::Point(DVec3::ZERO)),
                port("direction", T::Vector, "Along the axis.").default(Value::Vector(DVec3::Z)),
                length("radius", 10.0, "The radius."),
                length("length", 20.0, "How far it goes along the direction."),
                length("second", 0.0, "How far it goes the other way."),
            ],
            vec![port("surface", T::Surface, "The cylinder.")],
            vec![],
            cylinder,
        ),
    ]
}

/// The blocks of this file, for the part's registry.
pub fn piece_nodes() -> Vec<NodeDef> {
    let mut out = apart_nodes();
    out.extend(repair_nodes());
    out
}
