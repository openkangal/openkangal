// SPDX-License-Identifier: AGPL-3.0-or-later
//! Intersections and imprint of two solids on each other
//! (docs/design/booleans.md §3–5).
//!
//! 1. Every edge of one solid is intersected with every face of the other
//!    (`curve_surface_in`; `curve_curve_in` for edges lying in the surface).
//!    Hits inside or on the face become vertices, refined onto the three
//!    surfaces that meet there.
//! 2. Every pair of faces is intersected (`surface_surface`). Coincident
//!    pairs are recorded; exact curves are kept.
//! 3. Every edge is split at every vertex lying on it; every intersection
//!    curve is cut at the vertices lying on it, and each piece inside (or on
//!    the boundary of) both faces becomes a cut edge of the faces it is inside.
//! 4. Coincident faces imprint each other's boundary.
//! 5. Faces with cut edges are rebuilt by the face walk ([`super::graph`]).
//!
//! Edges and vertices of both solids live in one [`Workspace`]: vertices
//! within `LINEAR` are one vertex, and edges with the same ends and the same
//! geometry are one edge, so both solids' pieces share their topology.

use super::chart::{
    face_halves, polygon, polyline_uv, shifts, EdgePoints, FaceChart, UvHalf, Where,
};
use super::crossings::{edges_with_faces, faces_with_faces, EdgeContact, EdgeFace, Lying};
use super::graph::build_faces;
use super::open_edges::{gap_at_ends, OpenEdges};
use super::workspace::Workspace;
use super::{BooleanError, EdgeOrigin, EdgeRef, FaceRef, Operand};
use crate::brep::{CoEdge, Edge, FaceId, Solid};
use crate::bvh::Bvh;
use crate::curve::Curve;
use crate::geom::Plane;
use crate::intersect::{
    signed_distance, Aabb, Coincidence, Contact, CurveSurfaceHit, IsectError, IsectGeom, PointKind,
    SurfaceSurface,
};
use crate::parallel::{map_if, worth_threads};
use crate::surface::Surface;
use crate::tess::face_triangles;
use crate::tol;
use crate::uv::edge_samples;
use crate::CIRCLE_SEGMENTS;
use glam::{DMat3, DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Smallest sine of the angle between two faces along a marched cut edge
/// (crossing cylinders of 2 m with radii 1e-4 mm apart, sine 4.5e-4, are
/// still exact; booleans.md §14).
const NEAR_TANGENT_SINE: f64 = 4e-4;
/// Smallest estimated gap between two faces beside a marched cut edge
/// ([`crate::intersect::sine_and_gap`]): the surfaces must not come within a
/// few tolerances of touching (a topology decided by the tolerance).
const NEAR_TANGENT_GAP: f64 = 10.0 * tol::LINEAR;
/// One input solid prepared for the imprint.
pub(crate) struct Input<'a> {
    pub op: Operand,
    pub solid: &'a Solid,
    pub charts: Vec<Arc<FaceChart>>,
    pub boxes: Vec<Aabb>,
    pub bbox: Aabb,
    pub edge_boxes: Vec<Aabb>,
    /// The two faces using each edge.
    pub(super) edge_faces: Vec<[FaceId; 2]>,
}

fn enlarged(b: Aabb) -> Aabb {
    let m = 0.01 * b.diagonal() + 10.0 * tol::LINEAR;
    Aabb::new(b.min - DVec3::splat(m), b.max + DVec3::splat(m))
}

fn box_of(pts: impl IntoIterator<Item = DVec3>) -> Aabb {
    let (lo, hi) = pts.into_iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    Aabb { min: lo, max: hi }
}

pub(crate) fn overlap(a: &Aabb, b: &Aabb) -> Option<Aabb> {
    let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
    lo.cmple(hi).all().then_some(Aabb { min: lo, max: hi })
}

impl<'a> Input<'a> {
    pub fn new(op: Operand, solid: &'a Solid) -> Result<Input<'a>, BooleanError> {
        // The triangles its check was just made with.
        let samples = edge_samples(solid, CIRCLE_SEGMENTS);
        let tris = face_triangles(solid, &samples, CIRCLE_SEGMENTS);
        // The samples of a short arc are its two ends only; its box must
        // still hold the arc's bulge (a vertex on it would be missed).
        const FEW: usize = 16;
        let bounds: Vec<Vec<DVec3>> = solid
            .edges
            .iter()
            .zip(&samples)
            .map(|(edge, s)| {
                let mut pts = s.clone();
                if pts.len() <= FEW && !matches!(edge.curve, Curve::Line(_)) {
                    let step = (edge.t1 - edge.t0) / FEW as f64;
                    pts.extend((1..FEW).map(|k| edge.eval(edge.t0 + step * k as f64)));
                }
                pts
            })
            .collect();
        let mut charts = Vec::new();
        let made = map_if(worth_threads(solid), solid.faces.len(), |f| {
            FaceChart::shared(&solid.vertices, &solid.edges, &solid.faces[f])
        });
        for (f, chart) in made.into_iter().enumerate() {
            charts.push(chart.map_err(|_| BooleanError::Imprint {
                face: FaceRef {
                    operand: op,
                    face: f,
                },
                what: "input face does not map to its parameter plane",
            })?);
        }
        let mut boxes = Vec::new();
        for (f, face) in solid.faces.iter().enumerate() {
            let t = tris[f].clone().unwrap_or_default();
            let mut pts: Vec<DVec3> = t.iter().flatten().copied().collect();
            for ce in face.loops.iter().flatten() {
                pts.extend_from_slice(&bounds[ce.edge]);
            }
            boxes.push(enlarged(box_of(pts)));
        }
        let edge_boxes = bounds
            .iter()
            .map(|s| enlarged(box_of(s.iter().copied())))
            .collect();
        let mut edge_faces = vec![[usize::MAX; 2]; solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                edge_faces[ce.edge][ce.reversed as usize] = f;
            }
        }
        let bbox = boxes
            .iter()
            .copied()
            .reduce(|a, b| Aabb::new(a.min.min(b.min), a.max.max(b.max)))
            .unwrap_or(Aabb::new(DVec3::ZERO, DVec3::ZERO));
        Ok(Input {
            op,
            solid,
            charts,
            boxes,
            bbox,
            edge_boxes,
            edge_faces,
        })
    }
}

/// Newton on three surfaces (their signed distances) from `x`: the point
/// where they meet, if they meet transversally near `x`.
pub(crate) fn refine3(s: [&Surface; 3], x0: DVec3) -> Option<DVec3> {
    let mut x = x0;
    for _ in 0..10 {
        let d = DVec3::new(
            signed_distance(s[0], x),
            signed_distance(s[1], x),
            signed_distance(s[2], x),
        );
        if d.abs().max_element() <= 1e-14 * (1.0 + x.abs().max_element()) {
            break;
        }
        let n: Vec<DVec3> = s.iter().map(|s| s.normal(s.project(x))).collect();
        let m = DMat3::from_cols(n[0], n[1], n[2]).transpose();
        if m.determinant().abs() < 1e-3 {
            return None;
        }
        x -= m.inverse() * d;
        if !x.is_finite() {
            return None;
        }
    }
    let ok = s
        .iter()
        .all(|s| signed_distance(s, x).abs() <= 1e-3 * tol::LINEAR)
        && x.distance(x0) <= 10.0 * tol::LINEAR;
    ok.then_some(x)
}

/// The point where three surfaces meet for a hit at a small angle: anywhere
/// in its band the edge is within the tolerance of all three, and there the
/// curves of the three meet.
fn refine_in_band(s: [&Surface; 3], edge: &Edge, h: &CurveSurfaceHit) -> Option<DVec3> {
    let mut x = h.point;
    for _ in 0..10 {
        let d = DVec3::from_array(s.map(|s| signed_distance(s, x)));
        let n = s.map(|s| s.normal(s.project(x)));
        let m = DMat3::from_cols(n[0], n[1], n[2]).transpose();
        if m.determinant().abs() < 1e-8 {
            return None;
        }
        x -= m.inverse() * d;
        if !x.is_finite() {
            return None;
        }
    }
    let t = edge.curve.project_in(x, h.band[0], h.band[1]);
    let on = |s: &Surface| signed_distance(s, x).abs() <= 1e-3 * tol::LINEAR;
    (s.into_iter().all(on) && edge.curve.eval(t).distance(x) <= tol::LINEAR).then_some(x)
}

/// A face of an input after the imprint.
#[derive(Clone, Debug)]
pub(crate) struct PieceFace {
    pub op: Operand,
    pub face: FaceId,
    pub surface: Surface,
    pub reversed: bool,
    pub loops: Vec<Vec<CoEdge>>,
    /// The imprint cut the input face.
    pub split: bool,
}

/// A face of A and a face of B that touch along edges of theirs.
pub(crate) struct TouchingPair {
    pub a: FaceId,
    pub b: FaceId,
    pub along: Vec<EdgeContact>,
}

/// A recorded coincident pair of faces.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CoincidentPair {
    pub a: FaceId,
    pub b: FaceId,
    pub kind: Coincidence,
}

pub(crate) struct Imprint {
    pub ws: Workspace,
    pub pieces: Vec<PieceFace>,
    pub coincident: Vec<CoincidentPair>,
    /// Where a face of A and a face of B touch tangentially along a curve
    /// inside both faces (booleans.md §15).
    pub touching: Vec<Touch>,
    pub along_edges: Vec<TouchingPair>,
    /// Two flat or two cylindrical faces nearly lie on each other
    /// ([`nearly_same`]).
    pub nearly: bool,
}

impl Imprint {
    /// Whether a face of one body was found to cross or lie on one of the
    /// other.
    pub fn crosses(&self) -> bool {
        let cut = |o: &EdgeOrigin| matches!(o, EdgeOrigin::Intersection { .. });
        !self.coincident.is_empty() || self.ws.origins.iter().any(cut)
    }
}

/// Sine of the angle below which two planes, or two axes, are nearly one.
const NEARLY: f64 = 1e-3;

/// Distance (mm) below which two such faces nearly coincide.
const NEAR: f64 = 1e-2;

/// Whether two planes or two cylinders that are not one are nearly so in the
/// middle of `region`.
fn nearly_same(a: &Surface, b: &Surface, region: &Aabb) -> bool {
    let c = region.center();
    match (a, b) {
        (Surface::Plane(p), Surface::Plane(q)) => {
            let on_p = c - p.normal() * (c - p.origin).dot(p.normal());
            nearly_parallel(a, b) && (on_p - q.origin).dot(q.normal()).abs() < NEAR
        }
        (Surface::Cylinder(p), Surface::Cylinder(q)) => {
            let (z, w) = (p.frame.z, q.frame.z);
            let foot = |o: DVec3, z: DVec3| o + z * (c - o).dot(z);
            let apart = foot(p.frame.origin, z).distance(foot(q.frame.origin, w));
            z.cross(w).length() < NEARLY && apart + (p.radius - q.radius).abs() < NEAR
        }
        _ => false,
    }
}

/// Whether two flat faces are at less than [`NEARLY`].
fn nearly_parallel(a: &Surface, b: &Surface) -> bool {
    match (a, b) {
        (Surface::Plane(p), Surface::Plane(q)) => p.normal().cross(q.normal()).length() < NEARLY,
        _ => false,
    }
}

/// A point of a tangent contact curve of face `a` of A and face `b` of B
/// inside both faces.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub a: FaceId,
    pub b: FaceId,
    pub point: DVec3,
}

struct Cut {
    a: FaceId,
    b: FaceId,
    curve: Curve,
    window: [f64; 2],
    closed: bool,
    /// The surfaces touch along the curve without crossing.
    tangent: bool,
    /// The [`TouchingPair`] of its faces.
    pair: Option<usize>,
}

/// Whether the span of a cut is in the tube round an edge along which the
/// faces touch: the edge stands for it.
fn beside_edge(c: &Cut, pairs: &[TouchingPair], ta: f64, tb: f64) -> bool {
    let held = |along: &EdgeContact| {
        (0..=8).all(|k| {
            let p = c.curve.eval(ta + (tb - ta) * k as f64 / 8.0);
            along.contact.holds(p, 0.0)
        })
    };
    !c.tangent && c.pair.is_some_and(|k| pairs[k].along.iter().any(held))
}

/// The plane a flat surface lies in: a plane, or a B-spline patch whose
/// control points all lie in one (the end of a twisted body, a face read from
/// a file that has only patches).
fn flat(s: &Surface) -> Option<Plane> {
    let patch = match s {
        Surface::Plane(p) => return Some(*p),
        Surface::Bspline(b) => b,
        _ => return None,
    };
    let [nu, nv] = patch.count();
    let origin = patch.point(0, 0);
    let x = (patch.point(nu - 1, 0) - origin).try_normalize()?;
    let y = patch.point(0, nv - 1) - origin;
    let y = (y - x * y.dot(x)).try_normalize()?;
    let n = x.cross(y);
    let lies = |p: &DVec3| (*p - origin).dot(n).abs() <= 0.1 * tol::LINEAR;
    if !patch.points().iter().all(lies) {
        return None;
    }
    // Turned as the patch is.
    let [[u0, u1], [v0, v1]] = patch.domain();
    let middle = DVec2::new(0.5 * (u0 + u1), 0.5 * (v0 + v1));
    let y = if patch.normal(middle).dot(n) < 0.0 {
        -y
    } else {
        y
    };
    Some(Plane { origin, x, y })
}

/// Two flat surfaces that stay within half the tolerance of each other over the
/// whole `region` are the same plane for this boolean, even when their
/// normals differ by more than `ANGULAR` (a face rotated by 1e-8 rad): their
/// intersection line would be undefined within the tolerance band.
pub(super) fn planes_within_tolerance(
    a: &Surface,
    b: &Surface,
    region: &Aabb,
) -> Option<Coincidence> {
    let [p, q] = [flat(a)?, flat(b)?];
    let (n, m) = (p.normal(), q.normal());
    if n.cross(m).length() > 1e-3 {
        return None;
    }
    let (lo, hi) = (region.min, region.max);
    for k in 0..8 {
        let c = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        // The corner projected onto plane a, measured from plane b.
        let on_a = c - n * (c - p.origin).dot(n);
        if (on_a - q.origin).dot(m).abs() > 0.5 * tol::LINEAR {
            return None;
        }
    }
    Some(if n.dot(m) > 0.0 {
        Coincidence::Same
    } else {
        Coincidence::Opposite
    })
}

/// Parameter interval of a line inside a box (slab method).
pub(crate) fn line_window(origin: DVec3, dir: DVec3, bx: &Aabb) -> Option<[f64; 2]> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        let (o, d) = (origin[k], dir[k]);
        if d.abs() < 1e-15 {
            if o < bx.min[k] || o > bx.max[k] {
                return None;
            }
        } else {
            let (a, b) = ((bx.min[k] - o) / d, (bx.max[k] - o) / d);
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        }
    }
    (lo < hi).then_some([lo, hi])
}

/// Vertices lying on `curve` strictly inside `(lo, hi)` (periodic curves:
/// `(lo, lo + 2π)` when `closed`), sorted by parameter.
fn on_curve(
    ws: &Workspace,
    cands: &[usize],
    curve: &Curve,
    lo: f64,
    hi: f64,
    closed: bool,
    skip: &[usize],
) -> Vec<(f64, usize)> {
    let mut out: Vec<(f64, usize)> = Vec::new();
    for &v in cands {
        if skip.contains(&v) {
            continue;
        }
        let p = ws.verts[v];
        let t = if closed {
            lo + (curve.project(p) - lo).rem_euclid(curve.period().unwrap_or(TAU))
        } else {
            curve.project_in(p, lo, hi)
        };
        if curve.eval(t).distance(p) > tol::LINEAR {
            continue;
        }
        // Inclusive: a ray starts at its apex vertex. Edge splitting drops
        // the edge's own ends separately.
        if closed || (t >= lo && t <= hi) {
            out.push((t, v));
            // An open curve may come back to where it began, as each loop of
            // a figure eight does: the vertex is both its ends.
            let ends = [lo, hi].map(|end| curve.eval(end).distance(p) <= tol::LINEAR);
            if !closed
                && ends == [true, true]
                && curve.eval(0.5 * (lo + hi)).distance(p) > tol::LINEAR
            {
                out.pop();
                out.extend([(lo, v), (hi, v)]);
            }
        }
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    out.dedup_by(|x, y| x.1 == y.1 && x.0 == y.0);
    out
}

fn where_on(chart: &FaceChart, curve: &Curve, ta: f64, tb: f64) -> Where {
    let mut w = Where::Near;
    for f in [0.5, 0.37, 0.63, 0.21, 0.79] {
        w = chart.contains(curve.eval(ta + (tb - ta) * f));
        if w != Where::Near {
            return w;
        }
    }
    w
}

/// Gives a closed cut `c` that meets no vertex where its faces' boxes overlap
/// a place to begin, in `points`: a vertex it passes elsewhere, else a new one.
/// The curve may be an edge of a solid (the rim of a tube on a ball that is in
/// two faces). The edges are split by now: a new vertex on one would cut the
/// next curve along it into pieces that are not the edge's. `false`: the curve
/// is in neither face, and nothing is made of it.
fn begin(
    ws: &mut Workspace,
    c: &Cut,
    charts: [&FaceChart; 2],
    points: &mut Vec<(f64, usize)>,
) -> bool {
    let [lo, hi] = c.window;
    let end = lo + c.curve.period().unwrap_or(TAU);
    let (_, least, most) = super::chart::seg_hull(&c.curve, lo, end);
    let near = ws.vertices_in(&Aabb::new(least, most));
    *points = on_curve(ws, &near, &c.curve, lo, hi, true, &[]);
    if points.is_empty() {
        let at = charts.map(|chart| where_on(chart, &c.curve, lo, end));
        if at.contains(&Where::Out) && !at.contains(&Where::Near) {
            return false;
        }
        points.push((lo, ws.vertex(c.curve.eval(lo))));
    }
    true
}

/// Imprint `inputs[0]` (A) and `inputs[1]` (B) on each other.
/// The face of A and the face of B along the two sides of a sliver: the
/// faces of the intersection edge, else a face of each input edge.
pub(super) fn sliver_faces(inputs: &[Input; 2], origins: &[EdgeOrigin; 2]) -> [FaceId; 2] {
    let mut out = [None, None];
    for o in origins {
        match o {
            EdgeOrigin::Intersection { a, b } => {
                out[0] = out[0].or(Some(*a));
                out[1] = out[1].or(Some(*b));
            }
            EdgeOrigin::Copied(r) | EdgeOrigin::Piece(r) => {
                let k = usize::from(r.operand == Operand::B);
                let f = inputs[k].edge_faces[r.edge][0];
                if f != usize::MAX {
                    out[k] = out[k].or(Some(f));
                }
            }
            EdgeOrigin::Merged(_) => {}
        }
    }
    out.map(|f| f.unwrap_or(0))
}

pub(crate) fn imprint(inputs: &[Input; 2]) -> Result<Imprint, BooleanError> {
    let mut ws = Workspace::default();
    let mut vmap: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    for (k, inp) in inputs.iter().enumerate() {
        vmap[k] = inp.solid.vertices.iter().map(|&p| ws.vertex(p)).collect();
    }
    let mut open = OpenEdges::of(inputs, &vmap);

    // 1. Edges of one solid against faces of the other. The other's face
    // boxes go in a tree, so each edge meets only the faces its box reaches,
    // visited in increasing order as the full loop over faces did (the
    // result does not depend on the tree).
    let trees = inputs
        .each_ref()
        .map(|inp| Bvh::new(&inp.boxes.iter().map(|b| (b.min, b.max)).collect::<Vec<_>>()));
    let mut lying = Lying::new();
    // Points where an edge in a face's surface runs along the face's own
    // edge: known only within a band, taken after those known exactly.
    let mut in_bands = Vec::new();
    for crossing in edges_with_faces(inputs, &trees)? {
        let (e, f) = (crossing.edge, crossing.face);
        let (ix, iy) = (&inputs[crossing.x], &inputs[1 - crossing.x]);
        let (edge, face) = (&ix.solid.edges[e], &iy.solid.faces[f]);
        let hits = match crossing.found {
            EdgeFace::Hits(hits) => hits,
            EdgeFace::Within(along) => {
                lying.insert((crossing.x, e, f));
                for cc in along {
                    for h in cc.hits {
                        let [lo, hi] = h.band_a.map(|t| edge.curve.eval(t));
                        if lo.distance(h.point).max(hi.distance(h.point)) > 2.0 * tol::LINEAR {
                            in_bands.push((edge, h, &face.surface));
                        } else {
                            ws.vertex(h.point);
                        }
                    }
                    for o in cc.overlaps {
                        ws.vertex(edge.curve.eval(o.a[0]));
                        ws.vertex(edge.curve.eval(o.a[1]));
                    }
                }
                continue;
            }
        };
        for h in hits {
            if let Some(open) = &open {
                open.clear(1 - crossing.x, f, h.point)?;
            }
            let w = iy.charts[f].contains(h.point);
            if w == Where::Out {
                continue;
            }
            // A grazing hit is only known within its band (some 1e-3 mm for
            // a curve tangent to the surface): a vertex already there on
            // both the curve and the surface is that point (booleans.md
            // §16).
            let there = ws.vertex_in_band(&edge.curve, h.band, &face.surface, h.point);
            // The faces of an edge with a gap do not meet in it: the point is
            // where the edge itself goes through.
            if let Some(open) = open.as_mut().filter(|_| edge.gap > 0.0) {
                match there {
                    Some(v) => open.on_edge(v, crossing.x, e),
                    None => {
                        let ends = [edge.start, edge.end].map(|v| vmap[crossing.x][v]);
                        open.crossed(&mut ws, (crossing.x, e), f, ends, h.point);
                    }
                }
                continue;
            }
            if there.is_some() {
                continue;
            }
            let [f1, f2] = ix.edge_faces[e];
            let mut p = h.point;
            if !edge.seam && f1 != f2 && f1 != usize::MAX && f2 != usize::MAX {
                let s1 = &ix.solid.faces[f1].surface;
                let s2 = &ix.solid.faces[f2].surface;
                if let Some(q) = refine3([s1, s2, &face.surface], p) {
                    p = q;
                } else if let Some(q) = refine_in_band([s1, s2, &face.surface], edge, &h) {
                    p = q;
                }
            }
            ws.vertex(p);
        }
    }
    for (edge, h, surface) in in_bands {
        if (ws.vertex_in_band(&edge.curve, h.band_a, surface, h.point)).is_none() {
            ws.vertex(h.point);
        }
    }

    // 2. Face pairs.
    let (ia, ib) = (&inputs[0], &inputs[1]);
    let mut cuts = Vec::new();
    let mut coincident = Vec::new();
    let mut along_edges: Vec<TouchingPair> = Vec::new();
    let mut nearly = false;
    // B's face boxes in a tree: each face of A meets only the faces of B
    // whose boxes reach its own, visited in increasing order as the full
    // loop over B did (the result does not depend on the tree).
    for crossing in faces_with_faces(ia, ib, &trees[1], &lying)? {
        let (fa, fb, region) = (crossing.a, crossing.b, crossing.region);
        let pair = (!crossing.contacts.is_empty()).then_some(along_edges.len());
        if pair.is_some() {
            along_edges.push(TouchingPair {
                a: fa,
                b: fb,
                along: crossing.contacts,
            });
        }

        match crossing.found {
            SurfaceSurface::Coincident(kind) => {
                coincident.push(CoincidentPair { a: fa, b: fb, kind })
            }
            SurfaceSurface::Curves { curves, points } => {
                let (sa, sb) = (&ia.solid.faces[fa].surface, &ib.solid.faces[fb].surface);
                nearly |= nearly_same(sa, sb, &region);
                for c in curves {
                    match c.geom {
                        IsectGeom::Exact { curve, range } => {
                            let closed = curve
                                .period()
                                .is_some_and(|p| range[1] - range[0] >= p - tol::PARAM);
                            let window = match curve {
                                Curve::Line(l) => {
                                    let Some(w) = line_window(l.origin, l.dir, &region) else {
                                        continue;
                                    };
                                    let w = [w[0].max(range[0]), w[1].min(range[1])];
                                    if w[0] >= w[1] {
                                        continue;
                                    }
                                    w
                                }
                                _ => range,
                            };
                            cuts.push(Cut {
                                a: fa,
                                b: fb,
                                curve,
                                window,
                                closed,
                                tangent: c.contact == Contact::Tangent,
                                pair,
                            });
                        }
                        IsectGeom::Marched(m) => {
                            // No closed form: the refined skeleton is the
                            // edge curve (booleans.md §14).
                            let window = m.range();
                            let closed = m.is_closed();
                            if window[1] <= tol::LINEAR {
                                continue;
                            }
                            let curve = Curve::Intersection(Arc::new(*m));
                            cuts.push(Cut {
                                a: fa,
                                b: fb,
                                curve,
                                window,
                                closed,
                                tangent: c.contact == Contact::Tangent,
                                pair,
                            });
                        }
                    }
                }
                for p in points {
                    if p.kind == PointKind::Junction
                        && ia.charts[fa].contains(p.point) != Where::Out
                        && ib.charts[fb].contains(p.point) != Where::Out
                    {
                        ws.vertex(p.point);
                    }
                }
            }
        }
    }

    // 3a. Split the input edges at the vertices on them.
    let mut emap: [Vec<Vec<CoEdge>>; 2] = [Vec::new(), Vec::new()];
    for (k, inp) in inputs.iter().enumerate() {
        for (e, edge) in inp.solid.edges.iter().enumerate() {
            let (s, t) = (vmap[k][edge.start], vmap[k][edge.end]);
            let cands = ws.vertices_in(&inp.edge_boxes[e]);
            let splits = on_curve(&ws, &cands, &edge.curve, edge.t0, edge.t1, false, &[s, t]);
            let splits: Vec<(f64, usize)> = splits
                .into_iter()
                .filter(|&(tt, _)| tt > edge.t0 && tt < edge.t1)
                .collect();
            let mut params = vec![(edge.t0, s)];
            params.extend(splits.iter().copied());
            params.push((edge.t1, t));
            let r = EdgeRef {
                operand: inp.op,
                edge: e,
            };
            let origin = if params.len() == 2 {
                EdgeOrigin::Copied(r)
            } else {
                EdgeOrigin::Piece(r)
            };
            let pieces = params
                .windows(2)
                .map(|w| {
                    ws.edge(
                        edge.curve.clone(),
                        [w[0].0, w[1].0],
                        w[0].1,
                        w[1].1,
                        (edge.seam, edge.gap),
                        origin.clone(),
                    )
                })
                .collect();
            emap[k].push(pieces);
        }
    }

    // 3b. Cut the intersection curves.
    let mut face_cuts: [Vec<Vec<CoEdge>>; 2] = [
        vec![Vec::new(); ia.solid.faces.len()],
        vec![Vec::new(); ib.solid.faces.len()],
    ];
    let mut touching = Vec::new();
    for c in &cuts {
        if crate::interrupt::stopped() {
            return Err(BooleanError::Stopped);
        }
        let region = overlap(&ia.boxes[c.a], &ib.boxes[c.b]).unwrap();
        let cands = ws.vertices_in(&region);
        let [lo, hi] = c.window;
        let mut pts = on_curve(&ws, &cands, &c.curve, lo, hi, c.closed, &[]);
        if let Some(open) = &open {
            let along = (&c.curve, c.window, c.closed);
            open.take_in(&ws, &cands, [c.a, c.b], along, &mut pts);
        }
        let mut spans: Vec<(f64, usize, f64, usize)> = Vec::new();
        if c.closed {
            if pts.is_empty() && !begin(&mut ws, c, [&ia.charts[c.a], &ib.charts[c.b]], &mut pts) {
                continue;
            }
            for i in 0..pts.len() {
                let (ta, va) = pts[i];
                let (tb, vb) = if i + 1 < pts.len() {
                    pts[i + 1]
                } else {
                    (pts[0].0 + c.curve.period().unwrap_or(TAU), pts[0].1)
                };
                spans.push((ta, va, tb, vb));
            }
        } else {
            let (sa, sb) = (&ia.solid.faces[c.a].surface, &ib.solid.faces[c.b].surface);
            if nearly_parallel(sa, sb) {
                // A line across both faces ends somewhere: ends that were
                // not found must not pass for a line that crosses nothing.
                let inside = |k: i32| {
                    let p = c.curve.eval(lo + (hi - lo) * f64::from(k) / 16.0);
                    ia.charts[c.a].contains(p) == Where::In
                        && ib.charts[c.b].contains(p) == Where::In
                };
                if pts.len() < 2 && (1..16).any(inside) {
                    return Err(BooleanError::Imprint {
                        face: FaceRef {
                            operand: Operand::A,
                            face: c.a,
                        },
                        what:
                            "faces that nearly coincide cross along a line whose ends are not known",
                    });
                }
            }
            // What lies beyond the outermost vertices must be outside one of
            // the faces: a cut inside both that ends nowhere would be lost
            // without a word, and the faces taken as whole.
            let (first, last) = match (pts.first(), pts.last()) {
                (Some(a), Some(b)) => (a.0, b.0),
                _ => (hi, hi),
            };
            for [ta, tb] in [[lo, first], [last, hi]] {
                // At an edge with a gap the faces do not reach their vertex; a
                // line of contact cuts nothing.
                let short = c.curve.eval(ta).distance(c.curve.eval(tb)) <= 10.0 * tol::LINEAR
                    && c.curve.eval(0.5 * (ta + tb)).distance(c.curve.eval(ta))
                        <= 10.0 * tol::LINEAR;
                let beside = beside_edge(c, &along_edges, ta, tb);
                if open.is_some() || c.tangent || tb - ta <= tol::PARAM || short || beside {
                    continue;
                }
                if where_on(&ia.charts[c.a], &c.curve, ta, tb) == Where::In
                    && where_on(&ib.charts[c.b], &c.curve, ta, tb) == Where::In
                {
                    return Err(BooleanError::Imprint {
                        face: FaceRef {
                            operand: Operand::A,
                            face: c.a,
                        },
                        what: "a cut inside both faces ends where neither has an edge",
                    });
                }
            }
            // A loop that only meets itself becomes two edges: an edge with
            // one vertex is a whole smooth curve to everything that follows.
            if let [(ta, va), (tb, vb)] = pts[..] {
                if va == vb {
                    let tm = 0.5 * (ta + tb);
                    pts.insert(1, (tm, ws.vertex(c.curve.eval(tm))));
                }
            }
            for w in pts.windows(2) {
                spans.push((w[0].0, w[0].1, w[1].0, w[1].1));
            }
        }
        for (ta, va, tb, vb) in spans {
            if tb - ta <= tol::PARAM || beside_edge(c, &along_edges, ta, tb) {
                continue;
            }
            let wa = where_on(&ia.charts[c.a], &c.curve, ta, tb);
            let wb = where_on(&ib.charts[c.b], &c.curve, ta, tb);
            if wa == Where::Near || wb == Where::Near {
                return Err(BooleanError::Imprint {
                    face: FaceRef {
                        operand: Operand::A,
                        face: c.a,
                    },
                    what: "intersection curve touches a face corner tangentially",
                });
            }
            if c.tangent && wa == Where::In && wb == Where::In {
                touching.push(Touch {
                    a: c.a,
                    b: c.b,
                    point: c.curve.eval(0.5 * (ta + tb)),
                });
            }
            let into_a = wa == Where::In && wb != Where::Out;
            let into_b = wb == Where::In && wa != Where::Out;
            if let Some(open) = &open {
                if wb != Where::Out {
                    open.clear_along(0, c.a, &c.curve, [ta, tb])?;
                }
                if wa != Where::Out {
                    open.clear_along(1, c.b, &c.curve, [ta, tb])?;
                }
            }
            if !(into_a || into_b) {
                continue;
            }
            if let Some(m) = c.curve.marched() {
                // Where the surfaces nearly touch beside the curve (a second
                // branch within a few tolerances) the topology is decided by
                // the tolerance, and at a very small angle the curve's
                // position is ill-determined: neighbouring faces, vertices
                // and the classification could disagree. Refuse rather than
                // guess (booleans.md §14).
                let tg = m.tangency(ta, tb);
                let refuse = if tg.sine.0 < NEAR_TANGENT_SINE {
                    Some(tg.sine.1)
                } else if tg.gap.0 < NEAR_TANGENT_GAP {
                    Some(tg.gap.1)
                } else {
                    None
                };
                if let Some(near) = refuse {
                    return Err(BooleanError::FaceFace {
                        a: c.a,
                        b: c.b,
                        error: IsectError::Uncertain {
                            reason: "surfaces nearly tangent along the intersection curve",
                            near,
                        },
                    });
                }
            }
            let gap = gap_at_ends(&c.curve, [ta, tb], [va, vb].map(|v| ws.verts[v]));
            let ce = ws.edge(
                c.curve.clone(),
                [ta, tb],
                va,
                vb,
                (false, gap),
                EdgeOrigin::Intersection { a: c.a, b: c.b },
            );
            if into_a {
                face_cuts[0][c.a].push(ce);
            }
            if into_b {
                face_cuts[1][c.b].push(ce);
            }
        }
    }

    // A tool entering a face by less than `SLIVER`: refuse as touching.
    if let Some(origins) = &ws.sliver {
        let [a, b] = sliver_faces(inputs, origins);
        return Err(BooleanError::Touching { a, b });
    }

    // 4. Coincident faces imprint each other's boundary.
    for pair in &coincident {
        for (x, fx, fy) in [(0usize, pair.a, pair.b), (1, pair.b, pair.a)] {
            let y = 1 - x;
            let face_y = &inputs[y].solid.faces[fy];
            for ce in face_y.loops.iter().flatten() {
                // A seam is not a boundary of the partner face.
                if inputs[y].solid.edges[ce.edge].seam {
                    continue;
                }
                for &piece in &emap[y][ce.edge] {
                    let e = &ws.edges[piece.edge];
                    if where_on(&inputs[x].charts[fx], &e.curve, e.t0, e.t1) == Where::In {
                        face_cuts[x][fx].push(piece);
                    }
                }
            }
        }
    }

    // Edges along which two faces touch cut the face they run through.
    for pair in &along_edges {
        for c in &pair.along {
            let (y, face) = if c.x == 0 { (1, pair.b) } else { (0, pair.a) };
            for &piece in &emap[c.x][c.edge] {
                let e = &ws.edges[piece.edge];
                if where_on(&inputs[y].charts[face], &e.curve, e.t0, e.t1) == Where::In {
                    face_cuts[y][face].push(piece);
                }
            }
        }
    }

    // 5. Rebuild the faces.
    let mut pieces = Vec::new();
    for (k, inp) in inputs.iter().enumerate() {
        for (f, face) in inp.solid.faces.iter().enumerate() {
            if crate::interrupt::stopped() {
                return Err(BooleanError::Stopped);
            }
            let loops: Vec<Vec<CoEdge>> = face
                .loops
                .iter()
                .map(|lp| {
                    lp.iter()
                        .flat_map(|ce| {
                            let ps = &emap[k][ce.edge];
                            let v: Vec<CoEdge> = if ce.reversed {
                                ps.iter()
                                    .rev()
                                    .map(|p| CoEdge {
                                        edge: p.edge,
                                        reversed: !p.reversed,
                                    })
                                    .collect()
                            } else {
                                ps.clone()
                            };
                            v
                        })
                        .collect()
                })
                .collect();
            let mut cut_edges: Vec<usize> = face_cuts[k][f].iter().map(|c| c.edge).collect();
            cut_edges.sort_unstable();
            cut_edges.dedup();
            let boundary: Vec<usize> = loops.iter().flatten().map(|c| c.edge).collect();
            // A cut along a seam of the face makes the seam a real boundary.
            // The seam is what the loops use twice: the edge itself may be
            // one the other solid had there first, which is no seam of it.
            let hard: Vec<usize> = cut_edges
                .iter()
                .copied()
                .filter(|e| boundary.iter().filter(|x| *x == e).count() == 2)
                .collect();
            cut_edges.retain(|e| !boundary.contains(e));
            let fref = FaceRef {
                operand: inp.op,
                face: f,
            };
            if cut_edges.is_empty() && hard.is_empty() {
                pieces.push(PieceFace {
                    op: inp.op,
                    face: f,
                    surface: face.surface.clone(),
                    reversed: face.reversed,
                    loops,
                    split: false,
                });
                continue;
            }
            let err = |what| BooleanError::Imprint { face: fref, what };
            let mut halves: Vec<UvHalf> = Vec::new();
            let mut polys = Vec::new();
            let of_piece = boundary.iter().chain(&cut_edges).copied();
            let points = EdgePoints::apart(&ws.verts, &ws.edges, of_piece);
            let all = face_halves(&points, &ws.edges, &face.surface, face.reversed, &loops)
                .map_err(|_| err("face loop does not map to the parameter plane"))?;
            for h in all {
                polys.push(polygon(&h));
                halves.extend(h);
            }
            let (lo, hi) = super::chart::bounds(&polys);
            for &e in &cut_edges {
                let edge = &ws.edges[e];
                let uv = polyline_uv(&face.surface, points.of(e));
                let probe = if uv.len() == 2 {
                    (uv[0] + uv[1]) / 2.0
                } else {
                    uv[uv.len() / 2]
                };
                let d = shifts(&face.surface, probe, lo, hi)
                    .into_iter()
                    .find(|&q| super::chart::parity(&polys, q + glam::DVec2::new(1.1e-9, 2.3e-9)))
                    .map(|q| q - probe)
                    .ok_or_else(|| err("cut edge outside the face in the parameter plane"))?;
                let fwd: Vec<_> = uv.iter().map(|&q| q + d).collect();
                let mut back = fwd.clone();
                back.reverse();
                halves.push(UvHalf {
                    ce: Some(CoEdge::fwd(e)),
                    uv: fwd,
                    added: points.added(CoEdge::fwd(e)),
                    start: edge.start,
                    end: edge.end,
                    cut: true,
                });
                halves.push(UvHalf {
                    ce: Some(CoEdge::rev(e)),
                    uv: back,
                    added: points.added(CoEdge::rev(e)),
                    start: edge.end,
                    end: edge.start,
                    cut: true,
                });
            }
            // The face's own seams (used twice by its loops) unless an
            // intersection runs along them.
            let seams: Vec<usize> = boundary
                .iter()
                .copied()
                .filter(|e| boundary.iter().filter(|x| *x == e).count() == 2 && !hard.contains(e))
                .collect();
            let faces = build_faces(&face.surface, face.reversed, halves, &seams).map_err(err)?;
            for loops in faces {
                pieces.push(PieceFace {
                    op: inp.op,
                    face: f,
                    surface: face.surface.clone(),
                    reversed: face.reversed,
                    loops,
                    split: true,
                });
            }
        }
    }
    Ok(Imprint {
        ws,
        pieces,
        coincident,
        touching,
        along_edges,
        nearly,
    })
}
