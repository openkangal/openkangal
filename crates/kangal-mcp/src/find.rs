// SPDX-License-Identifier: AGPL-3.0-or-later
//! `find_subs`: the faces, edges and vertices of a body (in a product or an
//! analysis: of all its solids, `find/search.rs`; of a drawing: the lines of
//! its views, `find/drawn.rs`) that match filters (kind, surface or curve type, normal or axis, radius, position, owning
//! feature, adjacency), with their names and a short geometric description
//! (docs/design/mcp.md §4, "find_subs").
//!
//! It reads the same data as `list_subs` (`state::surface_json`,
//! `state::curve_json`, `state::face_extent` on the display triangles of
//! `state::face_tris`), but builds rows only for the matches: the cheap
//! filters (kind, type, direction, radius, feature, adjacency) run first, and
//! a face's area and centre are computed only when a position filter or a
//! returned row needs them.

pub mod drawn;
mod row;
mod search;

pub use search::find_subs;

use kangal_core::build::Shape;
use kangal_core::kernel::brep::{Curve, Edge, Face, Surface};
use kangal_core::kernel::geom::Tri;
use kangal_core::naming::SubRef;
use kangal_core::DVec3;
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The surface types a face filter names (`type`).
pub const SURFACE_TYPES: &[&str] = &[
    "plane",
    "cylinder",
    "cone",
    "sphere",
    "torus",
    "extruded_spline",
    "swept",
    "bspline",
];

/// The curve types an edge filter names (`type`).
pub const CURVE_TYPES: &[&str] = &[
    "line",
    "circle",
    "ellipse",
    "intersection",
    "bspline",
    "spline",
];

/// Default angle between a face's normal or axis and the one asked for
/// (degrees).
pub const ANGLE_TOLERANCE: f64 = 1.0;

/// Default difference between a radius and the one asked for (mm).
pub const RADIUS_TOLERANCE: f64 = 1e-3;

fn surface_type(face: &Face) -> &'static str {
    match face.surface {
        Surface::Plane(_) => "plane",
        Surface::Cylinder(_) => "cylinder",
        Surface::Cone(_) => "cone",
        Surface::Sphere(_) => "sphere",
        Surface::Torus(_) => "torus",
        Surface::Extrusion(_) => "extruded_spline",
        Surface::Sweep(_) => "swept",
        Surface::Bspline(_) => "bspline",
    }
}

fn curve_type(edge: &Edge) -> &'static str {
    match edge.curve {
        Curve::Line(_) => "line",
        Curve::Circle(_) => "circle",
        Curve::Ellipse(_) => "ellipse",
        Curve::Intersection(_) => "intersection",
        Curve::Bspline(_) => "bspline",
        Curve::Spline(_) => "spline",
    }
}

/// A planar face's outward normal.
fn face_normal(face: &Face) -> Option<DVec3> {
    face.plane().map(|p| p.normal())
}

/// The axis of a face of revolution or extrusion (either sense).
fn face_axis(face: &Face) -> Option<DVec3> {
    match &face.surface {
        Surface::Cylinder(c) => Some(c.frame.z),
        Surface::Cone(c) => Some(c.frame.z),
        Surface::Torus(t) => Some(t.frame.z),
        Surface::Extrusion(x) => Some(x.frame.z),
        _ => None,
    }
}

/// The radius a face is filtered by: a cylinder's, a cone's at its origin,
/// a sphere's, a torus's minor radius (a fillet's radius).
fn face_radius(face: &Face) -> Option<f64> {
    match &face.surface {
        Surface::Cylinder(c) => Some(c.radius),
        Surface::Cone(c) => Some(c.radius),
        Surface::Sphere(s) => Some(s.radius),
        Surface::Torus(t) => Some(t.minor),
        _ => None,
    }
}

/// A straight edge's direction, a circle's or ellipse's axis (either sense).
fn edge_axis(edge: &Edge) -> Option<DVec3> {
    match &edge.curve {
        Curve::Line(l) => Some(l.dir),
        Curve::Circle(c) => Some(c.normal()),
        Curve::Ellipse(e) => Some(e.normal()),
        _ => None,
    }
}

fn edge_radius(edge: &Edge) -> Option<f64> {
    match &edge.curve {
        Curve::Circle(c) => Some(c.radius),
        _ => None,
    }
}

fn edge_middle(edge: &Edge) -> DVec3 {
    edge.eval(0.5 * (edge.t0 + edge.t1))
}

/// The distance from `p` to triangle `t` (Ericson, Real-Time Collision
/// Detection, 5.1.5).
fn triangle_distance(p: DVec3, t: &Tri) -> f64 {
    let [a, b, c] = t.p;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return p.distance(a);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return p.distance(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return p.distance(a + ab * v);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return p.distance(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return p.distance(a + ac * w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return p.distance(b + (c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    p.distance(a + ab * v + ac * w)
}

/// The distance from `p` to an edge: the curve's closest point when it lies
/// on the edge, else the nearest of the ends and 32 points along it.
fn edge_distance(p: DVec3, edge: &Edge) -> f64 {
    let mut best = f64::INFINITY;
    for k in 0..=32 {
        let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / 32.0;
        best = best.min(p.distance(edge.eval(t)));
    }
    // A closed curve's parameter may come a turn off the edge's range.
    let t = edge.curve.project(p);
    let tau = std::f64::consts::TAU;
    for t in [t, t + tau, t - tau] {
        if t >= edge.t0 && t <= edge.t1 {
            best = best.min(p.distance(edge.eval(t)));
        }
    }
    best
}

/// What a query asks for, from the tool's arguments.
struct Query {
    /// Face, edge, vertex.
    kinds: [bool; 3],
    types: Option<Vec<String>>,
    normal: Option<DVec3>,
    axis: Option<DVec3>,
    /// The cosine of the angle tolerance.
    cos_tol: f64,
    radius: Option<(f64, f64)>,
    within: Option<(DVec3, DVec3)>,
    near: Option<DVec3>,
    limit: Option<usize>,
}

fn number(args: &Args, key: &str) -> Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite())
            .map(Some)
            .ok_or_else(|| format!("'{key}' must be a number")),
    }
}

fn point3(v: &Value, key: &str) -> Result<DVec3, String> {
    let p: Option<Vec<f64>> = match v {
        Value::Array(a) => a.iter().map(Value::as_f64).collect(),
        Value::Object(o) => ["x", "y", "z"]
            .iter()
            .map(|k| o.get(*k).and_then(Value::as_f64))
            .collect(),
        _ => None,
    };
    match p {
        Some(p) if p.len() == 3 && p.iter().all(|c| c.is_finite()) => {
            Ok(DVec3::new(p[0], p[1], p[2]))
        }
        _ => Err(format!("'{key}' must be [x, y, z]")),
    }
}

fn direction(args: &Args, key: &str) -> Result<Option<DVec3>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let d = point3(v, key)?;
            d.try_normalize()
                .map(Some)
                .ok_or_else(|| format!("'{key}' must not be the zero vector"))
        }
    }
}

fn query(args: &Args) -> Result<Query, String> {
    let mut kinds = match args.get("kind").and_then(Value::as_str) {
        None => [true; 3],
        Some("face") => [true, false, false],
        Some("edge") => [false, true, false],
        Some("vertex") => [false, false, true],
        Some(other) => return Err(format!("unknown kind '{other}' (face, edge or vertex)")),
    };
    let types = match args.get("type") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(vec![t.clone()]),
        Some(Value::Array(list)) => Some(
            list.iter()
                .map(|t| t.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or("'type' must be a type name or a list of them")?,
        ),
        Some(_) => return Err("'type' must be a type name or a list of them".into()),
    };
    if let Some(types) = &types {
        for t in types {
            if !SURFACE_TYPES.contains(&t.as_str()) && !CURVE_TYPES.contains(&t.as_str()) {
                return Err(format!(
                    "unknown type '{t}'; faces: {}; edges: {}",
                    SURFACE_TYPES.join(", "),
                    CURVE_TYPES.join(", ")
                ));
            }
        }
    }
    let angle = number(args, "angle_tolerance")?.unwrap_or(ANGLE_TOLERANCE);
    let radius = match (
        number(args, "radius")?,
        number(args, "radius_min")?,
        number(args, "radius_max")?,
    ) {
        (Some(r), _, _) => {
            let tol = number(args, "radius_tolerance")?.unwrap_or(RADIUS_TOLERANCE);
            Some((r - tol, r + tol))
        }
        (None, None, None) => None,
        (None, lo, hi) => Some((lo.unwrap_or(0.0), hi.unwrap_or(f64::INFINITY))),
    };
    let within = match args.get("within") {
        None | Some(Value::Null) => None,
        Some(Value::Object(b)) => {
            let corner = |k: &str| {
                b.get(k)
                    .ok_or_else(|| format!("'within' needs '{k}'"))
                    .and_then(|v| point3(v, &format!("within.{k}")))
            };
            let (a, c) = (corner("min")?, corner("max")?);
            Some((a.min(c), a.max(c)))
        }
        Some(_) => return Err("'within' must be {\"min\": [x, y, z], \"max\": [x, y, z]}".into()),
    };
    let near = match args.get("near") {
        None | Some(Value::Null) => None,
        Some(v) => Some(point3(v, "near")?),
    };
    let limit = match args.get("limit") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().ok_or("'limit' must be a non-negative integer")? as usize),
    };
    // Each adjacency filter gives one kind.
    let given = |key: &str| args.get(key).is_some_and(|v| !v.is_null());
    let vertices = args.get("kind").and_then(Value::as_str) == Some("vertex");
    for (key, kind) in [
        ("between", 1),
        ("adjacent_to", 0),
        ("of_face", if vertices { 2 } else { 1 }),
    ] {
        if given(key) {
            for (k, on) in kinds.iter_mut().enumerate() {
                *on &= k == kind;
            }
        }
    }
    Ok(Query {
        kinds,
        types,
        normal: direction(args, "normal")?,
        axis: direction(args, "axis")?,
        cos_tol: angle.to_radians().cos(),
        radius,
        within,
        near,
        limit,
    })
}

/// Does `sub` pass the filters that need no area or position?
/// (`Searched` holds those that need the neighbours.)
fn cheap_match(q: &Query, shape: &Shape, sub: SubRef) -> bool {
    let solid = &shape.solid;
    let kind = match sub {
        SubRef::Face(_) => 0,
        SubRef::Edge(_) => 1,
        SubRef::Vertex(_) => 2,
    };
    if !q.kinds[kind] {
        return false;
    }
    let parallel = |a: Option<DVec3>, want: DVec3, signed: bool| {
        a.and_then(|a| a.try_normalize()).is_some_and(|a| {
            let c = a.dot(want);
            if signed {
                c >= q.cos_tol
            } else {
                c.abs() >= q.cos_tol
            }
        })
    };
    let in_range = |r: Option<f64>| {
        q.radius
            .is_none_or(|(lo, hi)| r.is_some_and(|r| r >= lo && r <= hi))
    };
    match sub {
        SubRef::Face(i) => {
            let face = &solid.faces[i];
            q.types
                .as_ref()
                .is_none_or(|t| t.iter().any(|t| t == surface_type(face)))
                && q.normal
                    .is_none_or(|n| parallel(face_normal(face), n, true))
                && q.axis.is_none_or(|n| parallel(face_axis(face), n, false))
                && in_range(face_radius(face))
        }
        SubRef::Edge(i) => {
            let edge = &solid.edges[i];
            q.types
                .as_ref()
                .is_none_or(|t| t.iter().any(|t| t == curve_type(edge)))
                && q.normal.is_none()
                && q.axis.is_none_or(|n| parallel(edge_axis(edge), n, false))
                && in_range(edge_radius(edge))
        }
        SubRef::Vertex(_) => {
            q.types.is_none() && q.normal.is_none() && q.axis.is_none() && q.radius.is_none()
        }
    }
}
