// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks of the wireframe and surface tools (artisan-core.md §18): helix,
//! spiral, spine, polygon, ellipse, curves of a face; surfaces turned,
//! filled, netted and offset, and a surface thickened to a body. Each calls
//! the operation of the command of the same name.

use crate::artisan_geometry::{pieces, Profile, Shape};
use crate::artisan_nodes::{
    chained_pieces, input_shape, kplane, list, list_shapes, node, num, opt, port, set_shape, shape,
    xy,
};
use crate::artisan_solids::face_ids;
use crate::artisan_surfaces::{chain_of, surface_error};
use crate::gsd_curve::{GsdHelix, HelixType};
use crate::i18n::{tr, Lang};
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Frame;
use kangal_kernel::gsd_ops::{offset_sheet, FaceOffset};
use kangal_kernel::gsd_surface as gsd;
use kangal_kernel::gsd_wire::{self as wire, SpiralSpec};
use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;
use std::f64::consts::TAU;
use std::sync::Arc;

const SURFACE: [GeometryKind; 1] = [GeometryKind::Surface];

fn set_curve(c: &mut Call, pieces: &[Piece]) -> Result<(), String> {
    set_shape(c, 0, Shape::of_pieces(pieces))
}

fn set_surface(c: &mut Call, sheet: Solid) -> Result<(), String> {
    set_shape(c, 0, Shape::new(GeometryKind::Surface, sheet, None))
}

// ---- Curves ----

fn helix(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let radius = c.num(1)?;
    let def = GsdHelix {
        kind: HelixType::HeightPitch,
        height: c.num(2)?,
        pitch: c.num(3)?,
        taper: c.num(4)?.abs(),
        inward: c.num(4)? < 0.0,
        clockwise: c.option_bool("clockwise"),
        ..GsdHelix::default()
    };
    let start = plane.point(DVec2::new(radius, 0.0), 0.0);
    let curve = crate::gsd_curve::coil(&def, start, plane.origin, plane.normal())
        .map_err(|e| tr(Lang::En, e.key).to_owned())?;
    let range = curve.domain();
    set_curve(c, &[(Curve::Bspline(Arc::new(curve)), range)])
}

fn spiral(c: &mut Call) -> Result<(), String> {
    let spec = SpiralSpec {
        plane: kplane(&c.plane(0)?)?,
        start_radius: c.num(1)?,
        end_radius: c.num(2)?,
        sweep: c.num(3)? * TAU,
        start_angle: 0.0,
        clockwise: c.option_bool("clockwise"),
    };
    let piece = wire::spiral(&spec).map_err(|e| format!("no spiral: {e}"))?;
    set_curve(c, &[piece])
}

fn spine(c: &mut Call) -> Result<(), String> {
    let mut stations = Vec::new();
    for v in c.list(0) {
        if let Value::Plane(p) = v {
            let station = crate::gsd_wire::crossing(stations.last(), p.origin, p.normal());
            stations.push(station);
        }
    }
    let piece = wire::spine(&stations).map_err(|e| format!("no spine: {e}"))?;
    set_curve(c, &[piece])
}

fn polygon(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let (radius, sides) = (c.num(1)?, c.int(2)?);
    if !(3..=1000).contains(&sides) || radius <= tol::LINEAR {
        return Err("a polygon has 3 to 1000 sides and a radius above zero".into());
    }
    // Inscribed by its corners, or by the middles of its sides.
    let half = TAU / 2.0 / sides as f64;
    let radius = if c.option_bool("across_flats") {
        radius / half.cos()
    } else {
        radius
    };
    let corner = |k: i64| DVec2::from_angle(2.0 * half * (k % sides) as f64) * radius;
    let curves = (0..sides)
        .map(|k| Curve2::Line {
            a: corner(k),
            b: corner(k + 1),
        })
        .collect();
    set_shape(c, 0, Shape::of_profile(Profile { plane, curves }))
}

fn ellipse(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let (a, b) = (c.num(1)?, c.num(2)?);
    if a.min(b) <= tol::LINEAR || !(a * b).is_finite() {
        return Err("both radii must be above zero".into());
    }
    let curve = if (a - b).abs() <= tol::LINEAR {
        Curve2::Circle {
            center: DVec2::ZERO,
            radius: a,
        }
    } else {
        Curve2::Ellipse {
            center: DVec2::ZERO,
            major: DVec2::X * a,
            minor: b,
            arc: None,
        }
    };
    let curves = vec![curve];
    set_shape(c, 0, Shape::of_profile(Profile { plane, curves }))
}

/// The face whose surface lies nearest to `p`.
fn nearest_face(solid: &Solid, p: DVec3) -> Option<usize> {
    let away = |f: &usize| {
        let s = &solid.faces[*f].surface;
        s.eval(s.project(p)).distance(p)
    };
    (0..solid.faces.len()).min_by(|a, b| away(a).total_cmp(&away(b)))
}

fn iso(c: &mut Call) -> Result<(), String> {
    let at = c.vec3(1)?;
    let chosen = c.list(2);
    let along_v = c.option_bool("other_way");
    let found = input_shape(c, 0, &[GeometryKind::Surface, GeometryKind::Body], |s| {
        let face = match chosen.first() {
            Some(_) => face_ids(c, 2, &s.solid)?.first().copied(),
            None => nearest_face(&s.solid, at),
        };
        let face = face.ok_or("the surface has no face")?;
        wire::isoparametric(&s.solid, face, at, along_v).map_err(|e| format!("no curve: {e}"))
    })?;
    set_curve(c, &found)
}

fn boundary(c: &mut Call) -> Result<(), String> {
    let found: Vec<Piece> = input_shape(c, 0, &SURFACE, |s| {
        let edges = kangal_kernel::wireframe::boundary(&s.solid, None, false)
            .map_err(|e| format!("no boundary: {e}"))?;
        let piece = |e: &usize| {
            let e = &s.solid.edges[*e];
            (e.curve.clone(), [e.t0, e.t1])
        };
        Ok(edges.iter().map(piece).collect())
    })?;
    set_curve(c, &found)
}

// ---- Surfaces ----

fn revolve(c: &mut Call) -> Result<(), String> {
    let (origin, axis) = (c.vec3(1)?, c.vec3(2)?);
    let angle = crate::artisan_nodes::turn_at_most(c, 3)?.clamp(-TAU, TAU);
    let profile = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        Ok(chained_pieces(&s.solid))
    })?;
    let (sheet, _) = gsd::revolve_curves(&profile, origin, axis, 0.0, angle)
        .map_err(|e| format!("no surface: {e}"))?;
    set_surface(c, sheet)
}

fn sphere(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let frame = Frame {
        origin: plane.origin,
        x: plane.x,
        y: plane.y,
        z: plane.normal(),
    };
    let ball = kangal_kernel::primitive::make_sphere(&frame, c.num(1)?)
        .map_err(|e| format!("no sphere: {e}"))?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, ball, None))
}

fn fill(c: &mut Call) -> Result<(), String> {
    // Several curves that meet are one boundary.
    let edges: Vec<Piece> = list_shapes(c, 0)?
        .iter()
        .flat_map(|g| pieces(&shape(g).solid))
        .collect();
    let boundary = gsd::chain(&edges).map_err(|e| surface_error("boundary", e))?;
    let sheet = gsd::fill(&boundary).map_err(|e| surface_error("fill", e))?;
    set_surface(c, sheet)
}

fn network(c: &mut Call) -> Result<(), String> {
    let family = |c: &Call, i: usize| -> Result<Vec<gsd::Chain>, String> {
        let chain = |g: &kangal_artisan::Geometry| gsd::chain(&chained_pieces(&shape(g).solid));
        let all: Result<Vec<_>, _> = list_shapes(c, i)?.iter().map(chain).collect();
        all.map_err(|e| surface_error("network", e))
    };
    let (us, vs) = (family(c, 0)?, family(c, 1)?);
    let sheet = gsd::network(&us, &vs).map_err(|e| surface_error("network", e))?;
    set_surface(c, sheet)
}

fn sections(c: &mut Call) -> Result<(), String> {
    let mut all = Vec::new();
    for g in list_shapes(c, 0)? {
        let chain = gsd::chain(&chained_pieces(&shape(&g).solid));
        all.push(gsd::SectionInput {
            chain: chain.map_err(|e| surface_error("section", e))?,
            closing: None,
            reversed: false,
        });
    }
    let sheet = gsd::multi_sections(&all, kangal_kernel::bspline::Coupling::Ratio)
        .map_err(|e| surface_error("surface", e))?;
    set_surface(c, sheet)
}

fn sweep_line(c: &mut Call) -> Result<(), String> {
    let (a, b) = (chain_of(c, 0)?, chain_of(c, 1)?);
    let sheet = gsd::sweep_line(&a, &b).map_err(|e| surface_error("surface", e))?;
    set_surface(c, sheet)
}

fn offset(c: &mut Call) -> Result<(), String> {
    let by = c.num(1)?;
    let sheet = input_shape(c, 0, &SURFACE, |s| {
        let offsets = vec![FaceOffset::Constant(by); s.solid.faces.len()];
        let made = offset_sheet(&s.solid, &offsets, None);
        made.map(|m| m.sheet).map_err(|e| format!("no offset: {e}"))
    })?;
    set_surface(c, sheet)
}

fn thicken(c: &mut Call) -> Result<(), String> {
    let (front, back) = (c.num(1)?, c.num(2)?);
    let solid = input_shape(c, 0, &SURFACE, |s| {
        kangal_kernel::surface_solid::thicken(&s.solid, front, back)
            .map(|t| t.solid)
            .map_err(|e| format!("no body: {e}"))
    })?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, solid, None))
}

// ---- The registry ----

fn length(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

fn plane() -> PortSpec {
    port("plane", T::Plane, "The plane; its origin is the middle.").default(xy())
}

fn clockwise() -> kangal_artisan::node::OptionSpec {
    opt("clockwise", Value::Bool(false), "Turn the other way.")
}

fn curve_nodes() -> Vec<NodeDef> {
    let g = Group::Curves;
    let out = |summary| vec![port("curve", T::Curve, summary)];
    vec![
        node(
            "curve.helix@1",
            "Helix",
            g,
            "Winds a curve round the normal of a plane.",
            vec![
                plane(),
                length("radius", 10.0, "The radius at the start."),
                length("height", 30.0, "The height."),
                length("pitch", 10.0, "The rise in one turn."),
                length("taper", 0.0, "The angle it widens by, in radians; below zero it narrows."),
            ],
            out("The helix."),
            vec![clockwise()],
            helix,
        ),
        node(
            "curve.spiral@1",
            "Spiral",
            g,
            "Winds a flat curve from one radius to another.",
            vec![
                plane(),
                length("start", 5.0, "The radius at the start."),
                length("end", 30.0, "The radius at the end."),
                length("turns", 3.0, "How many turns."),
            ],
            out("The spiral."),
            vec![clockwise()],
            spiral,
        ),
        node(
            "curve.spine@1",
            "Spine",
            g,
            "Makes the smooth curve that passes square through planes.",
            vec![list("planes", T::Plane, "The planes, in order.")],
            out("The spine."),
            vec![],
            spine,
        ),
        node(
            "curve.polygon@1",
            "Polygon",
            g,
            "Makes a regular polygon.",
            vec![
                plane(),
                length("radius", 10.0, "From the middle to a corner."),
                port("sides", T::Integer, "How many sides.").default(Value::Integer(6)),
            ],
            out("The polygon."),
            vec![opt(
                "across_flats",
                Value::Bool(false),
                "The radius goes to the middle of a side instead.",
            )],
            polygon,
        ),
        node(
            "curve.ellipse@1",
            "Ellipse",
            g,
            "Makes an ellipse along the axes of a plane.",
            vec![
                plane(),
                length("x_radius", 20.0, "The radius along the x axis."),
                length("y_radius", 10.0, "The radius along the y axis."),
            ],
            out("The ellipse."),
            vec![],
            ellipse,
        ),
        node(
            "curve.iso@1",
            "Curve of a face",
            g,
            "Makes the curve of a face through a point along which one parameter of the face stays the same.",
            vec![
                port("surface", T::Geometry, "The surface or body."),
                port("point", T::Point, "The point; the nearest one of the face counts.")
                    .default(Value::Point(DVec3::ZERO)),
                list("face", T::Integer, "The index of the face (none: the one nearest to the point).")
                    .optional(),
            ],
            out("The curve."),
            vec![opt(
                "other_way",
                Value::Bool(false),
                "Take the curve that crosses it.",
            )],
            iso,
        ),
        node(
            "curve.boundary@1",
            "Boundary",
            g,
            "Gives the free edges of a surface.",
            vec![port("surface", T::Surface, "The surface.")],
            out("Its boundary."),
            vec![],
            boundary,
        ),
    ]
}

fn surface_nodes() -> Vec<NodeDef> {
    let g = Group::Surfaces;
    let out = || vec![port("surface", T::Surface, "The surface.")];
    let given = || port("surface", T::Surface, "The surface.");
    vec![
        node(
            "surface.revolve@1",
            "Revolved surface",
            g,
            "Turns a curve about an axis into a surface.",
            vec![
                port("curve", T::Curve, "The curve."),
                port("origin", T::Point, "A point of the axis.").default(Value::Point(DVec3::ZERO)),
                port("direction", T::Vector, "The direction of the axis.")
                    .default(Value::Vector(DVec3::Z)),
                length(
                    "angle",
                    TAU,
                    "The angle, in radians; a whole turn by default.",
                ),
            ],
            out(),
            vec![],
            revolve,
        ),
        node(
            "surface.fill@1",
            "Fill",
            g,
            "Closes a boundary of curves with a surface.",
            vec![list(
                "boundary",
                T::Curve,
                "Curves that meet end to end and close.",
            )],
            out(),
            vec![],
            fill,
        ),
        node(
            "surface.sections@1",
            "Surface through sections",
            g,
            "Lays a surface through curves, one after the other.",
            vec![list(
                "sections",
                T::Curve,
                "The curves, in order; all open or all closed.",
            )],
            out(),
            vec![],
            sections,
        ),
        node(
            "surface.between@1",
            "Surface between curves",
            g,
            "Joins two curves by straight lines.",
            vec![
                port("a", T::Curve, "The first curve."),
                port("b", T::Curve, "The second curve."),
            ],
            out(),
            vec![],
            sweep_line,
        ),
        node(
            "surface.network@1",
            "Curve network",
            g,
            "Lays a surface over a net of curves in two directions.",
            vec![
                list("first", T::Curve, "The curves in one direction."),
                list("second", T::Curve, "The curves that cross them."),
            ],
            out(),
            vec![],
            network,
        ),
        node(
            "surface.offset@1",
            "Offset surface",
            g,
            "Makes the surface at a distance from another.",
            vec![
                given(),
                length("distance", 5.0, "The distance along the normal."),
            ],
            out(),
            vec![],
            offset,
        ),
        node(
            "surface.thicken@1",
            "Thicken",
            Group::Solids,
            "Gives a surface a thickness and makes it a body.",
            vec![
                given(),
                length("front", 2.0, "The thickness along the normal."),
                length("back", 0.0, "The thickness against it."),
            ],
            vec![port("body", T::Body, "The body.")],
            vec![],
            thicken,
        ),
        node(
            "solid.sphere@1",
            "Sphere",
            Group::Solids,
            "Makes a ball.",
            vec![plane(), length("radius", 10.0, "The radius.")],
            vec![port("body", T::Body, "The ball.")],
            vec![],
            sphere,
        ),
    ]
}

/// The blocks of the wireframe and surface tools, for the part's registry.
pub fn shape_nodes() -> Vec<NodeDef> {
    let mut out = curve_nodes();
    out.extend(surface_nodes());
    out
}
