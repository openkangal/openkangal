// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that cut, join and extend geometry (artisan-core.md §18): split,
//! plane section, join, extrapolate, parallel on a surface, sew, faces
//! removed, extreme point, a move from plane to plane, scaling along axes.
//! Each calls the operation of the command of the same name.

use crate::artisan_geometry::{pieces, Shape};
use crate::artisan_nodes::{
    chained_pieces, eplane, input_shape, kplane, list, list_shapes, node, num, opt, port,
    set_shape, shape, xy, ALL,
};
use crate::artisan_solids::{body_in, choice, face_ids, set_body};
use crate::parallel::parallel_on_face;
use crate::reference::plane_between;
use crate::transformation::affinity_steps;
use glam::{DMat3, DVec3};
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::boolean::split::{
    plane_cutter, split, split_curve, split_wire, Keep, SplitError, WirePieces,
};
use kangal_kernel::brep::{EdgeId, Solid};
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_ops::{
    extrapolate_curve, extrapolate_sheet, Bending, Continuity, ExtrapolateSpec, Extremities, Limit,
};
use kangal_kernel::gsd_wire::{extremum, Elements};
use kangal_kernel::sew::{join, JoinOptions};
use kangal_kernel::transform::Transform;
use kangal_kernel::wireframe::{self, Piece, Target};

const CURVE: [GeometryKind; 1] = [GeometryKind::Curve];
const SURFACE: [GeometryKind; 1] = [GeometryKind::Surface];
const FACED: [GeometryKind; 2] = [GeometryKind::Surface, GeometryKind::Body];

/// The pieces of a cut curve without the edges they come from.
fn cut_pieces(found: WirePieces) -> Vec<Piece> {
    found.into_iter().map(|(c, r, _)| (c, r)).collect()
}

// ---- Split and section ----

/// The part of `s` on one side of the cutter; None when there is nothing.
fn side(s: &Shape, cutter: &Solid, keep: Keep) -> Result<Option<Shape>, String> {
    let made = if s.kind == GeometryKind::Curve {
        split_wire(&s.solid, cutter, keep).map(|w| Shape::of_pieces(&cut_pieces(w)))
    } else {
        split(&s.solid, cutter, keep).map(|x| Shape::new(s.kind, x.body, None))
    };
    match made {
        Ok(shape) => shape.map(Some),
        Err(SplitError::Empty) => Ok(None),
        Err(e) => Err(format!("no split: {e}")),
    }
}

/// The sheet on input 2, else a sheet in the plane on input 1 that reaches
/// past `s`.
fn cutter(c: &Call, s: &Shape) -> Result<Solid, String> {
    let given = list_shapes(c, 2)?;
    if let Some(g) = given.first() {
        return Ok(shape(g).solid.clone());
    }
    let plane = kplane(&c.plane(1)?)?;
    plane_cutter(plane.origin, plane.normal(), &s.solid)
        .ok_or_else(|| "the plane has no direction".into())
}

fn split_node(c: &mut Call) -> Result<(), String> {
    let parts = input_shape(c, 0, &ALL, |s| {
        let cutter = cutter(c, s)?;
        Ok([
            side(s, &cutter, Keep::Front)?,
            side(s, &cutter, Keep::Back)?,
        ])
    })?;
    for (o, part) in parts.into_iter().enumerate() {
        c.set_list(o, part.into_iter().map(Shape::into_value).collect());
    }
    Ok(())
}

fn split_at(c: &mut Call) -> Result<(), String> {
    let mut points = Vec::new();
    for v in c.list(1) {
        match v {
            Value::Point(p) => points.push(p),
            v => return Err(format!("a point is needed, not a {}", v.ty().name())),
        }
    }
    let parts = input_shape(c, 0, &CURVE, |s| {
        let part = |other| {
            let found = split_curve(&s.solid, &[], &points, other);
            let found = found.map_err(|e| format!("no split: {e}"))?;
            Shape::of_pieces(&cut_pieces(found))
        };
        Ok([part(false)?, part(true)?])
    })?;
    for (o, part) in parts.into_iter().enumerate() {
        c.set(o, part.into_value());
    }
    Ok(())
}

fn section(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(1)?)?;
    let found = input_shape(c, 0, &FACED, |s| {
        wireframe::section(&wireframe::faces_of(&s.solid), &[Target::Plane(plane)])
            .map_err(|e| format!("no section: {e}"))
    })?;
    if found.curves.is_empty() {
        c.warn("the plane only touches it: there is no curve");
        return Ok(());
    }
    set_shape(c, 0, Shape::of_pieces(&found.curves))
}

// ---- Join, extend, run beside ----

fn join_node(c: &mut Call) -> Result<(), String> {
    let given = list_shapes(c, 0)?;
    let parts: Vec<&Solid> = given.iter().map(|g| &shape(g).solid).collect();
    let options = JoinOptions {
        distance: c.num(1)?,
        connexity: c.option_bool("connected"),
        ..JoinOptions::default()
    };
    let made = join(&parts, &options).map_err(|e| format!("no join: {e}"))?;
    set_shape(c, 0, Shape::of_body(made.body))
}

/// The free edge of `sheet` nearest to `p`.
fn nearest_free_edge(sheet: &Solid, p: DVec3) -> Option<EdgeId> {
    let away = |e: &EdgeId| {
        let edge = &sheet.edges[*e];
        let t = edge.curve.project_in(p, edge.t0, edge.t1);
        edge.eval(t).distance(p)
    };
    let free = sheet.free_edges();
    free.into_iter().min_by(|a, b| away(a).total_cmp(&away(b)))
}

fn extrapolate(c: &mut Call) -> Result<(), String> {
    let (near, length) = (c.vec3(1)?, c.num(2)?);
    let spec = ExtrapolateSpec {
        limit: Limit::Length(length),
        continuity: choice(
            c,
            "continuity",
            &[
                ("tangent", Continuity::Tangent),
                ("curvature", Continuity::Curvature),
            ],
        )?,
        bending: Bending::Even,
        extremities: Extremities::Tangent,
        assemble: c.option_bool("join"),
    };
    let made = input_shape(c, 0, &[GeometryKind::Curve, GeometryKind::Surface], |s| {
        let made = if s.kind == GeometryKind::Curve {
            extrapolate_curve(&s.solid, near, &spec)
        } else {
            let edge = nearest_free_edge(&s.solid, near)
                .ok_or("the surface is closed: it has no edge to go on from")?;
            extrapolate_sheet(&s.solid, &[edge], &spec)
        };
        made.map_err(|e| format!("not extended: {e}"))
    })?;
    set_shape(c, 0, Shape::of_body(made.body))
}

fn parallel(c: &mut Call) -> Result<(), String> {
    let (by, face) = (c.num(2)?, c.int(3)?);
    let geodesic = c.option_bool("geodesic");
    let curve = input_shape(c, 0, &CURVE, |s| Ok(chained_pieces(&s.solid)))?;
    let found = input_shape(c, 1, &FACED, |s| {
        let face = usize::try_from(face)
            .ok()
            .and_then(|f| s.solid.faces.get(f))
            .ok_or_else(|| format!("the faces are counted 0 to {}", s.solid.faces.len() - 1))?;
        parallel_on_face(&curve, face, by, geodesic).map_err(|e| format!("no parallel: {e}"))
    })?;
    set_shape(c, 0, Shape::of_pieces(&found))
}

// ---- Bodies ----

fn sew(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let keep = if c.option_bool("other_side") {
        Keep::Back
    } else {
        Keep::Front
    };
    let made = input_shape(c, 1, &SURFACE, |s| {
        kangal_kernel::sew_surface::sew_surface(&body, &s.solid, keep)
            .map_err(|e| format!("not sewn: {e}"))
    })?;
    set_body(c, made.solid)
}

fn remove_faces(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let faces = face_ids(c, 1, &body)?;
    if faces.is_empty() {
        return Err("name the faces to remove by their index".into());
    }
    let made = kangal_kernel::defeature::remove_faces(&body, &faces)
        .map_err(|e| format!("the faces stay: {e}"))?;
    set_body(c, made.solid)
}

// ---- Points and planes ----

fn extreme(c: &mut Call) -> Result<(), String> {
    // Ties along the first direction are broken by the other two.
    let directions = [(c.vec3(1)?, true), (c.vec3(2)?, true), (c.vec3(3)?, true)];
    let found = input_shape(c, 0, &ALL, |s| {
        let mut elements = Elements::default();
        if s.kind == GeometryKind::Curve {
            elements.curves = pieces(&s.solid);
        } else {
            elements.faces = (0..s.solid.faces.len()).map(|f| (&s.solid, f)).collect();
        }
        extremum(&elements, &directions).map_err(|e| format!("no extreme point: {e}"))
    })?;
    c.set(0, Value::Point(found));
    Ok(())
}

fn between(c: &mut Call) -> Result<(), String> {
    let (a, b) = (kplane(&c.plane(0)?)?, kplane(&c.plane(1)?)?);
    let made = plane_between(&a, &b, c.num(2)?);
    c.set(0, Value::Plane(eplane(&made)));
    Ok(())
}

// ---- Transforms ----

/// The motion that carries plane `a` onto plane `b`.
fn from_to(a: &Plane, b: &Plane) -> Option<Transform> {
    let axes = |p: &Plane| DMat3::from_cols(p.x, p.y, p.normal());
    let turn = axes(b) * axes(a).transpose();
    Transform::from_parts(turn, b.origin - turn * a.origin)
}

fn orient(c: &mut Call) -> Result<(), String> {
    let (a, b) = (kplane(&c.plane(1)?)?, kplane(&c.plane(2)?)?);
    let t = from_to(&a, &b).ok_or("the planes have no square axes")?;
    let made = input_shape(c, 0, &ALL, |s| s.transformed(&t));
    set_shape(c, 0, made)
}

fn stretch(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(1)?)?;
    let ratios = [c.num(2)?, c.num(3)?, c.num(4)?];
    let axes = (plane.origin, [plane.x, plane.y, plane.normal()]);
    let steps =
        affinity_steps(&axes, ratios).map_err(|_| "every ratio must be above zero".to_owned())?;
    let made = input_shape(c, 0, &ALL, |s| {
        let mut solid = s.solid.clone();
        for step in &steps {
            solid = solid
                .scaled(step)
                .map_err(|e| format!("it cannot be stretched: {e}"))?;
        }
        Shape::of_body(solid)
    });
    set_shape(c, 0, made)
}

// ---- The registry ----

fn number(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

fn plane(name: &'static str, summary: &'static str) -> PortSpec {
    port(name, T::Plane, summary).default(xy())
}

fn direction(name: &'static str, v: DVec3, summary: &'static str) -> PortSpec {
    port(name, T::Vector, summary).default(Value::Vector(v))
}

fn geometry(summary: &'static str) -> PortSpec {
    port("geometry", T::Geometry, summary)
}

fn yes_no(name: &'static str, on: bool, summary: &'static str) -> kangal_artisan::node::OptionSpec {
    opt(name, Value::Bool(on), summary)
}

fn curve_nodes() -> Vec<NodeDef> {
    let g = Group::Curves;
    let part = |name, summary| port(name, T::Curve, summary);
    vec![
        node(
            "curve.split_at@1",
            "Split curve",
            g,
            "Cuts a curve at points that lie on it.",
            vec![
                part("curve", "The curve."),
                list("points", T::Point, "The points."),
            ],
            vec![
                part("start", "From its start to the first point."),
                part("end", "From the last point to its end."),
            ],
            vec![],
            split_at,
        ),
        node(
            "geometry.section@1",
            "Plane section",
            g,
            "Gives the curve in which a plane cuts a surface or body.",
            vec![
                geometry("The surface or body."),
                plane("plane", "The cutting plane."),
            ],
            vec![part("curve", "The section.")],
            vec![],
            section,
        ),
        node(
            "curve.parallel@1",
            "Parallel on surface",
            g,
            "Makes the curve that runs beside another on a face.",
            vec![
                part("curve", "The curve, on the face."),
                port("surface", T::Geometry, "The surface or body."),
                number(
                    "distance",
                    5.0,
                    "The distance; below zero to the other side.",
                ),
                port("face", T::Integer, "The index of the face.").default(Value::Integer(0)),
            ],
            vec![part("curve", "The parallel.")],
            vec![yes_no(
                "geodesic",
                true,
                "Measure the distance along the face, not straight.",
            )],
            parallel,
        ),
        node(
            "geometry.extrapolate@1",
            "Extrapolate",
            g,
            "Makes a curve or surface longer at the end or edge nearest to a point.",
            vec![
                geometry("The curve or surface."),
                port("near", T::Point, "The point that chooses the end.")
                    .default(Value::Point(DVec3::ZERO)),
                number("length", 10.0, "How far it goes on."),
            ],
            vec![geometry("The longer one.")],
            vec![
                opt(
                    "continuity",
                    Value::Text("tangent".into()),
                    "How it goes on: tangent or curvature.",
                ),
                yes_no("join", true, "Give the whole, not only what is new."),
            ],
            extrapolate,
        ),
    ]
}

fn cut_nodes() -> Vec<NodeDef> {
    let body = |summary| port("body", T::Body, summary);
    vec![
        node(
            "geometry.split@1",
            "Split",
            Group::Solids,
            "Cuts a body, surface or curve in two by a plane or a surface.",
            vec![
                geometry("What is cut."),
                plane("plane", "The cutting plane."),
                list("surface", T::Surface, "A surface to cut with instead of the plane.")
                    .optional(),
            ],
            vec![
                port("front", T::Geometry, "The side the normal points to."),
                port("back", T::Geometry, "The other side."),
            ],
            vec![],
            split_node,
        ),
        node(
            "geometry.join@1",
            "Join",
            Group::Surfaces,
            "Makes one of surfaces, or curves, that meet.",
            vec![
                list("parts", T::Geometry, "The surfaces or the curves."),
                number("distance", 0.001, "Gaps up to this are closed."),
            ],
            vec![geometry("The whole.")],
            vec![yes_no("connected", true, "Refuse parts that do not meet.")],
            join_node,
        ),
        node(
            "solid.sew@1",
            "Sew surface",
            Group::Solids,
            "Makes a surface a part of the skin of a body: material is added or taken away up to it.",
            vec![
                body("The body."),
                port("surface", T::Surface, "The surface."),
            ],
            vec![body("The body.")],
            vec![yes_no("other_side", false, "Keep the other side of the surface.")],
            sew,
        ),
        node(
            "solid.remove_faces@1",
            "Remove faces",
            Group::Solids,
            "Takes faces away and closes the body by its other faces.",
            vec![
                body("The body."),
                list("faces", T::Integer, "The indices of the faces."),
            ],
            vec![body("The body.")],
            vec![],
            remove_faces,
        ),
    ]
}

fn place_nodes() -> Vec<NodeDef> {
    vec![
        node(
            "geometry.extremum@1",
            "Extreme point",
            Group::Vectors,
            "Finds the point of geometry that is farthest along a direction.",
            vec![
                geometry("The curve, surface or body."),
                direction("direction", DVec3::Z, "The direction."),
                direction("second", DVec3::X, "Decides between points as far."),
                direction("third", DVec3::Y, "Decides after the second."),
            ],
            vec![port("point", T::Point, "The point.")],
            vec![],
            extreme,
        ),
        node(
            "plane.between@1",
            "Plane between",
            Group::Vectors,
            "Makes the plane between two planes.",
            vec![
                plane("a", "The first plane."),
                plane("b", "The second plane."),
                number(
                    "ratio",
                    0.5,
                    "How far from the first to the second, 0 to 1.",
                ),
            ],
            vec![port("plane", T::Plane, "The plane.")],
            vec![],
            between,
        ),
        node(
            "transform.orient@1",
            "Plane to plane",
            Group::Transform,
            "Moves geometry as one plane is laid on another.",
            vec![
                geometry("The geometry."),
                plane("from", "The plane it lies in."),
                plane("to", "The plane it goes to."),
            ],
            vec![geometry("The geometry in its new place.")],
            vec![],
            orient,
        ),
        node(
            "transform.stretch@1",
            "Scale by axis",
            Group::Transform,
            "Scales geometry by a ratio of its own along each axis of a plane.",
            vec![
                geometry("The geometry."),
                plane("plane", "Its origin stays; its axes are the directions."),
                number("x", 1.0, "The ratio along the x axis."),
                number("y", 1.0, "The ratio along the y axis."),
                number("z", 1.0, "The ratio along the normal."),
            ],
            vec![geometry("The scaled geometry.")],
            vec![],
            stretch,
        ),
    ]
}

/// The blocks that cut, join and extend, for the part's registry.
pub fn cut_and_join_nodes() -> Vec<NodeDef> {
    let mut out = curve_nodes();
    out.extend(cut_nodes());
    out.extend(place_nodes());
    out
}
