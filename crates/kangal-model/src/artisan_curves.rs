// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve tools of Artisan (artisan-core.md §13): curves joined end to end,
//! corners of a curve rounded, curves projected onto surfaces, bodies and
//! planes. Each wraps the kernel operation the matching part tool uses
//! (Join's `sew::join`, the polyline's corner radii, the sketch's corner
//! fillet, Projection's `project_curve`).

use crate::artisan_geometry::{self as geo, Profile, Shape};
use crate::artisan_nodes::{input_shape, kplane, list, list_shapes, node, num, port, shape, xy};
use crate::geom2::{self, End};
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_wire::{curve_offset_3d, GsdWireError};
use kangal_kernel::sew::{join as sew_join, JoinOptions};
use kangal_kernel::tol;
use kangal_kernel::wire_walk::{is_closed, walk, Run};
use kangal_kernel::wireframe::{self as kw, Piece, Target};

/// Two pieces continue each other when their tangents differ by less than
/// this angle (radians): no corner to round there.
const SMOOTH: f64 = 1e-6;

// ---- Join ----

fn join(c: &mut Call) -> Result<(), String> {
    let shapes = list_shapes(c, 0)?;
    if shapes.is_empty() {
        c.warn("no curve to join");
        return Ok(());
    }
    let mut solids = Vec::with_capacity(shapes.len());
    for (k, g) in shapes.iter().enumerate() {
        let s = shape(g);
        if s.kind != GeometryKind::Curve {
            return Err(format!(
                "item {} is a {}, not a curve",
                k + 1,
                s.kind.name()
            ));
        }
        solids.push(&s.solid);
    }
    let joined = sew_join(&solids, &JoinOptions::default())
        .map_err(|e| format!("the curves cannot be joined: {e}"))?;
    // Planar curves in one plane keep their common profile (a planar
    // spline included), so the joined curve can still be extruded.
    let profile = crate::artisan_nodes::common_profile(&shapes).ok();
    let made = match profile {
        Some(p) => Shape::new(GeometryKind::Curve, joined.body, Some(p)),
        None => Shape::of_body(joined.body),
    }?;
    let closed = is_closed(&made.solid);
    c.set(0, made.into_value());
    c.set(1, Value::Bool(closed));
    Ok(())
}

// ---- Fillet ----

/// Lines only (in space or in a plane): the polyline through the corners
/// with a radius at each, as the Polyline tool makes it.
fn fillet_lines(runs: &[Run], closed: bool, r: f64) -> Result<Vec<Piece>, String> {
    let mut pts = vec![runs[0].point(false)];
    pts.extend(runs.iter().map(|x| x.point(true)));
    if closed {
        pts.pop();
    }
    let radii = vec![r; pts.len()];
    kw::polyline(&pts, &radii, closed).map_err(|e| match e {
        kw::WireError::RadiusTooLarge { vertex } => format!(
            "a radius of {r} mm does not fit at corner {} (the lines beside it are too short)",
            vertex + 1
        ),
        e => format!("the corners cannot be rounded: {e}"),
    })
}

/// The end of a 2D curve at `p`.
fn end_at(c: &Curve2, p: DVec2) -> End {
    let (a, b) = match c {
        Curve2::Line { a, b } => (*a, *b),
        Curve2::Arc { start, end, .. } => (*start, *end),
        _ => return End::End,
    };
    if a.distance(p) <= b.distance(p) {
        End::Start
    } else {
        End::End
    }
}

fn other(e: End) -> End {
    match e {
        End::Start => End::End,
        End::End => End::Start,
    }
}

/// Lines and arcs in a plane: each corner rounded as the sketch's Corner
/// tool does, the curves cut back to where the arc touches them.
fn fillet_planar(runs: &[Run], closed: bool, plane: &Plane, r: f64) -> Result<Vec<Curve2>, String> {
    let mut curves: Vec<Curve2> = Vec::with_capacity(runs.len());
    for run in runs {
        let (curve, [t0, t1]) = &run.piece;
        let c2 = match curve {
            Curve::Line(l) => Curve2::Line {
                a: plane.project(l.eval(*t0)),
                b: plane.project(l.eval(*t1)),
            },
            Curve::Circle(k) => {
                let (a, b) = (plane.project(k.eval(*t0)), plane.project(k.eval(*t1)));
                let ccw = k.x.cross(k.y).dot(plane.normal()) > 0.0;
                let (start, end) = if ccw { (a, b) } else { (b, a) };
                Curve2::Arc {
                    center: plane.project(k.center),
                    start,
                    end,
                }
            }
            _ => return Err("only lines and arcs can have their corners rounded".into()),
        };
        curves.push(c2);
    }
    let n = runs.len();
    let joints = if closed { n } else { n - 1 };
    let mut arcs: Vec<Option<Curve2>> = vec![None; n];
    for j in 0..joints {
        let (i, k) = (j, (j + 1) % n);
        let (ta, tb) = (runs[i].tangent(true), runs[k].tangent(false));
        if ta.angle_between(tb) <= SMOOTH {
            continue;
        }
        let corner = plane.project(runs[i].point(true));
        let (a, b) = (&curves[i].clone(), &curves[k].clone());
        let (ea, eb) = (end_at(a, corner), end_at(b, corner));
        let best = geom2::fillets(a, b, r)
            .into_iter()
            .filter(|f| {
                f.keep1 == other(ea)
                    && f.keep2 == other(eb)
                    && geom2::contains(a, f.t1)
                    && geom2::contains(b, f.t2)
            })
            .min_by(|p, q| {
                p.center
                    .distance(corner)
                    .total_cmp(&q.center.distance(corner))
            })
            .ok_or_else(|| {
                format!(
                    "a radius of {r} mm does not fit at corner {} (the curves beside it are too short)",
                    j + 1
                )
            })?;
        curves[i] = geom2::with_end(a, ea, best.t1).ok_or("a curve cannot be cut back")?;
        curves[k] = geom2::with_end(b, eb, best.t2).ok_or("a curve cannot be cut back")?;
        arcs[i] = Some(geom2::fillet_arc(&best).0);
    }
    let mut out = Vec::with_capacity(2 * n);
    for (c, a) in curves.into_iter().zip(arcs) {
        out.push(c);
        out.extend(a);
    }
    Ok(out)
}

fn fillet(c: &mut Call) -> Result<(), String> {
    let r = c.num(1)?;
    if !r.is_finite() || r < 0.0 {
        return Err(format!("the radius must be zero or above (it is {r})"));
    }
    let made = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        let runs = walk(&s.solid);
        if runs.is_empty() {
            return Err("the curve has no edge".into());
        }
        // One chain: every run starts where the one before ends.
        let connected = runs
            .windows(2)
            .all(|w| w[0].point(true).distance(w[1].point(false)) <= tol::LINEAR);
        if !connected {
            return Err("the curve is in several pieces: join it into one first".into());
        }
        let closed = is_closed(&s.solid);
        if r <= tol::LINEAR {
            return Ok(None);
        }
        let lines = runs.iter().all(|x| matches!(x.piece.0, Curve::Line(_)));
        if lines {
            return Shape::of_pieces(&fillet_lines(&runs, closed, r)?).map(Some);
        }
        let plane =
            s.profile.as_ref().map(|p| p.plane).ok_or(
                "only lines, or lines and arcs in one plane, can have their corners rounded",
            )?;
        let curves = fillet_planar(&runs, closed, &plane, r)?;
        Shape::of_profile(Profile { plane, curves }).map(Some)
    })?;
    match made {
        Some(s) => c.set(0, s.into_value()),
        // A radius of zero: the curve as it is.
        None => {
            let g = c.geometry(0)?;
            c.set(0, Value::Geometry(g));
        }
    }
    Ok(())
}

// ---- Project ----

/// `dir` as a direction, or None for along the normals.
fn direction(dir: DVec3) -> Option<DVec3> {
    (dir.length() > tol::LINEAR).then(|| dir.normalize())
}

fn project_onto(c: &mut Call, targets: &[Target], dir: Option<DVec3>) -> Result<(), String> {
    let pieces = input_shape(c, 0, &[GeometryKind::Curve], |s| Ok(geo::pieces(&s.solid)))?;
    let mut out = Vec::new();
    for p in &pieces {
        if c.cancelled() {
            return Ok(());
        }
        match kw::project_curve(p, targets, dir) {
            Ok(got) => out.extend(got),
            Err(kw::WireError::NoResult | kw::WireError::Beside { .. }) => {}
            Err(e) => return Err(format!("the curve cannot be projected: {e}")),
        }
    }
    if out.is_empty() {
        c.warn("no part of the curve falls on the support");
        return Ok(());
    }
    let s = Shape::of_pieces(&out)?;
    c.set(0, s.into_value());
    Ok(())
}

fn project(c: &mut Call) -> Result<(), String> {
    let dir = direction(c.vec3(2)?);
    let onto = c.geometry(1)?;
    let s = onto
        .downcast::<Shape>()
        .ok_or("the support was not made by this part")?;
    if s.kind == GeometryKind::Curve {
        return Err("a curve is projected onto a surface or a body, not onto a curve".into());
    }
    let targets = kw::faces_of(&s.solid);
    project_onto(c, &targets, dir)
}

fn project_plane(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(1)?)?;
    let dir = direction(c.vec3(2)?);
    if let Some(d) = dir {
        if d.dot(plane.normal()).abs() <= 1e-9 {
            return Err("the direction lies in the plane: nothing reaches it".into());
        }
    }
    project_onto(c, &[Target::Plane(plane)], dir)
}

// ---- Offset in space ----

/// What the 3D Curve Offset refuses, with what helps.
fn offset_refused(e: GsdWireError) -> String {
    match e {
        GsdWireError::AlongPull => {
            "the curve runs along the direction somewhere: there is no side to offset to".into()
        }
        GsdWireError::Fold => {
            "the distance is larger than the curve's radius: the offset would fold".into()
        }
        GsdWireError::ConcaveCorner { .. } => {
            "the offsets do not meet at a sharp corner: round it with Fillet curve corners first"
                .into()
        }
        e => format!("no offset: {e}"),
    }
}

fn offset_space(c: &mut Call) -> Result<(), String> {
    let (by, up) = (c.num(1)?, c.vec3(2)?);
    let made = input_shape(c, 0, &[GeometryKind::Curve], |s| {
        if by == 0.0 {
            return Shape::new(GeometryKind::Curve, s.solid.clone(), s.profile.clone());
        }
        let pieces = geo::pieces(&s.solid);
        Shape::of_pieces(&curve_offset_3d(&pieces, up, by).map_err(offset_refused)?)
    })?;
    c.set(0, made.into_value());
    Ok(())
}

/// The curve tools, for the part's registry.
pub fn curve_tool_nodes() -> Vec<NodeDef> {
    let cu = Group::Curves;
    let curve_in = || port("curve", T::Curve, "The curve.");
    let zero = || Value::Vector(DVec3::ZERO);
    vec![
        node(
            "curve.join@1",
            "Join curves",
            cu,
            "Joins curves whose ends meet into one curve, in any order and direction, as the Join tool does; curves that do not all meet in one chain are refused with the widest gap.",
            vec![list("curves", T::Curve, "The curves to join.")],
            vec![
                port("curve", T::Curve, "The joined curve."),
                port("closed", T::Bool, "Its two ends meet."),
            ],
            vec![],
            join,
        ),
        node(
            "curve.fillet@1",
            "Fillet curve corners",
            cu,
            "Rounds every sharp corner of a curve with an arc of a radius, tangent to both sides: lines in space as a polyline's corners, lines and arcs in a plane as the sketch's Corner tool. Smooth joints stay as they are.",
            vec![
                curve_in(),
                port("radius", T::Number, "The corner radius, in mm (0 leaves the corners sharp).")
                    .default(num(2.0)),
            ],
            vec![port("curve", T::Curve, "The curve with rounded corners.")],
            vec![],
            fillet,
        ),
        node(
            "curve.project@1",
            "Project curve",
            cu,
            "Projects a curve onto a surface or the faces of a body, square to them or along a direction; the parts that fall beside the faces are left out.",
            vec![
                curve_in(),
                port("onto", T::Geometry, "The surface or body to project onto."),
                port("direction", T::Vector, "The direction to project along; zero projects square to the faces.")
                    .default(zero()),
            ],
            vec![port("curve", T::Curve, "The projected curve.")],
            vec![],
            project,
        ),
        node(
            "curve.project_plane@1",
            "Project curve on plane",
            cu,
            "Projects a curve onto a plane, square to it or along a direction; lines, arcs and splines keep their exact form.",
            vec![
                curve_in(),
                port("plane", T::Plane, "The plane.").default(xy()),
                port("direction", T::Vector, "The direction to project along; zero projects square to the plane.")
                    .default(zero()),
            ],
            vec![port("curve", T::Curve, "The projected curve.")],
            vec![],
            project_plane,
        ),
        node(
            "curve.offset_space@1",
            "Offset curve in space",
            cu,
            "Moves every point of a curve, planar or not, sideways by a distance: square to the curve and to a direction (the side a road's edge takes from its centre line, with the direction up). Corners are rounded on the outside and trimmed on the inside.",
            vec![
                curve_in(),
                port("distance", T::Number, "How far, in mm; negative goes to the other side.")
                    .default(num(2.0)),
                port("direction", T::Vector, "The direction the side is square to (up).")
                    .default(Value::Vector(DVec3::Z)),
            ],
            vec![port("curve", T::Curve, "The offset curve.")],
            vec![],
            offset_space,
        ),
    ]
}
