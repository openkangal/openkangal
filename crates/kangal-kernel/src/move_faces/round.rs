// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds between two faces, found and laid anew, and where two smooth faces
//! touch (docs/design/move-face.md §2).

use crate::brep::{EdgeId, FaceId, Solid};
use crate::geom::{Frame, Plane};
use crate::shell::offset::{solve_rows, CLOSE};
use crate::surface::{Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::DVec3;

/// Faces that meet within this (sine) count as smooth: 0.5 degrees, for the
/// faces of files that are not exact.
const SMOOTH: f64 = 0.0087;

/// Below this sine two planes hold no round: 1 degree.
const FLAT: f64 = 0.01745;

/// Do faces `a` and `b` run smoothly into each other along edge `e`?
pub(super) fn smooth(solid: &Solid, e: EdgeId, a: FaceId, b: FaceId) -> bool {
    let edge = &solid.edges[e];
    let p = edge.eval(0.5 * (edge.t0 + edge.t1));
    let normal = |f: FaceId| {
        let face = &solid.faces[f];
        face.normal(face.surface.project(p))
    };
    let (na, nb) = (normal(a), normal(b));
    na.dot(nb) > 0.0 && na.cross(nb).length() < SMOOTH
}

/// The faces smooth to `f`, with the edges.
pub(super) fn smooth_neighbours(solid: &Solid, f: FaceId) -> Vec<(EdgeId, FaceId)> {
    let mut out = Vec::new();
    for ce in solid.faces[f].loops.iter().flatten() {
        if solid.edges[ce.edge].seam {
            continue;
        }
        for g in solid.edge_faces(ce.edge) {
            if g != f && smooth(solid, ce.edge, f, g) {
                out.push((ce.edge, g));
            }
        }
    }
    out
}

/// The radius of a bore, a pin or the ball of a round.
pub(super) fn radius(s: &Surface) -> Option<f64> {
    match s {
        Surface::Cylinder(c) => Some(c.radius),
        Surface::Torus(t) => Some(t.minor),
        Surface::Sphere(s) => Some(s.radius),
        _ => None,
    }
}

/// Are these pieces of one cylinder?
pub(super) fn one_cylinder(a: &Surface, b: &Surface) -> bool {
    let (Surface::Cylinder(a), Surface::Cylinder(b)) = (a, b) else {
        return false;
    };
    let d = b.frame.origin - a.frame.origin;
    a.frame.z.cross(b.frame.z).length() < 1e-6
        && d.reject_from_normalized(a.frame.z).length() < 1e-4
        && (a.radius - b.radius).abs() < 1e-4
}

/// The two faces the round `f` lies between: smooth to it across the edges
/// that run along it. `None` when it is no such round.
pub(super) fn supports(solid: &Solid, f: FaceId) -> Option<[FaceId; 2]> {
    let s = &solid.faces[f].surface;
    let across = match s {
        Surface::Cylinder(_) => 1,
        Surface::Torus(_) => 0,
        _ => return None,
    };
    // One face for each of the two sides, told apart by the angle.
    let mut sides: Vec<(f64, FaceId)> = Vec::new();
    for (e, g) in smooth_neighbours(solid, f) {
        if one_cylinder(s, &solid.faces[g].surface) {
            continue;
        }
        let edge = &solid.edges[e];
        let t = 0.5 * (edge.t0 + edge.t1);
        let uv = s.project(edge.eval(t));
        let along = s.d1(uv)[across].normalize_or_zero();
        if edge.curve.d1(t).normalize_or_zero().cross(along).length() > 1e-3 {
            continue;
        }
        let angle = if across == 1 { uv.x } else { uv.y };
        if !sides.iter().any(|s| (s.0 - angle).abs() < 1e-3) {
            sides.push((angle, g));
        }
    }
    match sides[..] {
        [(_, a), (_, b)] if a != b => Some([a, b]),
        _ => None,
    }
}

/// The round of radius `r` in the place of `old`, which lay between the
/// surfaces `was`, between those surfaces as they are now.
pub(super) fn between(
    old: &Surface,
    was: [&Surface; 2],
    now: [&Surface; 2],
    r: f64,
) -> Option<Surface> {
    match (old, was, now) {
        (
            Surface::Cylinder(c),
            [Surface::Plane(a), Surface::Plane(b)],
            [Surface::Plane(a1), Surface::Plane(b1)],
        ) => {
            let (na, nb) = (a1.normal(), b1.normal());
            let across = na.cross(nb);
            if across.length() < FLAT {
                return None;
            }
            // The axis keeps its side of both planes.
            let level = |was: &Plane, now: &Plane| {
                let side = (c.frame.origin - was.origin).dot(was.normal()).signum();
                now.origin.dot(now.normal()) + side * r
            };
            let (da, db) = (level(a, a1), level(b, b1));
            let z = across.normalize() * across.dot(c.frame.z).signum();
            let dz = c.frame.origin.dot(z);
            let det = na.dot(nb.cross(z));
            let at = (nb.cross(z) * da + z.cross(na) * db + na.cross(nb) * dz) / det;
            let frame = Frame::new(at, z, c.frame.x).or_else(|| Frame::new(at, z, c.frame.y))?;
            Some(Surface::Cylinder(Cylinder { frame, radius: r }))
        }
        (Surface::Torus(_), [Surface::Cylinder(_), Surface::Plane(_)], _) => {
            between(old, [was[1], was[0]], [now[1], now[0]], r)
        }
        (
            Surface::Torus(t),
            [Surface::Plane(p), Surface::Cylinder(k)],
            [Surface::Plane(p1), Surface::Cylinder(k1)],
        ) => {
            let axis = k1.frame.z;
            let n = p1.normal();
            let of = (t.frame.origin - k.frame.origin).reject_from_normalized(k.frame.z);
            if n.cross(axis).length() > 1e-9 || of.length() > CLOSE {
                return None;
            }
            let side = (t.frame.origin - p.origin).dot(p.normal()).signum();
            let o = k1.frame.origin;
            let at = o + axis * (((p1.origin - o).dot(n) + side * r) / axis.dot(n));
            let major = k1.radius + (t.major - k.radius).signum() * r;
            if major - r <= 10.0 * tol::LINEAR {
                return None;
            }
            let z = axis * axis.dot(t.frame.z).signum();
            Some(Surface::Torus(Torus {
                frame: Frame::new(at, z, t.frame.x)?,
                major,
                minor: r,
            }))
        }
        _ => None,
    }
}

/// The ball of radius `r` where the rounds with these axes meet.
pub(super) fn ball(old: &Sphere, axes: &[&Cylinder], r: f64) -> Option<Surface> {
    let from = old.frame.origin;
    let rows: Vec<(DVec3, f64)> = axes
        .iter()
        .flat_map(|c| {
            let d = c.frame.origin - from;
            [(c.frame.x, c.frame.x.dot(d)), (c.frame.y, c.frame.y.dot(d))]
        })
        .collect();
    let at = from + solve_rows(&rows);
    let off = |c: &&Cylinder| {
        (at - c.frame.origin)
            .reject_from_normalized(c.frame.z)
            .length()
    };
    let meet = axes.len() >= 2
        && axes
            .iter()
            .all(|c| off(c) <= CLOSE && (c.radius - r).abs() <= CLOSE);
    meet.then(|| {
        Surface::Sphere(Sphere {
            frame: Frame {
                origin: at,
                ..old.frame
            },
            radius: r,
        })
    })
}

/// Where two surfaces touch along a line: a surface that crosses the first of
/// the two (`false`) or the second (`true`) there. `None` when they do not
/// touch along one.
pub(super) fn contact(a: &Surface, b: &Surface) -> Option<(bool, Surface)> {
    touch(a, b)
        .map(|s| (false, s))
        .or_else(|| touch(b, a).map(|s| (true, s)))
}

/// [`contact`] crossing `a`, for the pairs in this order.
fn touch(a: &Surface, b: &Surface) -> Option<Surface> {
    let plane = |origin: DVec3, normal: DVec3| {
        let hint = if normal.x.abs() < 0.9 {
            DVec3::X
        } else {
            DVec3::Y
        };
        let f = Frame::new(origin, normal, hint)?;
        Some(Surface::Plane(Plane {
            origin,
            x: f.x,
            y: f.y,
        }))
    };
    match (a, b) {
        (Surface::Plane(p), Surface::Cylinder(c)) => {
            let n = p.normal();
            let d = (c.frame.origin - p.origin).dot(n).abs();
            let touches = c.frame.z.dot(n).abs() < 1e-7 && (d - c.radius).abs() <= CLOSE;
            touches.then(|| plane(c.frame.origin, c.frame.z.cross(n)))?
        }
        (Surface::Plane(p), Surface::Torus(t)) => {
            let n = p.normal();
            let d = (t.frame.origin - p.origin).dot(n).abs();
            let touches = t.frame.z.cross(n).length() < 1e-7 && (d - t.minor).abs() <= CLOSE;
            touches.then_some(Surface::Cylinder(Cylinder {
                frame: t.frame,
                radius: t.major,
            }))
        }
        (Surface::Cylinder(c), Surface::Torus(t)) => {
            let d = t.frame.origin - c.frame.origin;
            let off = d.reject_from_normalized(c.frame.z).length();
            if c.frame.z.cross(t.frame.z).length() < 1e-7 {
                // About one axis: along the torus.
                let rim = (c.radius - t.major).abs();
                return (off <= CLOSE && (rim - t.minor).abs() <= CLOSE)
                    .then(|| plane(t.frame.origin, t.frame.z))?;
            }
            // The straight round that runs on into the bent one.
            let runs_on = c.frame.z.dot(t.frame.z).abs() < 1e-7
                && d.dot(t.frame.z).abs() <= CLOSE
                && (off - t.major).abs() <= CLOSE
                && (c.radius - t.minor).abs() <= CLOSE;
            runs_on.then(|| plane(t.frame.origin, c.frame.z))?
        }
        (Surface::Cylinder(c), Surface::Sphere(s)) => {
            let off = (s.frame.origin - c.frame.origin).reject_from_normalized(c.frame.z);
            let touches = off.length() <= CLOSE && (c.radius - s.radius).abs() <= CLOSE;
            touches.then(|| plane(s.frame.origin, c.frame.z))?
        }
        (Surface::Cylinder(c), Surface::Cylinder(k)) => {
            let d = (k.frame.origin - c.frame.origin).reject_from_normalized(c.frame.z);
            let l = d.length();
            let touches = c.frame.z.cross(k.frame.z).length() < 1e-7
                && l > CLOSE
                && ((l - c.radius - k.radius).abs() <= CLOSE
                    || (l - (c.radius - k.radius).abs()).abs() <= CLOSE);
            touches.then(|| plane(c.frame.origin, c.frame.z.cross(d)))?
        }
        _ => None,
    }
}
