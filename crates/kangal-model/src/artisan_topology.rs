// SPDX-License-Identifier: AGPL-3.0-or-later
//! Topology and intersection nodes of Artisan (artisan-core.md §13): the
//! faces, edges and vertices of a body as lists, edges chosen by a filter,
//! fillets and chamfers on edges by index, and where curves and surfaces
//! meet. Each wraps the kernel function the matching part tool uses.

use crate::artisan_geometry::{self as geo, Shape};
use crate::artisan_nodes::{input_shape, list, node, num, opt, port, ALL};
use crate::artisan_solids::choice;
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::edge_filter::{edges_of, EdgeKind};
use kangal_kernel::face_grid::FaceGrid;
use kangal_kernel::intersect::curve_curve_in;
use kangal_kernel::tol;
use kangal_kernel::wireframe::{self as kw, Piece, Target};

/// Points closer than this are one point.
const SAME_POINT: f64 = 1e-6;

fn push_distinct(out: &mut Vec<DVec3>, p: DVec3) {
    if !out.iter().any(|q| q.distance(p) <= SAME_POINT) {
        out.push(p);
    }
}

fn points(v: Vec<DVec3>) -> Vec<Value> {
    v.into_iter().map(Value::Point).collect()
}

// ---- Faces, edges, vertices ----

fn faces(c: &mut Call) -> Result<(), String> {
    let solid = input_shape(c, 0, &[GeometryKind::Surface, GeometryKind::Body], |s| {
        Ok(s.solid.clone())
    })?;
    let (mut out, mut centres, mut normals, mut areas) = (vec![], vec![], vec![], vec![]);
    for f in 0..solid.faces.len() {
        if c.cancelled() {
            return Ok(());
        }
        let sheet = kangal_kernel::body::extract_faces(&solid, &[f])
            .map_err(|e| format!("face {f} cannot be taken out: {e}"))?;
        out.push(Shape::new(GeometryKind::Surface, sheet.sheet, None)?.into_value());
        let props = kangal_kernel::measure::face_properties(&solid, f)
            .ok_or_else(|| format!("face {f} cannot be measured"))?;
        let grid = FaceGrid::new(&solid, f).map_err(|e| format!("face {f}: {e}"))?;
        let uv = grid.uv_of(props.centroid);
        centres.push(Value::Point(props.centroid));
        normals.push(Value::Vector(grid.normal(uv)));
        areas.push(Value::Number(props.area));
    }
    c.set_list(0, out);
    c.set_list(1, centres);
    c.set_list(2, normals);
    c.set_list(3, areas);
    Ok(())
}

fn edges(c: &mut Call) -> Result<(), String> {
    let solid = input_shape(c, 0, &ALL, |s| Ok(s.solid.clone()))?;
    let along = c.vec3(1)?;
    let kind = choice(
        c,
        "type",
        &[
            ("all", EdgeKind::Any),
            ("line", EdgeKind::Line),
            ("circle", EdgeKind::Circle),
            ("other", EdgeKind::Other),
        ],
    )?;
    let (mut out, mut idx, mut mids, mut lengths) = (vec![], vec![], vec![], vec![]);
    for i in edges_of(&solid, kind, along) {
        let e = &solid.edges[i];
        let piece: Piece = (e.curve.clone(), [e.t0, e.t1]);
        let s = Shape::of_pieces(std::slice::from_ref(&piece))?;
        lengths.push(Value::Number(geo::length(&s.solid)));
        out.push(s.into_value());
        idx.push(Value::Integer(i as i64));
        mids.push(Value::Point(e.curve.eval(0.5 * (e.t0 + e.t1))));
    }
    c.set_list(0, out);
    c.set_list(1, idx);
    c.set_list(2, mids);
    c.set_list(3, lengths);
    Ok(())
}

fn vertices(c: &mut Call) -> Result<(), String> {
    let pts = input_shape(c, 0, &ALL, |s| Ok(s.solid.vertices.clone()))?;
    c.set_list(0, points(pts));
    Ok(())
}

// ---- Fillet and chamfer ----

/// The edge indices on input `i`, checked against `solid`: sharp edges of
/// the body, each once.
pub(crate) fn edge_ids(c: &Call, i: usize, solid: &Solid) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for v in c.list(i) {
        let k = match v {
            Value::Integer(k) => k,
            Value::Number(x) if x.fract() == 0.0 => x as i64,
            v => {
                return Err(format!(
                    "an edge is given by its index, not by {}",
                    v.ty().name()
                ))
            }
        };
        if k < 0 || k as usize >= solid.edges.len() {
            return Err(format!(
                "there is no edge {k}: the body has {} edges (0 to {})",
                solid.edges.len(),
                solid.edges.len().saturating_sub(1)
            ));
        }
        if solid.edges[k as usize].seam {
            return Err(format!("edge {k} is a seam, not a sharp edge"));
        }
        if !out.contains(&(k as usize)) {
            out.push(k as usize);
        }
    }
    Ok(out)
}

fn fillet(c: &mut Call) -> Result<(), String> {
    let solid = input_shape(c, 0, &[GeometryKind::Body], |s| Ok(s.solid.clone()))?;
    let ids = edge_ids(c, 1, &solid)?;
    let r = c.num(2)?;
    if !r.is_finite() || r <= tol::LINEAR {
        return Err(format!("the radius must be above zero (it is {r})"));
    }
    if ids.is_empty() {
        c.warn("no edge to fillet; the body is passed on as it is");
        let g = c.geometry(0)?;
        c.set(0, Value::Geometry(g));
        return Ok(());
    }
    let made =
        kangal_kernel::fillet::fillet(&solid, &ids, r).map_err(|e| format!("no fillet: {e}"))?;
    c.set(
        0,
        Shape::new(GeometryKind::Body, made.solid, None)?.into_value(),
    );
    Ok(())
}

fn chamfer(c: &mut Call) -> Result<(), String> {
    let solid = input_shape(c, 0, &[GeometryKind::Body], |s| Ok(s.solid.clone()))?;
    let ids = edge_ids(c, 1, &solid)?;
    let l = c.num(2)?;
    if !l.is_finite() || l <= tol::LINEAR {
        return Err(format!("the length must be above zero (it is {l})"));
    }
    if ids.is_empty() {
        c.warn("no edge to chamfer; the body is passed on as it is");
        let g = c.geometry(0)?;
        c.set(0, Value::Geometry(g));
        return Ok(());
    }
    let second = c.num(3)?;
    let spec = kangal_kernel::chamfer::ChamferSpec {
        reversed: c.option_bool("other_side"),
        ..kangal_kernel::chamfer::ChamferSpec::lengths(l, if second > 0.0 { second } else { l })
    };
    let made = kangal_kernel::chamfer::chamfer(&solid, &ids, &spec)
        .map_err(|e| format!("no chamfer: {e}"))?;
    c.set(
        0,
        Shape::new(GeometryKind::Body, made.solid, None)?.into_value(),
    );
    Ok(())
}

// ---- Intersections ----

fn curve_curve(c: &mut Call) -> Result<(), String> {
    let a = input_shape(c, 0, &[GeometryKind::Curve], |s| Ok(geo::pieces(&s.solid)))?;
    let b = input_shape(c, 1, &[GeometryKind::Curve], |s| Ok(geo::pieces(&s.solid)))?;
    let mut out = Vec::new();
    let mut overlap = false;
    for (ca, ra) in &a {
        for (cb, rb) in &b {
            if c.cancelled() {
                return Ok(());
            }
            let r = curve_curve_in(ca, *ra, cb, *rb)
                .map_err(|e| format!("the curves cannot be intersected: {e}"))?;
            for h in r.hits {
                push_distinct(&mut out, h.point);
            }
            overlap |= !r.overlaps.is_empty();
        }
    }
    if overlap {
        c.warn("the curves overlap along a stretch; only the points where they cross are given");
    }
    if out.is_empty() {
        c.warn("the curves do not meet");
    }
    c.set_list(0, points(out));
    Ok(())
}

/// The curve of a section's pieces (nothing when there are none).
fn section_curve(c: &mut Call, o: usize, curves: &[Piece]) -> Result<(), String> {
    if !curves.is_empty() {
        c.set(o, Shape::of_pieces(curves)?.into_value());
    }
    Ok(())
}

fn targets_of(s: &Shape) -> Vec<Target<'_>> {
    kw::faces_of(&s.solid)
}

fn curve_surface(c: &mut Call) -> Result<(), String> {
    let pieces = input_shape(c, 0, &[GeometryKind::Curve], |s| Ok(geo::pieces(&s.solid)))?;
    let onto = c.geometry(1)?;
    let s = onto
        .downcast::<Shape>()
        .ok_or("the surface was not made by this part")?;
    if s.kind == GeometryKind::Curve {
        return Err("input 'surface' needs a surface or a body, not a curve".into());
    }
    let section = match kw::curve_section(&pieces, &targets_of(s)) {
        Ok(x) => x,
        Err(kw::WireError::NoResult) => {
            c.warn("the curve does not meet the surface");
            return Ok(());
        }
        Err(e) => return Err(format!("no intersection: {e}")),
    };
    c.set_list(0, points(section.points));
    section_curve(c, 1, &section.curves)
}

/// The surface or body of geometry input `name`.
fn surface_of<'g>(g: &'g kangal_artisan::Geometry, name: &str) -> Result<&'g Shape, String> {
    let s = g
        .downcast::<Shape>()
        .ok_or_else(|| format!("'{name}' was not made by this part"))?;
    if s.kind == GeometryKind::Curve {
        return Err(format!("'{name}' needs a surface or a body, not a curve"));
    }
    Ok(s)
}

fn surface_surface(c: &mut Call) -> Result<(), String> {
    let ga = c.geometry(0)?;
    let gb = c.geometry(1)?;
    let (a, b) = (surface_of(&ga, "a")?, surface_of(&gb, "b")?);
    let section = match kw::section(&targets_of(a), &targets_of(b)) {
        Ok(x) => x,
        Err(kw::WireError::NoResult) => {
            c.warn("the surfaces do not meet");
            return Ok(());
        }
        Err(e) => return Err(format!("no intersection: {e}")),
    };
    section_curve(c, 0, &section.curves)?;
    c.set_list(1, points(section.points));
    Ok(())
}

/// The topology and intersection nodes, for the part's registry.
pub fn topology_nodes() -> Vec<NodeDef> {
    let (to, so) = (Group::Topology, Group::Solids);
    let body_in = || port("body", T::Body, "The body.");
    let edges_in = || {
        list(
            "edges",
            T::Integer,
            "The indices of the edges (from Edges of body).",
        )
    };
    vec![
        node(
            "body.faces@1",
            "Faces of body",
            to,
            "Gives the faces of a surface or body, in order, each as a surface of its own, with its centre, outward normal there and area.",
            vec![port("geometry", T::Geometry, "The surface or body.")],
            vec![
                list("faces", T::Surface, "Each face as a surface; its place in the list is its index."),
                list("centres", T::Point, "The centre of area of each face."),
                list("normals", T::Vector, "The outward unit normal at each face's centre."),
                list("areas", T::Number, "The area of each face, in mm²."),
            ],
            vec![],
            faces,
        ),
        node(
            "body.edges@1",
            "Edges of body",
            to,
            "Gives the edges of a curve, surface or body as curves with their indices (for Fillet and Chamfer), midpoints and lengths; a type and a direction choose among them, as a selection filter does.",
            vec![
                port("geometry", T::Geometry, "The curve, surface or body."),
                port("parallel", T::Vector, "Keep only lines along this direction and circles about it; zero keeps all.")
                    .default(Value::Vector(DVec3::ZERO)),
            ],
            vec![
                list("edges", T::Curve, "The chosen edges, as curves."),
                list("indices", T::Integer, "The index of each chosen edge in the body."),
                list("midpoints", T::Point, "The point halfway along each edge."),
                list("lengths", T::Number, "The length of each edge, in mm."),
            ],
            vec![opt(
                "type",
                Value::Text("all".into()),
                "all, or only line, circle or other (spline and general) edges.",
            )],
            edges,
        ),
        node(
            "body.vertices@1",
            "Vertices of body",
            to,
            "Gives the vertices of a curve, surface or body as points, in order.",
            vec![port("geometry", T::Geometry, "The curve, surface or body.")],
            vec![list("points", T::Point, "The vertices.")],
            vec![],
            vertices,
        ),
        node(
            "solid.fillet@1",
            "Fillet edges",
            so,
            "Rounds edges of a body by index with a constant radius, as an Edge Fillet does; edges tangent to them follow.",
            vec![
                body_in(),
                edges_in(),
                port("radius", T::Number, "The radius, in mm.").default(num(2.0)),
            ],
            vec![port("body", T::Body, "The filleted body.")],
            vec![],
            fillet,
        ),
        node(
            "solid.chamfer@1",
            "Chamfer edges",
            so,
            "Bevels edges of a body by index with one length on both faces or one for each, as a Chamfer does; edges tangent to them follow.",
            vec![
                body_in(),
                edges_in(),
                port("length", T::Number, "The length on each face, in mm.").default(num(1.0)),
                port(
                    "second",
                    T::Number,
                    "Another length on the second face, in mm (0: the same).",
                )
                .default(num(0.0)),
            ],
            vec![port("body", T::Body, "The chamfered body.")],
            vec![kangal_artisan::node::OptionSpec {
                name: "other_side",
                default: Value::Bool(false),
                summary: "Exchange the faces the two lengths lie on.",
            }],
            chamfer,
        ),
        node(
            "intersect.curve_curve@1",
            "Curve | curve",
            to,
            "Gives the points where two curves meet or cross.",
            vec![
                port("a", T::Curve, "The first curve."),
                port("b", T::Curve, "The second curve."),
            ],
            vec![list("points", T::Point, "Where they meet.")],
            vec![],
            curve_curve,
        ),
        node(
            "intersect.curve_surface@1",
            "Curve | surface",
            to,
            "Gives the points where a curve passes through a surface or the faces of a body, and the stretches where it lies on them, as the Intersection tool does.",
            vec![
                port("curve", T::Curve, "The curve."),
                port("surface", T::Geometry, "The surface or body."),
            ],
            vec![
                list("points", T::Point, "Where the curve passes through."),
                port("curve", T::Curve, "The stretches of the curve on the faces (nothing when none)."),
            ],
            vec![],
            curve_surface,
        ),
        node(
            "intersect.surface_surface@1",
            "Surface | surface",
            to,
            "Gives the curve where two surfaces or bodies' faces meet, trimmed to the faces, as the Intersection tool does.",
            vec![
                port("a", T::Geometry, "The first surface or body."),
                port("b", T::Geometry, "The second surface or body."),
            ],
            vec![
                port("curve", T::Curve, "The intersection curve."),
                list("points", T::Point, "Points where the faces only touch."),
            ],
            vec![],
            surface_surface,
        ),
    ]
}
