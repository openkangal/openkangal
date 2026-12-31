// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an Intersection makes (docs/design/surface-options.md §16): curves
//! or points, lines taken as endless and surfaces carried on past their
//! borders on demand, the point between two lines that pass each other, or
//! the area a surface cuts out of a body.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::extract::element_name;
use crate::wireframe::{failed, gather_all, point_body, wire_body, BodyOf, Geo, Intersection};
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::split::SplitError;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_ops::{
    extrapolate_sheet, Bending, Continuity, ExtrapolateSpec, Extremities, Limit,
};
use kangal_kernel::profile::{Path, Seg};
use kangal_kernel::surface::Surface;
use kangal_kernel::wireframe::{self as kw, Piece, WireError};
use std::sync::Arc;

/// How far a line taken as endless goes from its middle (mm).
const FAR: f64 = 1e5;

/// The wire, points or surface an Intersection makes.
pub fn intersection(
    doc: &Document,
    built: &Build,
    def: &Intersection,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if let Some(cut) = crate::mesh_tools::section::intersection(doc, built, def, body_of) {
        return wire_body(feature, &cut?);
    }
    if def.area {
        return area(doc, built, def, feature, body_of);
    }
    let mut a = gather_all(doc, built, body_of, [&def.first])?;
    let mut b = gather_all(doc, built, body_of, [&def.second])?;
    let far = room(&a) + room(&b);
    for (geo, extended) in [(&mut a, def.extend_first), (&mut b, def.extend_second)] {
        if extended && geo.faces.is_empty() {
            geo.curves = endless(geo)?;
        } else if extended {
            *geo = carried_on(geo, far)?;
        }
    }
    let section = match (a.has_surfaces(), b.has_surfaces()) {
        (true, true) => kw::section(&a.targets(), &b.targets()),
        (true, false) if !b.curves.is_empty() => kw::curve_section(&b.curves, &a.targets()),
        (false, true) if !a.curves.is_empty() => kw::curve_section(&a.curves, &b.targets()),
        (false, false) if !a.curves.is_empty() && !b.curves.is_empty() => {
            match curves_meet(&a.curves, &b.curves) {
                Err(WireError::NoResult) if def.passing => {
                    return point_body(feature, &[between(&a.curves, &b.curves)?]);
                }
                met => met,
            }
        }
        _ => return Err("err_gsd_isect_kinds".into()),
    }
    .map_err(failed)?;
    if !section.curves.is_empty() {
        wire_body(feature, &section.curves)
    } else {
        point_body(feature, &section.points)
    }
}

/// The one straight line of an element, taken as endless.
fn endless(geo: &Geo) -> Result<Vec<Piece>, Failure> {
    match &geo.curves[..] {
        [(Curve::Line(l), [a, b])] if !geo.has_surfaces() => {
            let middle = 0.5 * (a + b);
            Ok(vec![(Curve::Line(*l), [middle - FAR, middle + FAR])])
        }
        _ => Err("err_gsd_isect_line".into()),
    }
}

/// The size of what an element is made of: the diagonal of the box round its
/// edges and curves.
fn room(geo: &Geo) -> f64 {
    let edges = geo.faces.iter().flat_map(|(body, f)| {
        let loops = body.solid.faces[*f].loops.iter().flatten();
        loops.map(|ce| &body.solid.edges[ce.edge])
    });
    let edges = edges.flat_map(|e| (0..=4).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0)));
    let curves = (geo.curves.iter())
        .flat_map(|(c, [a, b])| (0..=4).map(move |k| c.eval(a + (b - a) * k as f64 / 4.0)));
    let ends = edges.chain(curves).fold(None, |ends, p| match ends {
        None => Some((p, p)),
        Some((lo, hi)) => Some((p.min(lo), p.max(hi))),
    });
    ends.map_or(0.0, |(lo, hi): (DVec3, _)| hi.distance(lo))
}

/// A body only looked at: its names say nothing.
fn unnamed(solid: Solid) -> Body {
    let names = (0..solid.faces.len())
        .map(|i| element_name(FeatureId(0), i))
        .collect();
    Body::new(solid, names)
}

/// The surface a plane, a tube or a ball is a part of, `far` to every side of
/// the face `sheet`; `None` for a surface of another kind.
fn whole_surface(surface: &Surface, sheet: &Solid, far: f64) -> Option<Body> {
    let middle = crate::body::face_center(sheet, 0);
    let path = |points: Vec<DVec2>, segs: Vec<Seg>| Path {
        src: vec![0; segs.len()],
        closed: segs.len() == points.len(),
        points,
        segs,
    };
    let swept = |plane: &Plane, path: Path, dir: DVec3, at: f64| {
        let made = kangal_kernel::body::extrude_sheet(plane, &[path], dir, at - far, at + far);
        made.ok().map(|m| m.0)
    };
    let whole = match surface {
        Surface::Plane(p) => {
            let plane = Plane {
                origin: middle,
                x: p.x,
                y: p.normal(),
            };
            let ends = vec![DVec2::new(-far, 0.0), DVec2::new(far, 0.0)];
            swept(&plane, path(ends, vec![Seg::Line]), p.y, 0.0)?
        }
        Surface::Cylinder(c) => {
            let plane = Plane {
                origin: c.frame.origin,
                x: c.frame.x,
                y: c.frame.y,
            };
            let half = Seg::Arc {
                center: DVec2::ZERO,
                radius: c.radius,
                ccw: true,
            };
            let ends = vec![DVec2::new(c.radius, 0.0), DVec2::new(-c.radius, 0.0)];
            let at = (middle - c.frame.origin).dot(c.frame.z);
            swept(&plane, path(ends, vec![half.clone(), half]), c.frame.z, at)?
        }
        Surface::Sphere(b) => {
            let mut ball = kangal_kernel::primitive::make_sphere(&b.frame, b.radius).ok()?;
            kangal_kernel::body::assign_shells(&mut ball);
            ball
        }
        _ => return None,
    };
    Some(unnamed(whole))
}

/// The parts of the way a surface is carried on that are tried: a bent one
/// may fold before it has gone all of it.
const PARTS: [f64; 3] = [1.0, 0.3, 0.1];

/// The surfaces of an element carried on past their borders, `far` or as far
/// as they go: with their bend, or straight where that folds.
fn carried_on(geo: &Geo, far: f64) -> Result<Geo, Failure> {
    let mut bodies: Vec<(&Arc<Body>, Vec<usize>)> = Vec::new();
    for (body, f) in &geo.faces {
        match bodies.iter_mut().find(|b| Arc::ptr_eq(b.0, body)) {
            Some(b) => b.1.push(*f),
            None => bodies.push((body, vec![*f])),
        }
    }
    let mut out = Geo {
        faces: Vec::new(),
        planes: geo.planes.clone(),
        curves: geo.curves.clone(),
        points: geo.points.clone(),
    };
    for (body, faces) in bodies {
        let sheet = kangal_kernel::body::extract_faces(&body.solid, &faces)
            .map_err(|_| Failure::from("err_gsd_isect_carry"))?
            .sheet;
        let border = sheet.free_edges();
        if let [face] = &sheet.faces[..] {
            if let Some(whole) = whole_surface(&face.surface, &sheet, far) {
                let whole = Arc::new(whole);
                let faces = 0..whole.solid.faces.len();
                out.faces.extend(faces.map(|f| (whole.clone(), f)));
                continue;
            }
        }
        let longer = |part: f64, continuity: Continuity| {
            let spec = ExtrapolateSpec {
                limit: Limit::Length(part * far),
                continuity,
                bending: Bending::Even,
                extremities: Extremities::Tangent,
                assemble: true,
            };
            extrapolate_sheet(&sheet, &border, &spec).ok()
        };
        let made = if border.is_empty() {
            sheet.clone()
        } else {
            let ways = PARTS
                .iter()
                .flat_map(|&part| [Continuity::Curvature, Continuity::Tangent].map(|c| (part, c)));
            let mut ways = ways.filter_map(|(part, c)| longer(part, c));
            ways.next().ok_or("err_gsd_isect_carry")?.body
        };
        let made = Arc::new(unnamed(made));
        let faces = 0..made.solid.faces.len();
        out.faces.extend(faces.map(|f| (made.clone(), f)));
    }
    Ok(out)
}

/// The middle of the shortest way between two lines that do not meet.
fn between(a: &[Piece], b: &[Piece]) -> Result<DVec3, Failure> {
    let ([(Curve::Line(l), r)], [(Curve::Line(m), q)]) = (a, b) else {
        return Err("err_gsd_isect_passing".into());
    };
    let (u, v) = (l.dir.normalize(), m.dir.normalize());
    let square = 1.0 - u.dot(v).powi(2);
    if square <= 1e-18 {
        return Err("err_gsd_isect_parallel".into());
    }
    let w = m.origin - l.origin;
    let s = (w.dot(u) - w.dot(v) * u.dot(v)) / square;
    let t = (w.dot(u) * u.dot(v) - w.dot(v)) / square;
    let on = |c: &Curve, range: &[f64; 2], p: DVec3| {
        let near = c.eval(c.project_in(p, range[0], range[1]));
        near.distance(p) <= kangal_kernel::tol::LINEAR
    };
    let (p, q0) = (l.origin + u * s, m.origin + v * t);
    if !on(&a[0].0, r, p) || !on(&b[0].0, q, q0) {
        return Err("err_gsd_no_result".into());
    }
    Ok(0.5 * (p + q0))
}

/// The part of the one element inside the other, a body.
fn area(
    doc: &Document,
    built: &Build,
    def: &Intersection,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let solid = |r: &Reference| match r {
        Reference::Plane(id) => body_of(*id).filter(|b| b.solid.kind() == Some(BodyKind::Solid)),
        _ => None,
    };
    let (body, other) = match (solid(&def.first), solid(&def.second)) {
        (Some(b), None) => (b, &def.second),
        (None, Some(b)) => (b, &def.first),
        _ => return Err("err_gsd_isect_area".into()),
    };
    let sheet =
        crate::cutting::cutter_sheet(doc, built, other, Some(feature), body_of, &body.solid)?;
    let (part, _) =
        kangal_kernel::gsd_ops::inside(&body.solid, &sheet.solid).map_err(|e| match e {
            SplitError::NoIntersection | SplitError::Empty => Failure::from("err_gsd_no_result"),
            SplitError::NotThrough => Failure::from("err_gsd_isect_not_through"),
            _ => Failure::from("err_gsd_isect_area_failed"),
        })?;
    let names = (0..part.faces.len())
        .map(|i| element_name(feature, i))
        .collect();
    Ok(Body::new(part, names))
}

/// Where two sets of curves meet (curve-curve Intersection): the points
/// where they cross or touch, or the curves they share where they run on one
/// carrier.
fn curves_meet(a: &[Piece], b: &[Piece]) -> Result<kw::Section, WireError> {
    let mut out = kw::Section::default();
    for (ca, ra) in a {
        for (cb, rb) in b {
            let met = kangal_kernel::intersect::curve_curve_in(ca, *ra, cb, *rb)
                .map_err(|_| WireError::Empty)?;
            for o in &met.overlaps {
                if (o.a[1] - o.a[0]).abs() > kangal_kernel::tol::PARAM {
                    out.curves.push((ca.clone(), o.a));
                }
            }
            for h in &met.hits {
                let shared = met
                    .overlaps
                    .iter()
                    .any(|o| h.ta >= o.a[0] - 1e-9 && h.ta <= o.a[1] + 1e-9);
                let seen = out
                    .points
                    .iter()
                    .any(|p| p.distance(h.point) <= kangal_kernel::tol::LINEAR);
                if !shared && !seen {
                    out.points.push(h.point);
                }
            }
        }
    }
    if out.curves.is_empty() && out.points.is_empty() {
        return Err(WireError::NoResult);
    }
    Ok(out)
}
