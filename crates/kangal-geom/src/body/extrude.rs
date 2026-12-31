// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface extrusion: profile paths swept along a direction into a sheet
//! (Surface Design's Extrude, docs/design/surface-extrude-revolve.md).
//!
//! Every edge of a path sweeps one face between the profile moved to `h0`
//! and to `h1` along the direction; neighbouring edges share the straight
//! edge swept by the point between them, so a chain gives one connected
//! sheet, a closed path a tube (no caps). Along the plane normal the faces
//! are analytic as a Pad's (line: plane, arc: cylinder, spline: extrusion
//! surface); along an oblique direction a line still sweeps a plane, an arc
//! or a spline a ruled rational B-spline surface (exact).

use super::{assign_shells, orient_sheet, BodyError};
use crate::brep::{CoEdge, Solid, VertexId};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::check::check_sheet;
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::profile::{arc_mid, Path, Seg};
use crate::spline::PlanarSpline;
use crate::surface::{Cylinder, Surface};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// How far from the plane normal a direction may be and still be treated
/// as the normal (analytic side faces).
const ALONG_NORMAL: f64 = 1e-12;

/// The smallest sine between the direction and the profile plane.
const MIN_SINE: f64 = 1e-6;

/// The sheet swept by `paths` (in the frame of `plane`) along `dir` from
/// `h0` to `h1 > h0` (distances along the unit direction: a profile point
/// `p` sweeps `p + dir·h`). Returns the sheet and, for every face in order,
/// the index of the profile curve that swept it (`Path::src`).
///
/// Passes [`check_sheet`]; every path is one connected piece (shell),
/// oriented alike. Refused: no path, a direction that is zero, not finite
/// or lies in the plane, an empty or non-finite range.
pub fn extrude_sheet(
    plane: &Plane,
    paths: &[Path],
    dir: DVec3,
    h0: f64,
    h1: f64,
) -> Result<(Solid, Vec<usize>), BodyError> {
    if paths.is_empty() || paths.iter().any(|p| p.segs.is_empty()) {
        return Err(BodyError::Empty);
    }
    if !dir.is_finite() || dir.length() <= tol::PARAM {
        return Err(BodyError::BadValue("the direction has no length"));
    }
    let dir = dir.normalize();
    let normal = plane.normal();
    let sine = dir.dot(normal).abs();
    if sine <= MIN_SINE {
        return Err(BodyError::BadValue(
            "the direction lies in the profile plane",
        ));
    }
    if !h0.is_finite() || !h1.is_finite() || h1 - h0 <= tol::LINEAR {
        return Err(BodyError::BadValue("empty or non-finite extrusion range"));
    }
    let along_normal = 1.0 - sine <= ALONG_NORMAL;
    let mut s = Solid::default();
    let mut src = Vec::new();
    for path in paths {
        let path = if along_normal {
            path.clone()
        } else {
            split_whole_circle(path)
        };
        sweep_path(&mut s, &mut src, plane, &path, dir, h0, h1, along_normal)?;
    }
    assign_shells(&mut s);
    orient_sheet(&mut s)?;
    check_sheet(&s).map_err(BodyError::InvalidResult)?;
    Ok((s, src))
}

/// A whole circle as two half circles (a ruled B-spline face cannot wrap
/// around with a seam); other paths unchanged.
fn split_whole_circle(path: &Path) -> Path {
    match &path.segs[..] {
        [Seg::Arc { center, radius, .. }] if path.is_whole(0) => {
            let (c, r) = (*center, *radius);
            let half = Seg::Arc {
                center: c,
                radius: r,
                ccw: true,
            };
            Path {
                points: vec![c + DVec2::new(r, 0.0), c - DVec2::new(r, 0.0)],
                segs: vec![half.clone(), half],
                src: vec![path.src[0]; 2],
                closed: true,
            }
        }
        _ => path.clone(),
    }
}

/// The in-plane axes of the circle of arc edge `i`, turned so the arc is
/// centred on parameter π (its range never wraps); a whole circle keeps the
/// plane's axes (its point is at parameter 0).
fn arc_axes(plane: &Plane, path: &Path, i: usize) -> (DVec3, DVec3) {
    let Seg::Arc { center, ccw, .. } = path.segs[i] else {
        return (plane.x, plane.y);
    };
    if path.is_whole(i) {
        return (plane.x, plane.y);
    }
    let (a, b) = (path.points[i], path.end_of(i));
    let (from, to) = if ccw { (a, b) } else { (b, a) };
    let mid = arc_mid(center, from, to) - center;
    let x2 = (-mid).normalize_or(DVec2::X);
    let y2 = x2.perp();
    (
        plane.x * x2.x + plane.y * x2.y,
        plane.x * y2.x + plane.y * y2.y,
    )
}

/// The frame of the profile plane moved by `offset` (its `Z` the normal).
fn moved_frame(plane: &Plane, offset: DVec3) -> Frame {
    Frame {
        origin: plane.origin + offset,
        x: plane.x,
        y: plane.y,
        z: plane.normal(),
    }
}

/// Edge `i` of the path moved by `offset`, between the vertices `v`, as a
/// co-edge from point `i` to point `i + 1`.
fn path_edge(
    s: &mut Solid,
    plane: &Plane,
    path: &Path,
    i: usize,
    v: &[VertexId],
    offset: DVec3,
) -> CoEdge {
    let m = v.len();
    let (va, vb) = (v[i], v[(i + 1) % m]);
    match &path.segs[i] {
        Seg::Line => {
            let (pa, pb) = (s.vertices[va], s.vertices[vb]);
            CoEdge::fwd(s.add_edge(
                Curve::Line(Line::through(pa, pb)),
                [0.0, pa.distance(pb)],
                va,
                vb,
                false,
            ))
        }
        Seg::Spline { curve, reversed } => {
            let spline = PlanarSpline {
                frame: moved_frame(plane, offset),
                curve: curve.clone(),
            };
            let (from, to) = if *reversed { (vb, va) } else { (va, vb) };
            let e = s.add_edge(Curve::Spline(spline), curve.domain(), from, to, false);
            if *reversed {
                CoEdge::rev(e)
            } else {
                CoEdge::fwd(e)
            }
        }
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            let (x, y) = arc_axes(plane, path, i);
            let circle = Circle {
                center: plane.point(*center, 0.0) + offset,
                x,
                y,
                radius: *radius,
            };
            if path.is_whole(i) {
                return CoEdge::fwd(s.add_edge(Curve::Circle(circle), [0.0, TAU], va, va, false));
            }
            let (from, to) = if *ccw { (va, vb) } else { (vb, va) };
            let t = |p: DVec3| {
                let d = p - circle.center;
                d.dot(y).atan2(d.dot(x)).rem_euclid(TAU)
            };
            let (t0, t1) = (t(s.vertices[from]), t(s.vertices[to]));
            let e = s.add_edge(Curve::Circle(circle), [t0, t1], from, to, false);
            if *ccw {
                CoEdge::fwd(e)
            } else {
                CoEdge::rev(e)
            }
        }
    }
}

/// The ruled surface between `base` and `base` moved by `step` (degree 1
/// across, `v` from 0 to 1), periodic along the curve when it is.
fn ruled(base: &BsplineCurve, step: DVec3) -> Result<Surface, BodyError> {
    let n = base.points().len();
    let mut points = Vec::with_capacity(2 * n);
    for &p in base.points() {
        points.push(p);
        points.push(p + step);
    }
    let weights = base
        .weights()
        .map(|w| w.iter().flat_map(|&x| [x, x]).collect());
    let surface = BsplineSurface::new_periodic(
        [base.degree(), 1],
        [base.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [n, 2],
        points,
        weights,
        [base.is_periodic(), false],
    )
    .map_err(|_| BodyError::Unsupported {
        what: "a ruled surface over this profile curve",
    })?;
    Ok(Surface::Bspline(Arc::new(surface)))
}

/// The surface swept by edge `i` (whose moved copy at `h0` is the edge
/// `bottom`) along `dir` from `h0` to `h1`.
#[allow(clippy::too_many_arguments)]
fn side_surface(
    s: &Solid,
    plane: &Plane,
    path: &Path,
    i: usize,
    bottom: CoEdge,
    dir: DVec3,
    h0: f64,
    h1: f64,
    along_normal: bool,
) -> Result<Surface, BodyError> {
    let edge = &s.edges[bottom.edge];
    Ok(match &path.segs[i] {
        Seg::Line => {
            let (a, b) = (s.vertices[edge.start], s.vertices[edge.end]);
            let x = (b - a).normalize();
            let y = (dir - x * dir.dot(x)).normalize();
            Surface::Plane(Plane { origin: a, x, y })
        }
        Seg::Arc { center, radius, .. } if along_normal => {
            let (x, y) = arc_axes(plane, path, i);
            Surface::Cylinder(Cylinder {
                frame: Frame {
                    origin: plane.point(*center, 0.0),
                    x,
                    y,
                    z: plane.normal(),
                },
                radius: *radius,
            })
        }
        Seg::Spline { curve, .. } if along_normal => Surface::Extrusion(PlanarSpline {
            frame: moved_frame(plane, DVec3::ZERO),
            curve: curve.clone(),
        }),
        Seg::Arc { .. } => {
            let (base, _) = BsplineCurve::from_curve(&edge.curve, edge.t0, edge.t1)
                .map_err(|_| BodyError::BadValue("an arc that has no NURBS form"))?;
            ruled(&base, dir * (h1 - h0))?
        }
        Seg::Spline { curve, .. } => {
            if path.is_whole(i) && !curve.is_periodic() {
                return Err(BodyError::Unsupported {
                    what: "an oblique extrusion of a closed spline that is not periodic",
                });
            }
            let offset = dir * h0;
            let base = curve.lift(|q| plane.point(q, 0.0) + offset);
            ruled(&base, dir * (h1 - h0))?
        }
    })
}

/// The unit tangent of a co-edge at the middle of its edge, in the
/// direction the co-edge runs, and that middle point.
fn middle(s: &Solid, ce: CoEdge) -> (DVec3, DVec3) {
    let e = &s.edges[ce.edge];
    let tm = (e.t0 + e.t1) / 2.0;
    let dt = (e.t1 - e.t0).abs() * 1e-4;
    let t = (e.curve.eval(tm + dt) - e.curve.eval(tm - dt)).normalize_or_zero();
    (e.curve.eval(tm), if ce.reversed { -t } else { t })
}

/// The faces of one path, appended to `s`; `src` gets the curve of each.
#[allow(clippy::too_many_arguments)]
fn sweep_path(
    s: &mut Solid,
    src: &mut Vec<usize>,
    plane: &Plane,
    path: &Path,
    dir: DVec3,
    h0: f64,
    h1: f64,
    along_normal: bool,
) -> Result<(), BodyError> {
    let m = path.points.len();
    let n = path.segs.len();
    let at = |p: DVec2, h: f64| plane.point(p, 0.0) + dir * h;
    let vb: Vec<VertexId> = path
        .points
        .iter()
        .map(|&p| s.add_vertex(at(p, h0)))
        .collect();
    let vt: Vec<VertexId> = path
        .points
        .iter()
        .map(|&p| s.add_vertex(at(p, h1)))
        .collect();
    let cb: Vec<CoEdge> = (0..n)
        .map(|i| path_edge(s, plane, path, i, &vb, dir * h0))
        .collect();
    let ct: Vec<CoEdge> = (0..n)
        .map(|i| path_edge(s, plane, path, i, &vt, dir * h1))
        .collect();
    // A closed path of one edge: its swept point is the seam.
    let seam = path.closed && m == 1;
    let ev: Vec<usize> = (0..m)
        .map(|k| {
            let (a, b) = (s.vertices[vb[k]], s.vertices[vt[k]]);
            s.add_edge(
                Curve::Line(Line::through(a, b)),
                [0.0, a.distance(b)],
                vb[k],
                vt[k],
                seam,
            )
        })
        .collect();
    let flip = |c: CoEdge| CoEdge {
        edge: c.edge,
        reversed: !c.reversed,
    };
    for i in 0..n {
        let j = (i + 1) % m;
        let surface = side_surface(s, plane, path, i, cb[i], dir, h0, h1, along_normal)?;
        // The loop runs along the profile, up the next point's edge, back
        // along the moved profile and down: counter-clockwise about
        // `travel × dir`, which is the face's outward side.
        let (p, travel) = middle(s, cb[i]);
        let mid = p + dir * ((h1 - h0) / 2.0);
        let outward = travel.cross(dir);
        let reversed = surface.normal(surface.project(mid)).dot(outward) < 0.0;
        s.add_face(
            surface,
            reversed,
            vec![vec![
                cb[i],
                CoEdge::fwd(ev[j]),
                flip(ct[i]),
                CoEdge::rev(ev[i]),
            ]],
        );
        src.push(path.src[i]);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
