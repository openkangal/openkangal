// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-spline piece of a sweep: one face per profile element, its `u`
//! the element (exact NURBS: a line, a rational arc, the spline itself), its
//! `v` a cubic interpolation of the element's control points carried to
//! every section. The motions are rigid, so a rational arc keeps its
//! weights and the interpolated surface passes exactly through every
//! section; at the two end sections it is the section itself, so the caps
//! and the neighbouring pieces meet it exactly.

use super::SweepError;
use crate::brep::{CoEdge, Face, Solid};
use crate::bspline::{Bspline, BsplineCurve, BsplineSurface};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::prism::FaceTag;
use crate::profile::{arc_mid, Loop, Region, Seg};
use crate::surface::Surface;
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

fn flip(c: CoEdge) -> CoEdge {
    CoEdge {
        edge: c.edge,
        reversed: !c.reversed,
    }
}

/// The in-plane axes of the circle of arc edge `i`, turned so the arc is
/// centred on parameter π (as the prism does): its range never wraps.
fn arc_axes(ring: &Loop, i: usize) -> (DVec2, DVec2) {
    let n = ring.points.len();
    let Seg::Arc { center, ccw, .. } = ring.segs[i].clone() else {
        return (DVec2::X, DVec2::Y);
    };
    let (a, b) = (ring.points[i], ring.points[(i + 1) % n]);
    let (from, to) = if ccw { (a, b) } else { (b, a) };
    let mid = arc_mid(center, from, to) - center;
    let x = (-mid).normalize_or(DVec2::X);
    (x, x.perp())
}

/// Element `i` of `ring`, placed in `plane`, as an exact NURBS curve and
/// whether the ring runs along its parameter.
fn element(plane: &Plane, ring: &Loop, i: usize) -> Result<(BsplineCurve, bool), SweepError> {
    let n = ring.points.len();
    let (a, b) = (ring.points[i], ring.points[(i + 1) % n]);
    let bad = |_| SweepError::Unsupported("a profile curve has no NURBS form");
    let lift = |p: DVec2| plane.point(p, 0.0);
    let dir = |v: DVec2| plane.x * v.x + plane.y * v.y;
    match &ring.segs[i] {
        Seg::Line => {
            let len = a.distance(b);
            Ok((
                Bspline::line_segment(lift(a), lift(b), 0.0, len).map_err(bad)?,
                true,
            ))
        }
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            let (x, y) = arc_axes(ring, i);
            let (from, to) = if *ccw { (a, b) } else { (b, a) };
            let angle = |p: DVec2| {
                let d = p - *center;
                d.dot(y).atan2(d.dot(x)).rem_euclid(TAU)
            };
            Ok((
                Bspline::circle_arc(
                    lift(*center),
                    dir(x),
                    dir(y),
                    *radius,
                    angle(from),
                    angle(to),
                )
                .map_err(bad)?,
                *ccw,
            ))
        }
        Seg::Spline { curve, reversed } => Ok((curve.lift(lift), !reversed)),
    }
}

/// `plane` carried by `m`, which may scale.
fn carried(plane: &Plane, m: &Transform) -> Plane {
    Plane {
        origin: m.point(plane.origin),
        x: m.vector(plane.x).normalize(),
        y: m.vector(plane.y).normalize(),
    }
}

/// The edge of element `i` of `ring` in the section `m` (the profile in
/// `plane` carried by `m`), between the section's vertices `v`, as a
/// co-edge from corner `i` to corner `i + 1`.
fn ring_edge(
    s: &mut Solid,
    plane: &Plane,
    ring: &Loop,
    i: usize,
    v: &[usize],
    m: &Transform,
) -> Result<CoEdge, SweepError> {
    let n = ring.points.len();
    let (va, vb) = (v[i], v[(i + 1) % n]);
    Ok(match &ring.segs[i] {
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
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            let (x2, y2) = arc_axes(ring, i);
            let dir = |d: DVec2| m.vector(plane.x * d.x + plane.y * d.y).normalize();
            let circle = Circle {
                center: m.point(plane.point(*center, 0.0)),
                x: dir(x2),
                y: dir(y2),
                radius: *radius * m.vector(plane.x).length(),
            };
            let (from, to) = if *ccw { (va, vb) } else { (vb, va) };
            let t = |p: DVec3| {
                let d = p - circle.center;
                d.dot(circle.y).atan2(d.dot(circle.x)).rem_euclid(TAU)
            };
            let (t0, t1) = (t(s.vertices[from]), t(s.vertices[to]));
            let e = s.add_edge(Curve::Circle(circle), [t0, t1], from, to, false);
            if *ccw {
                CoEdge::fwd(e)
            } else {
                CoEdge::rev(e)
            }
        }
        Seg::Spline { .. } => {
            let (curve, forward) = element(plane, ring, i)?;
            let curve = curve.transformed(m);
            let (from, to) = if forward { (va, vb) } else { (vb, va) };
            let e = s.add_edge(
                Curve::Bspline(Arc::new(curve.clone())),
                curve.domain(),
                from,
                to,
                false,
            );
            if forward {
                CoEdge::fwd(e)
            } else {
                CoEdge::rev(e)
            }
        }
    })
}

/// The surface swept by `curve` (placed in the profile plane) through the
/// sections `moves` at the parameters `params`: `u` the curve, `v` the
/// sweep.
fn swept_surface(
    curve: &BsplineCurve,
    params: &[f64],
    moves: &[Transform],
) -> Result<BsplineSurface, SweepError> {
    let bad = |_| SweepError::Unsupported("the sweep's sections");
    let mut columns = Vec::with_capacity(curve.points().len());
    for &p in curve.points() {
        let col: Vec<DVec3> = moves.iter().map(|m| m.point(p)).collect();
        columns.push(Bspline::interpolate_at(&col, params, 3, false).map_err(bad)?);
    }
    let kv = columns[0].knots().to_vec();
    let nv = columns[0].points().len();
    let nu = columns.len();
    let mut points = Vec::with_capacity(nu * nv);
    for c in &columns {
        points.extend_from_slice(c.points());
    }
    let weights = curve.weights().map(|w| {
        w.iter()
            .flat_map(|&wi| std::iter::repeat_n(wi, nv))
            .collect::<Vec<f64>>()
    });
    BsplineSurface::new(
        [curve.degree(), columns[0].degree()],
        [curve.knots().to_vec(), kv],
        [nu, nv],
        points,
        weights,
    )
    .map_err(|_| SweepError::Unsupported("the sweep's surface"))
}

/// The piece of a sweep through the sections `moves` (motions of the profile
/// in `plane`, scaling it where it changes its size) at the curve parameters `params` (increasing, at
/// least four). `sigma` is `+1` when the profile moves along its plane's
/// normal, `-1` against it. Faces: per region the side faces of every ring
/// element, then the start cap and the end cap.
pub(super) fn general(
    plane: &Plane,
    regions: &[Region],
    params: &[f64],
    moves: &[Transform],
    sigma: f64,
) -> Result<(Solid, Vec<FaceTag>), SweepError> {
    let mut s = Solid::default();
    let mut tags = Vec::new();
    let (m0, m1) = (moves[0], *moves.last().expect("sections"));
    let (v0, v1) = (params[0], *params.last().expect("sections"));
    let normal = plane.normal();
    for region in regions {
        let mut faces = Vec::new();
        let mut start_loops = Vec::new();
        let mut end_loops = Vec::new();
        for ring in std::iter::once(&region.outer).chain(&region.holes) {
            let n = ring.points.len();
            let vs: Vec<usize> = ring
                .points
                .iter()
                .map(|&p| s.add_vertex(m0.point(plane.point(p, 0.0))))
                .collect();
            let ve: Vec<usize> = ring
                .points
                .iter()
                .map(|&p| s.add_vertex(m1.point(plane.point(p, 0.0))))
                .collect();
            let mut elems = Vec::with_capacity(n);
            let mut surfaces = Vec::with_capacity(n);
            for i in 0..n {
                let (curve, forward) = element(plane, ring, i)?;
                surfaces.push(swept_surface(&curve, params, moves)?);
                elems.push((curve, forward));
            }
            // The path of corner i: the iso curve of face i at its start.
            let mut ev = Vec::with_capacity(n);
            for i in 0..n {
                let (curve, forward) = &elems[i];
                let [u0, u1] = curve.domain();
                let iso = surfaces[i]
                    .iso(0, if *forward { u0 } else { u1 })
                    .map_err(|_| SweepError::Unsupported("the sweep's edges"))?;
                ev.push(s.add_edge(Curve::Bspline(Arc::new(iso)), [v0, v1], vs[i], ve[i], false));
            }
            let mut cs = Vec::with_capacity(n);
            let mut ce = Vec::with_capacity(n);
            for i in 0..n {
                cs.push(ring_edge(&mut s, plane, ring, i, &vs, &m0)?);
            }
            for i in 0..n {
                ce.push(ring_edge(&mut s, plane, ring, i, &ve, &m1)?);
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let up = [cs[i], CoEdge::fwd(ev[j]), flip(ce[i]), CoEdge::rev(ev[i])];
                let lp: Vec<CoEdge> = if sigma > 0.0 {
                    up.to_vec()
                } else {
                    up.iter().rev().map(|&c| flip(c)).collect()
                };
                // Outward: the ring's direction × the plane normal (the
                // material is on the left of the ring).
                let (curve, forward) = &elems[i];
                let [u0, u1] = curve.domain();
                let um = (u0 + u1) / 2.0;
                let along = if *forward { 1.0 } else { -1.0 };
                let out = m0.vector(curve.d1(um) * along).cross(m0.vector(normal));
                let surface = &surfaces[i];
                let reversed = surface.normal(DVec2::new(um, v0)).dot(out) < 0.0;
                faces.push(Face {
                    surface: Surface::Bspline(Arc::new(surface.clone())),
                    reversed,
                    loops: vec![lp],
                });
                tags.push(FaceTag::Side { curve: ring.src[i] });
            }
            let forward_ring: Vec<CoEdge> = cs.clone();
            let back_ring: Vec<CoEdge> = (0..n).rev().map(|i| flip(cs[i])).collect();
            let forward_end: Vec<CoEdge> = ce.clone();
            let back_end: Vec<CoEdge> = (0..n).rev().map(|i| flip(ce[i])).collect();
            if sigma > 0.0 {
                start_loops.push(back_ring);
                end_loops.push(forward_end);
            } else {
                start_loops.push(forward_ring);
                end_loops.push(back_end);
            }
        }
        let outer: Vec<usize> = region.outer.src.clone();
        faces.push(Face {
            surface: Surface::Plane(carried(plane, &m0)),
            reversed: sigma > 0.0,
            loops: start_loops,
        });
        tags.push(FaceTag::StartCap {
            outer: outer.clone(),
        });
        faces.push(Face {
            surface: Surface::Plane(carried(plane, &m1)),
            reversed: sigma < 0.0,
            loops: end_loops,
        });
        tags.push(FaceTag::EndCap { outer });
        let mut ids = Vec::with_capacity(faces.len());
        for f in faces {
            ids.push(s.add_face(f.surface, f.reversed, f.loops));
        }
        s.add_lump(ids);
    }
    Ok((s, tags))
}
