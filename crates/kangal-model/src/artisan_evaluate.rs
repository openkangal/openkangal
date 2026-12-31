// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that read curves, surfaces and bodies at places and put places on
//! them (docs/design/artisan-core.md §18): the frame and curvature of a face
//! at (u, v), the nearest place of a curve or surface, control points,
//! corners, a surface of control points, a part of a face by its (u, v)
//! range, points inside a body, points scattered in geometry.

use crate::artisan_geometry::Shape;
use crate::artisan_nodes::{input_shape, list, node, num, port, set_shape, MAX_DIVIDE};
use crate::artisan_solids::body_in;
use crate::artisan_surfaces::frame;
use glam::{DVec2, DVec3};
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::body::surface_patch;
use kangal_kernel::boolean::point_in_solid;
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::curve::Curve;
use kangal_kernel::face_grid::{Cell, FaceGrid};
use kangal_kernel::gsd_ops::analysis::curvatures;
use kangal_kernel::measure::{closest, Target};
use kangal_kernel::surface::Surface;
use kangal_kernel::wire_walk::{is_closed, walk, Run};
use std::sync::Arc;

const CURVE: [GeometryKind; 1] = [GeometryKind::Curve];
const FACED: [GeometryKind; 2] = [GeometryKind::Surface, GeometryKind::Body];
/// The most control points one block takes.
const MAX_NET: usize = 10_000;
/// Two tangents this far apart (radians) make a corner.
const CORNER: f64 = 1e-3;

// ---- Faces ----

fn grid_of(solid: &Solid, face: i64) -> Result<FaceGrid, String> {
    let count = solid.faces.len();
    let f = usize::try_from(face).ok().filter(|f| *f < count);
    let f = f.ok_or_else(|| format!("there is no face {face}: {count} faces, counted from 0"))?;
    FaceGrid::new(solid, f).map_err(|e| e.to_string())
}

/// The parameters at the shares `at` (0 to 1) of what the face spans.
fn at_share(grid: &FaceGrid, at: DVec2) -> DVec2 {
    let (u, v) = (grid.u(), grid.v());
    DVec2::new(u[0] + (u[1] - u[0]) * at.x, v[0] + (v[1] - v[0]) * at.y)
}

fn share_of(grid: &FaceGrid, uv: DVec2) -> DVec2 {
    let (u, v) = (grid.u(), grid.v());
    let share = |x: f64, r: [f64; 2]| ((x - r[0]) / (r[1] - r[0])).clamp(0.0, 1.0);
    DVec2::new(share(uv.x, u), share(uv.y, v))
}

fn evaluate_surface(c: &mut Call) -> Result<(), String> {
    let face = c.int(1)?;
    let at = DVec2::new(c.num(2)?, c.num(3)?);
    if !(at.cmpge(DVec2::ZERO).all() && at.cmple(DVec2::ONE).all()) {
        return Err(format!(
            "u and v go from 0 to 1 (they are {}, {})",
            at.x, at.y
        ));
    }
    let grid = input_shape(c, 0, &FACED, |s| grid_of(&s.solid, face))?;
    let uv = at_share(&grid, at);
    let normal = grid.normal(uv);
    c.set(0, Value::Point(grid.point(uv)));
    c.set(1, Value::Vector(normal));
    c.set(2, Value::Plane(frame(&grid, uv)));
    c.set(3, Value::Bool(grid.contains(uv)));
    match curvatures(grid.surface(), uv, normal) {
        Some(k) => {
            c.set(4, num(k.min));
            c.set(5, num(k.max));
        }
        None => c.warn("the surface has no curvature there (a pole)"),
    }
    Ok(())
}

fn closest_on_surface(c: &mut Call) -> Result<(), String> {
    let p = c.vec3(1)?;
    let found = input_shape(c, 0, &FACED, |s| {
        let solid = &s.solid;
        let best = (0..solid.faces.len())
            .filter_map(|face| {
                let found = closest(&Target::Face { solid, face }, &Target::Point(p))?;
                Some((face, found))
            })
            .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
        let (face, near) = best.ok_or("no closest point was found")?;
        let grid = grid_of(solid, face as i64)?;
        let uv = grid.uv_of(near.a);
        Ok((face, near, share_of(&grid, uv), grid.normal(uv)))
    })?;
    let (face, near, at, normal) = found;
    c.set(0, Value::Point(near.a));
    c.set(1, num(near.distance));
    c.set(2, Value::Integer(face as i64));
    c.set(3, num(at.x));
    c.set(4, num(at.y));
    c.set(5, Value::Vector(normal));
    Ok(())
}

fn part_of_face(c: &mut Call) -> Result<(), String> {
    let face = c.int(1)?;
    let (u, v) = (c.domain(2)?, c.domain(3)?);
    let within = |d: &kangal_artisan::Domain| d.start >= 0.0 && d.end <= 1.0 && d.start < d.end;
    if !(within(&u) && within(&v)) {
        return Err("the ranges of u and v lie between 0 and 1 and grow".into());
    }
    let grid = input_shape(c, 0, &FACED, |s| grid_of(&s.solid, face))?;
    let lo = at_share(&grid, DVec2::new(u.start, v.start));
    let hi = at_share(&grid, DVec2::new(u.end, v.end));
    let (u, v) = ([lo.x, hi.x], [lo.y, hi.y]);
    let patch = match grid.cell(u, v).map_err(|e| e.to_string())? {
        Cell::Inside(patch) => patch,
        // The part goes on under a hole or past the border: said, not cut.
        Cell::Crossed | Cell::Outside => {
            c.warn("the part reaches past the border of the face, or over a hole in it");
            let mut patch =
                surface_patch(grid.surface(), u, v).map_err(|e| format!("no part: {e}"))?;
            if grid.reversed() {
                patch.invert_faces();
            }
            patch
        }
    };
    set_shape(c, 0, Shape::of_body(patch))
}

/// Clamped knots of `count` control points with equal steps from 0 to 1.
fn even_knots(degree: usize, count: usize) -> Vec<f64> {
    let spans = count - degree;
    let inner = (1..spans).map(|k| k as f64 / spans as f64);
    std::iter::repeat_n(0.0, degree + 1)
        .chain(inner)
        .chain(std::iter::repeat_n(1.0, degree + 1))
        .collect()
}

fn surface_of_points(c: &mut Call) -> Result<(), String> {
    let points = c
        .list(0)
        .iter()
        .map(|v| match v {
            Value::Point(p) if p.is_finite() => Ok(*p),
            _ => Err("the net is made of points".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let across = usize::try_from(c.int(1)?).unwrap_or(0);
    if points.len() > MAX_NET {
        return Err(format!("{} points are above {MAX_NET}", points.len()));
    }
    if across < 2 || points.len() % across != 0 || points.len() / across < 2 {
        return Err(format!(
            "{} points do not make rows of {across}, two rows and two in a row at least",
            points.len()
        ));
    }
    let count = [points.len() / across, across];
    let asked = usize::try_from(c.int(2)?).unwrap_or(0).clamp(1, 7);
    let degree = count.map(|n| asked.min(n - 1));
    let knots = [0, 1].map(|d| even_knots(degree[d], count[d]));
    let made = BsplineSurface::new(degree, knots, count, points, None)
        .map_err(|e| format!("no surface: {e}"))?;
    let surface = Surface::Bspline(Arc::new(made));
    let patch =
        surface_patch(&surface, [0.0, 1.0], [0.0, 1.0]).map_err(|e| format!("no surface: {e}"))?;
    set_shape(c, 0, Shape::of_body(patch))
}

// ---- Curves ----

/// How far along `run` the parameter `t` of its curve is.
fn length_to(run: &Run, t: f64) -> f64 {
    let (curve, [t0, _]) = &run.piece;
    let from_start = kangal_kernel::wireframe::length(curve, *t0, t);
    if run.reversed {
        run.length - from_start
    } else {
        from_start
    }
}

/// The bend of `curve` at `t`, in 1/mm; 0 where it stands still.
fn bend(curve: &Curve, t: f64) -> f64 {
    let (d1, d2) = (curve.d1(t), curve.d2(t));
    let speed = d1.length();
    if speed > 0.0 {
        d1.cross(d2).length() / speed.powi(3)
    } else {
        0.0
    }
}

fn closest_on_curve(c: &mut Call) -> Result<(), String> {
    let p = c.vec3(1)?;
    let (at, distance, along, share, tangent, bent) = input_shape(c, 0, &CURVE, |s| {
        let runs = walk(&s.solid);
        let total: f64 = runs.iter().map(|r| r.length).sum();
        let mut before = 0.0;
        let mut best: Option<(f64, usize, DVec3, f64)> = None;
        for (k, r) in runs.iter().enumerate() {
            let (curve, range) = r.piece.clone();
            let near = closest(&Target::Curve { curve, range }, &Target::Point(p));
            if let Some(n) = near.filter(|n| best.as_ref().is_none_or(|b| n.distance < b.0)) {
                best = Some((n.distance, k, n.a, before));
            }
            before += r.length;
        }
        let (distance, k, at, before) = best.ok_or("no closest point was found")?;
        let run = &runs[k];
        let (curve, [t0, t1]) = &run.piece;
        let t = curve.project_in(at, *t0, *t1);
        let along = before + length_to(run, t);
        let d = curve.d1(t).normalize_or_zero();
        let tangent = if run.reversed { -d } else { d };
        let share = if total > 0.0 { along / total } else { 0.0 };
        Ok((at, distance, along, share, tangent, bend(curve, t)))
    })?;
    c.set(0, Value::Point(at));
    c.set(1, num(distance));
    c.set(2, num(share));
    c.set(3, num(along));
    c.set(4, Value::Vector(tangent));
    c.set(5, num(bent));
    Ok(())
}

fn curve_points(c: &mut Call) -> Result<(), String> {
    let (mut points, mut weights, mut degrees) = (Vec::new(), Vec::new(), Vec::new());
    let runs = input_shape(c, 0, &CURVE, |s| Ok(walk(&s.solid)))?;
    for r in &runs {
        let (curve, [t0, t1]) = &r.piece;
        let (spline, _) = kangal_kernel::bspline::BsplineCurve::from_curve(curve, *t0, *t1)
            .map_err(|e| format!("a piece has no control points: {e}"))?;
        let n = spline.points().len();
        let order: Vec<usize> = if r.reversed {
            (0..n).rev().collect()
        } else {
            (0..n).collect()
        };
        points.extend(order.iter().map(|k| Value::Point(spline.points()[*k])));
        weights.extend(order.iter().map(|k| num(spline.weight(*k))));
        degrees.push(Value::Integer(spline.degree() as i64));
    }
    c.set_list(0, points);
    c.set_list(1, weights);
    c.set_list(2, degrees);
    Ok(())
}

fn corners(c: &mut Call) -> Result<(), String> {
    let least = c.num(1)?.max(CORNER);
    let (runs, closed) = input_shape(c, 0, &CURVE, |s| Ok((walk(&s.solid), is_closed(&s.solid))))?;
    let mut found = Vec::new();
    let n = runs.len();
    for k in 0..n {
        if k + 1 == n && !closed {
            break;
        }
        let (a, b) = (&runs[k], &runs[(k + 1) % n]);
        let gap = a.point(true).distance(b.point(false));
        let turn = a.tangent(true).angle_between(b.tangent(false));
        if gap <= kangal_kernel::tol::LINEAR && turn > least {
            found.push((a.point(true), turn));
        }
    }
    c.set_list(0, found.iter().map(|f| Value::Point(f.0)).collect());
    c.set_list(1, found.iter().map(|f| num(f.1)).collect());
    Ok(())
}

// ---- Bodies and scattered points ----

fn inside_body(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let mut inside = Vec::new();
    for v in c.list(1) {
        let Value::Point(p) = v else {
            return Err("only points are asked for".into());
        };
        if c.cancelled() {
            return Ok(());
        }
        let found = point_in_solid(&body, p)
            .ok_or_else(|| format!("it cannot be told whether {p} lies in the body"))?;
        inside.push(Value::Bool(found));
    }
    c.set_list(0, inside);
    Ok(())
}

/// Numbers from 0 to 1 that look random and are the same for one seed.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Points even over the area of the triangles the surface is shown with,
/// laid onto the exact faces.
fn on_surface(solid: &Solid, count: usize, chance: &mut Chance) -> Vec<DVec3> {
    let mesh = kangal_kernel::tess::tessellate(solid);
    let mut sum = 0.0;
    let sums: Vec<f64> = mesh
        .tris
        .iter()
        .map(|t| {
            sum += 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
            sum
        })
        .collect();
    if sums.is_empty() || sum <= 0.0 {
        return Vec::new();
    }
    (0..count)
        .map(|_| {
            let want = chance.next() * sum;
            let k = sums.partition_point(|s| *s < want).min(sums.len() - 1);
            let t = &mesh.tris[k];
            let root = chance.next().sqrt();
            let b = chance.next();
            let p = t.p[0] * (1.0 - root) + t.p[1] * (root * (1.0 - b)) + t.p[2] * (root * b);
            let face = solid.faces.get(t.face as usize);
            face.map_or(p, |f| f.surface.closest(p).1)
        })
        .collect()
}

/// Tries for one point inside a body before it is said to be too thin.
const TRIES: usize = 2_000;

fn in_body(
    c: &Call,
    solid: &Solid,
    count: usize,
    chance: &mut Chance,
) -> Result<Vec<DVec3>, String> {
    let (lo, hi) = kangal_kernel::tess::tessellate(solid)
        .bounds()
        .ok_or("the body has no size")?;
    let mut out = Vec::with_capacity(count);
    let mut tries = 0;
    while out.len() < count && !c.cancelled() {
        let share = DVec3::new(chance.next(), chance.next(), chance.next());
        let p = lo + (hi - lo) * share;
        tries += 1;
        if point_in_solid(solid, p) == Some(true) {
            out.push(p);
            tries = 0;
        } else if tries > TRIES {
            return Err("the body fills too little of its box to scatter points in it".into());
        }
    }
    Ok(out)
}

fn scattered(c: &mut Call) -> Result<(), String> {
    let count = usize::try_from(c.int(1)?).unwrap_or(0);
    if count > MAX_DIVIDE {
        return Err(format!(
            "{count} points are above the limit of {MAX_DIVIDE}"
        ));
    }
    let mut chance = Chance(c.int(2)? as u64);
    let skin = c.option_bool("on_surface");
    let (kind, solid) = input_shape(c, 0, &FACED, |s| Ok((s.kind, s.solid.clone())))?;
    let points = if kind == GeometryKind::Surface || skin {
        on_surface(&solid, count, &mut chance)
    } else {
        in_body(c, &solid, count, &mut chance)?
    };
    c.set_list(0, points.into_iter().map(Value::Point).collect());
    Ok(())
}

// ---- The registry ----

fn share(name: &'static str, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(0.5))
}

fn whole(name: &'static str, v: i64, summary: &'static str) -> PortSpec {
    port(name, T::Integer, summary).default(Value::Integer(v))
}

fn faced() -> PortSpec {
    port("geometry", T::Geometry, "The surface or body.")
}

fn surface_reading_nodes() -> Vec<NodeDef> {
    let g = Group::Surfaces;
    vec![
        node(
            "surface.evaluate@1",
            "Evaluate surface",
            g,
            "Reads a face at a place given by two numbers from 0 to 1: the point, the normal, a frame that touches it there, and how it bends.",
            vec![
                faced(),
                whole("face", 0, "The index of the face."),
                share("u", "Along the face, from 0 to 1."),
                share("v", "Across the face, from 0 to 1."),
            ],
            vec![
                port("point", T::Point, "The point."),
                port("normal", T::Vector, "The outward unit normal."),
                port("plane", T::Plane, "The plane that touches the face there."),
                port("inside", T::Bool, "The place lies on the face, not in a hole or past its border."),
                port("least", T::Number, "The smaller curvature, in 1/mm; above zero the face bends towards its normal."),
                port("most", T::Number, "The larger curvature, in 1/mm."),
            ],
            vec![],
            evaluate_surface,
        ),
        node(
            "surface.closest@1",
            "Closest on surface",
            g,
            "Finds the place of a surface or body nearest to a point: where it is, on which face, and its two numbers there.",
            vec![faced(), port("point", T::Point, "The point.")],
            vec![
                port("point", T::Point, "The nearest point."),
                port("distance", T::Number, "How far it is."),
                port("face", T::Integer, "The index of its face."),
                port("u", T::Number, "Along that face, from 0 to 1."),
                port("v", T::Number, "Across that face, from 0 to 1."),
                port("normal", T::Vector, "The outward unit normal there."),
            ],
            vec![],
            closest_on_surface,
        ),
    ]
}

fn surface_making_nodes() -> Vec<NodeDef> {
    let g = Group::Surfaces;
    let range = |name, summary| {
        port(name, T::Domain, summary).default(Value::Domain(kangal_artisan::Domain {
            start: 0.25,
            end: 0.75,
        }))
    };
    vec![
        node(
            "surface.part@1",
            "Part of a face",
            g,
            "Takes the part of a face between two numbers each way, from 0 to 1.",
            vec![
                faced(),
                whole("face", 0, "The index of the face."),
                range("u", "From where to where along the face."),
                range("v", "From where to where across the face."),
            ],
            vec![port("surface", T::Surface, "The part.")],
            vec![],
            part_of_face,
        ),
        node(
            "surface.of_points@1",
            "Control point surface",
            g,
            "Makes a smooth surface that is pulled towards the points of a net; it begins and ends at the corners of the net.",
            vec![
                list("points", T::Point, "The net, row by row."),
                whole("row", 4, "How many points a row has."),
                whole("degree", 3, "How smooth it is: 1 (flat pieces) to 7."),
            ],
            vec![port("surface", T::Surface, "The surface.")],
            vec![],
            surface_of_points,
        ),
    ]
}

fn curve_reading_nodes() -> Vec<NodeDef> {
    let g = Group::Curves;
    let curve = || port("curve", T::Curve, "The curve.");
    vec![
        node(
            "curve.closest@1",
            "Closest on curve",
            g,
            "Finds the place of a curve nearest to a point: where it is, how far along the curve, and how the curve runs and bends there.",
            vec![curve(), port("point", T::Point, "The point.")],
            vec![
                port("point", T::Point, "The nearest point."),
                port("distance", T::Number, "How far it is."),
                port("position", T::Number, "Its place along the curve, from 0 to 1."),
                port("length", T::Number, "The length of the curve up to it, in mm."),
                port("tangent", T::Vector, "The unit direction of the curve there."),
                port("curvature", T::Number, "How much it bends there, in 1/mm."),
            ],
            vec![],
            closest_on_curve,
        ),
        node(
            "curve.points@1",
            "Control points",
            g,
            "Gives the control points and weights of a curve, piece after piece.",
            vec![curve()],
            vec![
                list("points", T::Point, "The control points."),
                list("weights", T::Number, "The weight of each."),
                list("degrees", T::Integer, "The degree of each piece."),
            ],
            vec![],
            curve_points,
        ),
        node(
            "curve.corners@1",
            "Corners of a curve",
            g,
            "Finds where a curve turns at once.",
            vec![
                curve(),
                port("angle", T::Number, "Smaller turns are not counted, in radians.")
                    .default(num(CORNER)),
            ],
            vec![
                list("points", T::Point, "The corners."),
                list("angles", T::Number, "How far it turns at each, in radians."),
            ],
            vec![],
            corners,
        ),
    ]
}

fn place_nodes() -> Vec<NodeDef> {
    let g = Group::Topology;
    vec![
        node(
            "body.contains@1",
            "Points inside a body",
            g,
            "Says for every point whether it lies inside a body.",
            vec![
                port("body", T::Body, "The body."),
                list("points", T::Point, "The points."),
            ],
            vec![list("inside", T::Bool, "Yes or no for each.")],
            vec![],
            inside_body,
        ),
        node(
            "geometry.scatter@1",
            "Scatter points",
            g,
            "Scatters points on a surface or inside a body, evenly by area or volume; one seed always gives the same points.",
            vec![
                faced(),
                whole("count", 20, "How many points."),
                whole("seed", 1, "Another number scatters them anew."),
            ],
            vec![list("points", T::Point, "The points.")],
            vec![crate::artisan_nodes::opt(
                "on_surface",
                Value::Bool(false),
                "Put the points on the skin of a body, not inside it.",
            )],
            scattered,
        ),
    ]
}

/// The blocks of this file, for the part's registry.
pub fn evaluate_nodes() -> Vec<NodeDef> {
    let mut out = surface_reading_nodes();
    out.extend(surface_making_nodes());
    out.extend(curve_reading_nodes());
    out.extend(place_nodes());
    out
}
