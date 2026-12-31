// SPDX-License-Identifier: AGPL-3.0-or-later
//! The geometry nodes of Artisan (artisan-core.md §12): curves made,
//! divided and offset; solids extruded, revolved, lofted, capped and
//! combined; measures; and moves of geometry. Each calls the kernel as
//! the matching feature does (a Pad's `prism`, a Shaft's `revolve`, a
//! Multi-sections Solid's `loft`, the booleans) and checks what it makes;
//! a case the kernel cannot make is an error of the node, never a wrong
//! shape.

use crate::artisan_geometry::{self as geo, Profile, Shape};
use crate::build::SKETCH_TOL;
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec, RunFn};
use kangal_artisan::{GeometryKind, Plane as EPlane, Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::measure::{self, Target};
use kangal_kernel::profile;
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;
use kangal_kernel::wire_walk::{
    at_length, is_closed, places_by_count, places_by_step, steps_on, walk,
};
use kangal_kernel::wireframe::Piece;
use std::f64::consts::TAU;

/// The most points a divide node gives in one run.
pub const MAX_DIVIDE: usize = 100_000;
/// The most points a polyline or spline node takes.
pub const MAX_CURVE_POINTS: usize = 10_000;
/// The most tools one boolean node takes.
pub const MAX_TOOLS: usize = 1_000;
/// The most sections one loft node takes.
pub const MAX_SECTIONS: usize = 1_000;

pub fn port(name: &'static str, ty: T, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ty, Access::Item, summary)
}

pub fn list(name: &'static str, ty: T, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ty, Access::List, summary)
}

pub fn num(v: f64) -> Value {
    Value::Number(v)
}

pub(crate) fn opt(name: &'static str, default: Value, summary: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        default,
        summary,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn node(
    id: &'static str,
    title: &'static str,
    group: Group,
    summary: &'static str,
    inputs: Vec<PortSpec>,
    outputs: Vec<PortSpec>,
    options: Vec<OptionSpec>,
    run: RunFn,
) -> NodeDef {
    NodeDef {
        id,
        title,
        summary,
        group,
        inputs,
        outputs,
        options,
        run,
    }
}

/// The kernel plane of an engine plane (its axes made orthonormal).
pub fn kplane(p: &EPlane) -> Result<Plane, String> {
    let x = p.x.try_normalize().ok_or("the plane has no x axis")?;
    let n = x
        .cross(p.y)
        .try_normalize()
        .ok_or("the plane's axes are parallel")?;
    Ok(Plane {
        origin: p.origin,
        x,
        y: n.cross(x),
    })
}

pub fn eplane(p: &Plane) -> EPlane {
    EPlane {
        origin: p.origin,
        x: p.x,
        y: p.y,
    }
}

pub fn xy() -> Value {
    Value::Plane(EPlane::xy(DVec3::ZERO))
}

/// The shape on input `i`, of one of `kinds`.
pub(crate) fn input_shape<R>(
    c: &Call,
    i: usize,
    kinds: &[GeometryKind],
    f: impl FnOnce(&Shape) -> Result<R, String>,
) -> Result<R, String> {
    let g = c.geometry(i)?;
    let s = g
        .downcast::<Shape>()
        .ok_or("the geometry was not made by this part")?;
    if !kinds.contains(&s.kind) {
        let names: Vec<&str> = kinds.iter().map(|k| k.name()).collect();
        return Err(format!(
            "input '{}' needs a {}, not a {}",
            c.port(i),
            names.join(" or "),
            s.kind.name()
        ));
    }
    f(s)
}

/// The shapes of a list input.
pub(crate) fn list_shapes(c: &Call, i: usize) -> Result<Vec<kangal_artisan::Geometry>, String> {
    c.list(i)
        .into_iter()
        .map(|v| match v {
            Value::Geometry(g) if g.downcast::<Shape>().is_some() => Ok(g),
            v => Err(format!(
                "input '{}' gives {}, not a curve, surface or body",
                c.port(i),
                v.ty().name()
            )),
        })
        .collect()
}

pub fn shape(g: &kangal_artisan::Geometry) -> &Shape {
    g.downcast::<Shape>().expect("checked by list_shapes")
}

pub(crate) fn set_shape(c: &mut Call, o: usize, s: Result<Shape, String>) -> Result<(), String> {
    c.set(o, s?.into_value());
    Ok(())
}

// ---- Curves ----

fn line(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.vec3(0)?, c.vec3(1)?);
    if a.distance(b) <= tol::LINEAR {
        c.warn("the two points are the same; no line is made");
        return Ok(());
    }
    let piece = (
        kangal_kernel::curve::Curve::Line(kangal_kernel::curve::Line::through(a, b)),
        [0.0, a.distance(b)],
    );
    set_shape(c, 0, Shape::of_pieces(&[piece]))
}

fn circle(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let r = c.num(1)?;
    if !(r > tol::LINEAR) || !r.is_finite() {
        return Err(format!("the radius must be above zero (it is {r})"));
    }
    let curve = Curve2::Circle {
        center: DVec2::ZERO,
        radius: r,
    };
    set_shape(
        c,
        0,
        Shape::of_profile(Profile {
            plane,
            curves: vec![curve],
        }),
    )
}

fn arc(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let r = c.num(1)?;
    let (a0, a1) = (c.num(2)?, c.num(3)?);
    if !(r > tol::LINEAR) || !r.is_finite() {
        return Err(format!("the radius must be above zero (it is {r})"));
    }
    let sweep = a1 - a0;
    if !(sweep > tol::ANGULAR) || sweep >= TAU {
        return Err("the end angle must be above the start angle, by less than a full turn".into());
    }
    let at = |t: f64| DVec2::new(t.cos(), t.sin()) * r;
    let curve = Curve2::Arc {
        center: DVec2::ZERO,
        start: at(a0),
        end: at(a1),
    };
    set_shape(
        c,
        0,
        Shape::of_profile(Profile {
            plane,
            curves: vec![curve],
        }),
    )
}

fn rectangle(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let (w, h) = (c.num(1)?, c.num(2)?);
    if !(w > tol::LINEAR && h > tol::LINEAR) || !(w * h).is_finite() {
        return Err(format!("width and height must be above zero ({w} x {h})"));
    }
    let (x, y) = (w / 2.0, h / 2.0);
    let p = [
        DVec2::new(-x, -y),
        DVec2::new(x, -y),
        DVec2::new(x, y),
        DVec2::new(-x, y),
    ];
    let curves = (0..4)
        .map(|k| Curve2::Line {
            a: p[k],
            b: p[(k + 1) % 4],
        })
        .collect();
    set_shape(c, 0, Shape::of_profile(Profile { plane, curves }))
}

fn points_of(c: &Call, i: usize) -> Result<Vec<DVec3>, String> {
    let values = c.list(i);
    if values.len() > MAX_CURVE_POINTS {
        return Err(format!(
            "{} points are above the limit of {MAX_CURVE_POINTS}",
            values.len()
        ));
    }
    values
        .iter()
        .map(|v| match kangal_artisan::convert(v, T::Point)? {
            Value::Point(p) => Ok(p),
            _ => unreachable!("converted to a point"),
        })
        .collect()
}

fn polyline(c: &mut Call) -> Result<(), String> {
    let pts = points_of(c, 0)?;
    let closed = c.bool(1)?;
    let pieces = kangal_kernel::wireframe::polyline(&pts, &[], closed)
        .map_err(|e| format!("no polyline: {e}"))?;
    set_shape(c, 0, Shape::of_pieces(&pieces))
}

fn spline(c: &mut Call) -> Result<(), String> {
    let pts = points_of(c, 0)?;
    let closed = c.bool(1)?;
    if pts.len() < 2 || (closed && pts.len() < 3) {
        return Err("a spline needs at least two points (three when closed)".into());
    }
    let opts = kangal_kernel::bspline::Interpolation {
        closed,
        ..Default::default()
    };
    let b = kangal_kernel::bspline::BsplineCurve::interpolate(&pts, &opts)
        .map_err(|e| format!("no spline through the points: {e}"))?;
    let dom = b.domain();
    let piece = (
        kangal_kernel::curve::Curve::Bspline(std::sync::Arc::new(b)),
        dom,
    );
    // A planar spline keeps its profile (it can be extruded): the same
    // interpolation in the plane's coordinates.
    let shape = match plane_of_points(&pts) {
        Some(plane) => {
            let profile = Profile {
                curves: vec![Curve2::Spline {
                    points: pts.iter().map(|p| plane.project(*p)).collect(),
                    closed,
                    start_tangent: None,
                    end_tangent: None,
                    shape: Default::default(),
                }],
                plane,
            };
            Shape::of_profile(profile)
        }
        None => Shape::of_pieces(&[piece]),
    };
    set_shape(c, 0, shape)
}

/// The plane through points that all lie in one.
pub(crate) fn plane_of_points(pts: &[DVec3]) -> Option<Plane> {
    let o = *pts.first()?;
    let x = pts
        .iter()
        .map(|p| *p - o)
        .find(|d| d.length() > tol::LINEAR)?
        .normalize();
    let n = pts
        .iter()
        .map(|p| x.cross(*p - o))
        .find(|n| n.length() > tol::LINEAR)?
        .normalize();
    let plane = Plane {
        origin: o,
        x,
        y: n.cross(x),
    };
    pts.iter()
        .all(|p| (*p - o).dot(n).abs() <= tol::LINEAR)
        .then_some(plane)
}

/// The edges of a curve as a chain of pieces in walking order.
pub(crate) fn chained_pieces(s: &Solid) -> Vec<Piece> {
    walk(s)
        .into_iter()
        .map(|r| {
            if r.reversed {
                let (curve, range) = &r.piece;
                curve.reversed_over(*range)
            } else {
                r.piece
            }
        })
        .collect()
}

/// Twice the signed area of a chain seen along `plane`'s normal.
fn signed_area(pieces: &[Piece], plane: &Plane) -> f64 {
    let mut pts = Vec::new();
    for (curve, [t0, t1]) in pieces {
        for k in 0..16 {
            pts.push(plane.project(curve.eval(t0 + (t1 - t0) * k as f64 / 16.0)));
        }
    }
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum()
}

fn offset(c: &mut Call) -> Result<(), String> {
    let d = c.num(1)?;
    let made = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        let plane = s
            .profile
            .as_ref()
            .map(|p| p.plane)
            .ok_or("the curve is not planar: it can only be offset in its plane")?;
        let pieces = chained_pieces(&s.solid);
        // A closed curve goes outward for a positive distance, whichever way
        // it runs; an open one to the left of its travel.
        let closed = is_closed(&s.solid);
        let left_is_inside = closed && signed_area(&pieces, &plane) > 0.0;
        let along = if left_is_inside { -d } else { d };
        let moved = kangal_kernel::curve_offset::parallel_in_plane(
            &pieces,
            plane.origin,
            plane.normal(),
            along,
        )
        .map_err(|e| format!("no offset by {d} mm: {e}"))?;
        Shape::of_pieces(&moved)
    })?;
    c.set(0, made.into_value());
    Ok(())
}

fn divide(c: &mut Call) -> Result<(), String> {
    let mode = c.option_text("mode").trim().to_ascii_lowercase();
    let (runs, total, closed) = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        let runs = walk(&s.solid);
        let total: f64 = runs.iter().map(|r| r.length).sum();
        Ok((runs, total, is_closed(&s.solid)))
    })?;
    let at: Vec<f64> = match mode.as_str() {
        "count" => {
            let n = c.int(1)?;
            if n < 1 {
                c.warn(format!(
                    "count {n}: a curve is divided into one part or more"
                ));
                return Ok(());
            }
            let n = n as usize;
            if n > MAX_DIVIDE {
                return Err(format!(
                    "count {n} is above the limit of {MAX_DIVIDE} points"
                ));
            }
            places_by_count(total, closed, n)
        }
        "distance" => {
            let step = c.num(2)?;
            if !(step > tol::LINEAR) || !step.is_finite() {
                return Err(format!("the distance must be above zero (it is {step})"));
            }
            let n = steps_on(total, step);
            if n >= MAX_DIVIDE as f64 {
                return Err(format!(
                    "{n} points at {step} mm are above the limit of {MAX_DIVIDE}"
                ));
            }
            places_by_step(total, closed, step)
        }
        _ => return Err(format!("unknown mode '{mode}': use count or distance")),
    };
    let (mut points, mut tangents, mut frames, mut ts) = (
        Vec::with_capacity(at.len()),
        Vec::with_capacity(at.len()),
        Vec::with_capacity(at.len()),
        Vec::with_capacity(at.len()),
    );
    for (k, s) in at.iter().enumerate() {
        if k % 1024 == 0 && c.cancelled() {
            return Ok(());
        }
        let (p, t) = at_length(&runs, *s).ok_or("the curve has no length")?;
        points.push(Value::Point(p));
        tangents.push(Value::Vector(t));
        if let Some(f) = EPlane::from_normal(p, t) {
            frames.push(Value::Plane(f));
        }
        ts.push(Value::Number(if total > 0.0 { s / total } else { 0.0 }));
    }
    c.set_list(0, points);
    c.set_list(1, tangents);
    c.set_list(2, frames);
    c.set_list(3, ts);
    Ok(())
}

fn evaluate(c: &mut Call) -> Result<(), String> {
    let t = c.num(1)?;
    let (p, d) = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        let runs = walk(&s.solid);
        let total: f64 = runs.iter().map(|r| r.length).sum();
        at_length(&runs, t.clamp(0.0, 1.0) * total).ok_or("the curve has no length".into())
    })?;
    c.set(0, Value::Point(p));
    c.set(1, Value::Vector(d));
    if let Some(f) = EPlane::from_normal(p, d) {
        c.set(2, Value::Plane(f));
    }
    Ok(())
}

fn curve_info(c: &mut Call) -> Result<(), String> {
    let (len, start, end, closed, plane) = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        let runs = walk(&s.solid);
        let total: f64 = runs.iter().map(|r| r.length).sum();
        let a = at_length(&runs, 0.0).map(|x| x.0);
        let b = at_length(&runs, total).map(|x| x.0);
        Ok((
            total,
            a,
            b,
            is_closed(&s.solid),
            s.profile.as_ref().map(|p| eplane(&p.plane)),
        ))
    })?;
    c.set(0, num(len));
    if let (Some(a), Some(b)) = (start, end) {
        c.set(1, Value::Point(a));
        c.set(2, Value::Point(b));
    }
    c.set(3, Value::Bool(closed));
    if let Some(p) = plane {
        c.set(4, Value::Plane(p));
    }
    Ok(())
}

// ---- Solids ----

/// The curves of every profile in `shapes`, in the plane of the first. A
/// straight line spans no plane of its own: it is taken into that of the
/// others.
pub(crate) fn common_profile(shapes: &[kangal_artisan::Geometry]) -> Result<Profile, String> {
    let curves: Vec<&Shape> = shapes.iter().map(shape).collect();
    if let Some(s) = curves.iter().find(|s| s.kind != GeometryKind::Curve) {
        return Err(format!("a profile is a curve, not a {}", s.kind.name()));
    }
    let not_planar = "a profile curve must be planar, and not a single straight line";
    let own = curves.iter().find_map(|s| s.profile.as_ref());
    let plane = match (own, curves.is_empty()) {
        (_, true) => return Err("no profile curve".into()),
        (Some(p), _) => p.plane,
        (None, _) => {
            let all: Vec<Piece> = curves.iter().flat_map(|s| geo::pieces(&s.solid)).collect();
            return geo::profile_of_pieces(&all).ok_or(not_planar.into());
        }
    };
    let apart = "the profile curves do not all lie in one plane";
    let mut out = Vec::new();
    for s in curves {
        match &s.profile {
            Some(p) => {
                for c in &p.curves {
                    out.push(geo::curve_into(c, &p.plane, &plane).ok_or(apart)?);
                }
            }
            None => {
                let flat = geo::profile_on(plane, &geo::pieces(&s.solid));
                out.extend(flat.ok_or(apart)?.curves);
            }
        }
    }
    Ok(Profile { plane, curves: out })
}

/// The closed regions of a profile; warns about curves no region uses.
pub(crate) fn regions(c: &mut Call, p: &Profile) -> Result<Vec<profile::Region>, String> {
    let curves: Vec<Curve2> = p
        .curves
        .iter()
        .filter(|cv| !matches!(cv, Curve2::Point { .. }))
        .cloned()
        .collect();
    let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    if regions.is_empty() {
        return Err("the curves make no closed profile".into());
    }
    profile::check(&regions).map_err(|e| e.to_string())?;
    let used: usize = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
        .map(|l| l.src.len())
        .sum();
    if used < curves.len() {
        c.warn("some curves are not part of a closed profile and are left out");
    }
    Ok(regions)
}

fn extrude(c: &mut Call) -> Result<(), String> {
    let shapes = list_shapes(c, 0)?;
    let h = c.num(1)?;
    let symmetric = c.bool(2)?;
    if !h.is_finite() || h.abs() <= tol::LINEAR {
        return Err(format!("the height must not be zero (it is {h})"));
    }
    if shapes.is_empty() {
        c.warn("no profile");
        return Ok(());
    }
    let p = common_profile(&shapes)?;
    let regions = regions(c, &p)?;
    let (h0, h1) = if symmetric {
        (-h.abs() / 2.0, h.abs() / 2.0)
    } else if h > 0.0 {
        (0.0, h)
    } else {
        (h, 0.0)
    };
    let (solid, _) = kangal_kernel::prism::checked(&p.plane, &regions, h0, h1, p.plane.normal())
        .map_err(|e| e.to_string())?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, solid, None))
}

/// The angle at input `i`, a whole turn at most. More is mostly an angle in
/// degrees on a port in radians, so both are said.
pub(crate) fn turn_at_most(c: &Call, i: usize) -> Result<f64, String> {
    /// So little over a whole turn is one typed with few digits, 6.2832.
    const FEW_DIGITS: f64 = 1e-3;
    let angle = c.num(i)?;
    if angle.abs() > TAU + FEW_DIGITS {
        return Err(format!(
            "'{}' is more than a whole turn: {} radians are {:.0} degrees. The port takes \
             radians; an angle in degrees is typed as 360 deg",
            c.port(i),
            Value::Number(angle),
            angle.to_degrees(),
        ));
    }
    Ok(angle)
}

fn revolve(c: &mut Call) -> Result<(), String> {
    let shapes = list_shapes(c, 0)?;
    let (o, d) = (c.vec3(1)?, c.vec3(2)?);
    let angle = turn_at_most(c, 3)?.clamp(-TAU, TAU);
    if shapes.is_empty() {
        c.warn("no profile");
        return Ok(());
    }
    let p = common_profile(&shapes)?;
    let n = p.plane.normal();
    let d = d.try_normalize().ok_or("the axis has no direction")?;
    if (o - p.plane.origin).dot(n).abs() > tol::LINEAR || d.dot(n).abs() > 1e-9 {
        return Err("the axis must lie in the plane of the profile".into());
    }
    let regions = regions(c, &p)?;
    let o2 = p.plane.project(o);
    let d2 = DVec2::new(d.dot(p.plane.x), d.dot(p.plane.y));
    let (solid, _) = kangal_kernel::revolve::revolve(&p.plane, &regions, o2, d2, angle)
        .map_err(|e| format!("no revolution: {e}"))?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, solid, None))
}

fn loft(c: &mut Call) -> Result<(), String> {
    let shapes = list_shapes(c, 0)?;
    if shapes.len() < 2 {
        c.warn("a loft needs two sections or more");
        return Ok(());
    }
    if shapes.len() > MAX_SECTIONS {
        return Err(format!(
            "{} sections are above the limit of {MAX_SECTIONS}",
            shapes.len()
        ));
    }
    let mut sections = Vec::with_capacity(shapes.len());
    for (k, g) in shapes.iter().enumerate() {
        if c.cancelled() {
            return Ok(());
        }
        let p = common_profile(std::slice::from_ref(g))
            .map_err(|e| format!("section {}: {e}", k + 1))?;
        let regions = regions(c, &p).map_err(|e| format!("section {}: {e}", k + 1))?;
        if regions.len() != 1 || !regions[0].holes.is_empty() {
            return Err(format!(
                "section {} must be one closed curve without holes",
                k + 1
            ));
        }
        let curves = crate::multi_sections::loop_curves(&p.plane, &regions[0].outer)
            .map_err(|_| format!("section {} cannot be used", k + 1))?;
        sections.push(kangal_kernel::loft::LoftSection::new(curves));
    }
    let spec = kangal_kernel::loft::LoftSpec::new(kangal_kernel::bspline::Coupling::Ratio);
    let made = kangal_kernel::loft::loft(&sections, &spec).map_err(|e| format!("no loft: {e}"))?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, made.solid, None))
}

fn cap(c: &mut Call) -> Result<(), String> {
    let solid = input_shape(c, 0, &[GeometryKind::Surface], |s| {
        kangal_kernel::surface_solid::close(&s.solid)
            .map(|x| x.solid)
            .map_err(|e| format!("the surface cannot be closed: {e}"))
    })?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, solid, None))
}

fn make_box(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let (dx, dy, dz) = (c.num(1)?, c.num(2)?, c.num(3)?);
    let centred = c.bool(4)?;
    let z = plane.normal();
    let origin = if centred {
        plane.origin - plane.x * dx / 2.0 - plane.y * dy / 2.0 - z * dz / 2.0
    } else {
        plane.origin
    };
    let frame = Frame {
        origin,
        x: plane.x,
        y: plane.y,
        z,
    };
    let solid = kangal_kernel::primitive::make_box(&frame, dx, dy, dz)
        .map_err(|e| format!("no box of {dx} x {dy} x {dz}: {e}"))?;
    set_shape(c, 0, Shape::new(GeometryKind::Body, solid, None))
}

fn boolean(c: &mut Call) -> Result<(), String> {
    let op = c.option_text("operation").trim().to_ascii_lowercase();
    let tools = list_shapes(c, 1)?;
    if tools.len() > MAX_TOOLS {
        return Err(format!(
            "{} tools are above the limit of {MAX_TOOLS}",
            tools.len()
        ));
    }
    let mut body = input_shape(c, 0, &[GeometryKind::Body], |s| Ok(s.solid.clone()))?;
    let run: fn(&Solid, &Solid) -> _ = match op.as_str() {
        "union" => kangal_kernel::boolean::unite,
        "difference" => kangal_kernel::boolean::subtract,
        "intersection" => kangal_kernel::boolean::intersect,
        _ => {
            return Err(format!(
                "unknown operation '{op}': use union, difference or intersection"
            ))
        }
    };
    for (k, t) in tools.iter().enumerate() {
        if c.cancelled() {
            return Ok(());
        }
        let t = shape(t);
        if t.kind != GeometryKind::Body {
            return Err(format!("tool {} is a {}, not a body", k + 1, t.kind.name()));
        }
        match run(&body, &t.solid).map_err(|e| format!("tool {}: {e}", k + 1))? {
            kangal_kernel::boolean::BooleanResult::Solid { solid, .. } => body = solid,
            kangal_kernel::boolean::BooleanResult::Empty => {
                c.warn(format!("nothing is left after tool {}", k + 1));
                return Ok(());
            }
        }
    }
    set_shape(c, 0, Shape::new(GeometryKind::Body, body, None))
}

// ---- Analysis ----

fn measure_node(c: &mut Call) -> Result<(), String> {
    struct M {
        length: Option<f64>,
        area: Option<f64>,
        volume: Option<f64>,
        centroid: Option<DVec3>,
        bounds: Option<(DVec3, DVec3, bool)>,
        exact: bool,
    }
    let m = input_shape(
        c,
        0,
        &[
            GeometryKind::Curve,
            GeometryKind::Surface,
            GeometryKind::Body,
        ],
        |s| {
            let mut m = M {
                length: None,
                area: None,
                volume: None,
                centroid: None,
                bounds: s.bounds(),
                exact: true,
            };
            match s.kind {
                GeometryKind::Curve => {
                    let (mut len, mut moment) = (0.0, DVec3::ZERO);
                    for e in &s.solid.edges {
                        let l = measure::curve_length(&e.curve, e.t0, e.t1);
                        m.exact &= l.exact;
                        len += l.value;
                        // The centroid of the edge, by its length.
                        const N: usize = 32;
                        let mut part = DVec3::ZERO;
                        for k in 0..N {
                            let t = e.t0 + (e.t1 - e.t0) * (k as f64 + 0.5) / N as f64;
                            part += e.curve.eval(t);
                        }
                        moment += part / N as f64 * l.value;
                    }
                    m.length = Some(len);
                    if len > 0.0 {
                        m.centroid = Some(moment / len);
                    }
                }
                GeometryKind::Surface => {
                    let p = measure::sheet_properties(&s.solid).ok_or("the surface has no area")?;
                    m.area = Some(p.area);
                    m.centroid = Some(p.centroid);
                    m.exact &= p.exact;
                }
                _ => {
                    let p = measure::solid_properties(&s.solid).ok_or("the body has no volume")?;
                    m.volume = Some(p.volume);
                    m.area = Some(p.area);
                    m.centroid = Some(p.centroid);
                    m.exact &= p.exact;
                }
            }
            Ok(m)
        },
    )?;
    for (o, v) in [(0, m.length), (1, m.area), (2, m.volume)] {
        if let Some(v) = v {
            c.set(o, num(v));
        }
    }
    if let Some(p) = m.centroid {
        c.set(3, Value::Point(p));
    }
    let mut exact = m.exact;
    if let Some((lo, hi, e)) = m.bounds {
        c.set(4, Value::Point(lo));
        c.set(5, Value::Point(hi));
        exact &= e;
    }
    c.set(6, Value::Bool(exact));
    Ok(())
}

fn closest_point(c: &mut Call) -> Result<(), String> {
    let p = c.vec3(1)?;
    let best = input_shape(
        c,
        0,
        &[
            GeometryKind::Curve,
            GeometryKind::Surface,
            GeometryKind::Body,
        ],
        |s| {
            let from = Target::Point(p);
            let found = if s.kind == GeometryKind::Curve {
                s.solid
                    .edges
                    .iter()
                    .filter_map(|e| {
                        measure::closest(
                            &Target::Curve {
                                curve: e.curve.clone(),
                                range: [e.t0, e.t1],
                            },
                            &from,
                        )
                    })
                    .min_by(|a, b| a.distance.total_cmp(&b.distance))
            } else {
                (0..s.solid.faces.len())
                    .filter_map(|f| {
                        measure::closest(
                            &Target::Face {
                                solid: &s.solid,
                                face: f,
                            },
                            &from,
                        )
                    })
                    .min_by(|a, b| a.distance.total_cmp(&b.distance))
            };
            found.ok_or_else(|| "no closest point was found".to_owned())
        },
    )?;
    c.set(0, Value::Point(best.a));
    c.set(1, num(best.distance));
    Ok(())
}

// ---- Transforms ----

fn moved(c: &mut Call) -> Result<(), String> {
    let v = c.vec3(1)?;
    let t = Transform::translation(v);
    let s = input_shape(c, 0, &ALL, |s| s.transformed(&t))?;
    c.set(0, s.into_value());
    Ok(())
}

fn rotated(c: &mut Call) -> Result<(), String> {
    let (o, d, a) = (c.vec3(1)?, c.vec3(2)?, c.num(3)?);
    let t = Transform::rotation(o, d, a).ok_or("the axis has no direction")?;
    let s = input_shape(c, 0, &ALL, |s| s.transformed(&t))?;
    c.set(0, s.into_value());
    Ok(())
}

fn mirrored(c: &mut Call) -> Result<(), String> {
    let p = kplane(&c.plane(1)?)?;
    let t = Transform::mirror(&p);
    let s = input_shape(c, 0, &ALL, |s| s.transformed(&t))?;
    c.set(0, s.into_value());
    Ok(())
}

fn scaled(c: &mut Call) -> Result<(), String> {
    let (o, k) = (c.vec3(1)?, c.num(2)?);
    let s = input_shape(c, 0, &ALL, |s| s.scaled(o, k))?;
    c.set(0, s.into_value());
    Ok(())
}

pub const ALL: [GeometryKind; 3] = [
    GeometryKind::Curve,
    GeometryKind::Surface,
    GeometryKind::Body,
];

/// Every geometry node, for the part's registry.
pub fn geometry_nodes() -> Vec<NodeDef> {
    let (cu, so, an, tr) = (
        Group::Curves,
        Group::Solids,
        Group::Analysis,
        Group::Transform,
    );
    let origin = || Value::Point(DVec3::ZERO);
    let curve_in = || port("curve", T::Curve, "The curve.");
    let geometry_in = || port("geometry", T::Geometry, "The curve, surface or body.");
    let geometry_out = || port("geometry", T::Geometry, "The geometry moved.");
    vec![
        node(
            "curve.line@1",
            "Line",
            cu,
            "Makes the straight line from a start point to an end point.",
            vec![
                port("start", T::Point, "Where it starts.").default(origin()),
                port("end", T::Point, "Where it ends.").default(Value::Point(DVec3::X * 10.0)),
            ],
            vec![port("curve", T::Curve, "The line.")],
            vec![],
            line,
        ),
        node(
            "curve.circle@1",
            "Circle",
            cu,
            "Makes a circle in a plane, centred on the plane's origin. Give it a list of planes (from a divide or a grid) for a circle at each.",
            vec![
                port("plane", T::Plane, "The plane; its origin is the centre.").default(xy()),
                port("radius", T::Number, "The radius, in mm.").default(num(5.0)),
            ],
            vec![port("curve", T::Curve, "The circle.")],
            vec![],
            circle,
        ),
        node(
            "curve.arc@1",
            "Arc",
            cu,
            "Makes an arc of a circle in a plane, centred on its origin, from a start angle to an end angle (radians, about the plane's normal from its x axis).",
            vec![
                port("plane", T::Plane, "The plane; its origin is the centre.").default(xy()),
                port("radius", T::Number, "The radius, in mm.").default(num(5.0)),
                port("start", T::Number, "The start angle, in radians.").default(num(0.0)),
                port("end", T::Number, "The end angle, in radians.")
                    .default(num(std::f64::consts::PI)),
            ],
            vec![port("curve", T::Curve, "The arc.")],
            vec![],
            arc,
        ),
        node(
            "curve.rectangle@1",
            "Rectangle",
            cu,
            "Makes a rectangle in a plane, centred on its origin, its sides along the plane's axes.",
            vec![
                port("plane", T::Plane, "The plane; its origin is the centre.").default(xy()),
                port("width", T::Number, "Along the plane's x axis, in mm.").default(num(20.0)),
                port("height", T::Number, "Along the plane's y axis, in mm.").default(num(10.0)),
            ],
            vec![port("curve", T::Curve, "The rectangle.")],
            vec![],
            rectangle,
        ),
        node(
            "curve.polyline@1",
            "Polyline",
            cu,
            "Joins points by straight lines, in order; closed, it comes back to the first point.",
            vec![
                list("points", T::Point, "The points, in order."),
                port("closed", T::Bool, "Come back to the first point.").default(Value::Bool(false)),
            ],
            vec![port("curve", T::Curve, "The polyline.")],
            vec![],
            polyline,
        ),
        node(
            "curve.spline@1",
            "Spline",
            cu,
            "Makes a smooth curve through points, in order. Points in one plane give a planar curve that can be extruded.",
            vec![
                list("points", T::Point, "The points it passes through, in order."),
                port("closed", T::Bool, "A closed, smooth loop.").default(Value::Bool(false)),
            ],
            vec![port("curve", T::Curve, "The spline.")],
            vec![],
            spline,
        ),
        node(
            "curve.offset@1",
            "Offset curve",
            cu,
            "Moves a planar curve sideways in its plane by a distance: a closed curve outward for a positive distance and inward for a negative one, an open curve to the left of its direction. Corners outside are rounded, corners inside trimmed.",
            vec![
                curve_in(),
                port("distance", T::Number, "The distance, in mm.").default(num(1.0)),
            ],
            vec![port("curve", T::Curve, "The offset curve.")],
            vec![],
            offset,
        ),
        node(
            "curve.divide@1",
            "Divide curve",
            cu,
            "Gives points spaced equally along a curve, by count or by distance, with the tangent and a frame square to the curve at each (a closed curve does not repeat its first point).",
            vec![
                curve_in(),
                port("count", T::Integer, "Into how many equal parts (mode count).")
                    .default(Value::Integer(10)),
                port("distance", T::Number, "The length between points, in mm (mode distance).")
                    .default(num(10.0)),
            ],
            vec![
                list("points", T::Point, "The points, from the curve's start."),
                list("tangents", T::Vector, "The unit tangent at each point."),
                list("frames", T::Plane, "The plane at each point square to the curve."),
                list("t", T::Number, "Where each point is, as a share of the length (0 to 1)."),
            ],
            vec![opt(
                "mode",
                Value::Text("count".into()),
                "count: equal parts; distance: a point every distance from the start.",
            )],
            divide,
        ),
        node(
            "curve.evaluate@1",
            "Point on curve",
            cu,
            "Gives the point, tangent and square frame at a share of a curve's length (0 its start, 1 its end).",
            vec![
                curve_in(),
                port("t", T::Number, "The share of the length, 0 to 1.").default(num(0.5)),
            ],
            vec![
                port("point", T::Point, "The point."),
                port("tangent", T::Vector, "The unit tangent."),
                port("frame", T::Plane, "The plane square to the curve there."),
            ],
            vec![],
            evaluate,
        ),
        node(
            "curve.analysis@1",
            "Curve info",
            cu,
            "Gives a curve's length, its two ends, whether it is closed, and its plane when it is planar.",
            vec![curve_in()],
            vec![
                port("length", T::Number, "The length, in mm."),
                port("start", T::Point, "The start point."),
                port("end", T::Point, "The end point."),
                port("closed", T::Bool, "The ends meet."),
                port("plane", T::Plane, "The plane it lies in (nothing when not planar)."),
            ],
            vec![],
            curve_info,
        ),
        node(
            "solid.extrude@1",
            "Extrude",
            so,
            "Makes a body from closed planar curves pushed along their plane's normal, as a Pad does: curves inside others make holes, separate profiles make separate lumps of one body.",
            vec![
                list("profile", T::Curve, "The closed curves, all in one plane."),
                port("height", T::Number, "How far, in mm; negative goes the other way.")
                    .default(num(10.0)),
                port("symmetric", T::Bool, "Half the height on each side of the plane.")
                    .default(Value::Bool(false)),
            ],
            vec![port("body", T::Body, "The body.")],
            vec![],
            extrude,
        ),
        node(
            "solid.revolve@1",
            "Revolve",
            so,
            "Makes a body by turning closed planar curves about an axis in their plane, as a Shaft does.",
            vec![
                list("profile", T::Curve, "The closed curves, all on one side of the axis."),
                port("origin", T::Point, "A point of the axis.").default(origin()),
                port("direction", T::Vector, "The axis direction.")
                    .default(Value::Vector(DVec3::Y)),
                port("angle", T::Number, "The angle, in radians (a full turn at most).")
                    .default(num(TAU)),
            ],
            vec![port("body", T::Body, "The body.")],
            vec![],
            revolve,
        ),
        node(
            "solid.loft@1",
            "Loft",
            so,
            "Makes a closed body through closed planar sections, in order, capped at both ends, as a Multi-sections Solid does.",
            vec![list("sections", T::Curve, "Two or more closed planar curves, in order.")],
            vec![port("body", T::Body, "The body.")],
            vec![],
            loft,
        ),
        node(
            "solid.cap@1",
            "Cap",
            so,
            "Closes a surface into a body: its open boundaries are filled, flat where they are planar.",
            vec![port("surface", T::Surface, "The surface.")],
            vec![port("body", T::Body, "The closed body.")],
            vec![],
            cap,
        ),
        node(
            "solid.box@1",
            "Box",
            so,
            "Makes a box along a plane's axes, from its origin or centred on it.",
            vec![
                port("plane", T::Plane, "The plane.").default(xy()),
                port("x", T::Number, "The size along the plane's x axis, in mm.").default(num(10.0)),
                port("y", T::Number, "The size along the plane's y axis, in mm.").default(num(10.0)),
                port("z", T::Number, "The size along the plane's normal, in mm.").default(num(10.0)),
                port("centred", T::Bool, "Centred on the origin (else it is a corner).")
                    .default(Value::Bool(true)),
            ],
            vec![port("body", T::Body, "The box.")],
            vec![],
            make_box,
        ),
        node(
            "solid.boolean@1",
            "Boolean",
            so,
            "Combines a body with tools, one after the other: union, difference (the tools are cut away) or intersection.",
            vec![
                port("body", T::Body, "The body."),
                list("tools", T::Body, "The tools, in order."),
            ],
            vec![port("body", T::Body, "The result.")],
            vec![opt(
                "operation",
                Value::Text("difference".into()),
                "union, difference or intersection.",
            )],
            boolean,
        ),
        node(
            "geometry.measure@1",
            "Measure",
            an,
            "Measures geometry: a curve's length, a surface's area, a body's volume and area, the centroid and the bounding box. 'exact' tells whether every number is exact (else accurate to about 1e-9).",
            vec![geometry_in()],
            vec![
                port("length", T::Number, "A curve's length, in mm."),
                port("area", T::Number, "The area of a surface or of a body's faces, in mm²."),
                port("volume", T::Number, "A body's volume, in mm³."),
                port("centroid", T::Point, "The centre of the curve, surface or volume."),
                port("min", T::Point, "The low corner of the bounding box."),
                port("max", T::Point, "The high corner of the bounding box."),
                port("exact", T::Bool, "Every number is exact."),
            ],
            vec![],
            measure_node,
        ),
        node(
            "geometry.closest_point@1",
            "Closest point",
            an,
            "Gives the point of a curve, surface or body nearest to a point, and the distance.",
            vec![
                geometry_in(),
                port("point", T::Point, "The point.").default(origin()),
            ],
            vec![
                port("point", T::Point, "The nearest point on the geometry."),
                port("distance", T::Number, "The distance, in mm."),
            ],
            vec![],
            closest_point,
        ),
        node(
            "transform.move@1",
            "Move",
            tr,
            "Moves geometry by a vector.",
            vec![
                geometry_in(),
                port("vector", T::Vector, "The move.").default(Value::Vector(DVec3::Z * 10.0)),
            ],
            vec![geometry_out()],
            vec![],
            moved,
        ),
        node(
            "transform.rotate@1",
            "Rotate",
            tr,
            "Turns geometry about an axis by an angle in radians (right-hand rule).",
            vec![
                geometry_in(),
                port("origin", T::Point, "A point of the axis.").default(origin()),
                port("direction", T::Vector, "The axis direction.")
                    .default(Value::Vector(DVec3::Z)),
                port("angle", T::Number, "The angle, in radians.").default(num(0.0)),
            ],
            vec![geometry_out()],
            vec![],
            rotated,
        ),
        node(
            "transform.mirror@1",
            "Mirror",
            tr,
            "Mirrors geometry in a plane.",
            vec![
                geometry_in(),
                port("plane", T::Plane, "The mirror plane.").default(Value::Plane(EPlane {
                    origin: DVec3::ZERO,
                    x: DVec3::Y,
                    y: DVec3::Z,
                })),
            ],
            vec![geometry_out()],
            vec![],
            mirrored,
        ),
        node(
            "transform.scale@1",
            "Scale",
            tr,
            "Scales geometry about a point by a factor, the same in every direction.",
            vec![
                geometry_in(),
                port("center", T::Point, "The fixed point.").default(origin()),
                port("factor", T::Number, "The factor (above zero).").default(num(1.0)),
            ],
            vec![geometry_out()],
            vec![],
            scaled,
        ),
    ]
}
