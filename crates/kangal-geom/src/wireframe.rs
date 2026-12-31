// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wireframe operations of Surface Design (docs/design/wireframe.md):
//! intersections of faces, sheets and planes trimmed to the faces, curves
//! and points projected onto planes and faces, polylines with corner
//! radii, the free boundary of a sheet, tangency propagation of edges and
//! faces, and lengths along curves.
//!
//! Results are curve pieces (`(Curve, [t0, t1])`, ready for
//! [`crate::body::wire`]) and points. Faces are trimmed by classifying
//! points of the untrimmed curves against each face's boundary (the
//! boolean code's face chart), with the ends found by bisection.

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::intersect::{self, Aabb, IsectError, IsectGeom, SurfaceSurface};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::fmt;
use std::sync::Arc;

/// A piece of a curve: the curve and its parameter range.
pub type Piece = (Curve, [f64; 2]);

/// Samples along a curve when it is classified against faces.
const SAMPLES: usize = 96;
/// Bisection steps that place a piece's end on a face boundary.
const BISECT: usize = 48;
/// How far (mm) a projected curve may deviate from the projection of the
/// original: the fit is refined until every check point is this close.
pub const FIT_TOL: f64 = 1e-4;
/// Samples of the first fit of a projected curve, doubled up to the most.
const FIT_FIRST: usize = 32;
const FIT_MOST: usize = 4096;
/// Two edges or faces continue each other tangentially within this angle
/// (radians; 0.5 degree).
pub const TANGENT_ANGLE: f64 = 0.5 * std::f64::consts::PI / 180.0;

#[derive(Clone, Debug, PartialEq)]
pub enum WireError {
    /// Nothing to work on was given.
    Empty,
    BadValue(&'static str),
    /// The elements do not meet (an intersection), or nothing falls on the
    /// support (a projection).
    NoResult,
    /// All feet of a projection lie outside the border, the nearest by this.
    Beside {
        by: f64,
    },
    /// Two surfaces of the intersection lie in each other: the
    /// intersection is a surface, not a wire.
    Coincident,
    /// Both elements are unbounded planes: their line has no ends.
    Unbounded,
    /// A corner radius of a polyline does not fit between its neighbours
    /// (vertex index from 0).
    RadiusTooLarge {
        vertex: usize,
    },
    /// Two following points of a polyline coincide (index of the second).
    PointsCoincide {
        index: usize,
    },
    /// The edge is not on the free boundary of the sheet.
    NotFree {
        edge: EdgeId,
    },
    /// The sheet has no free boundary (a closed skin).
    NoBoundary,
    Intersect(IsectError),
    Face(String),
    Fit(String),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::Empty => write!(f, "nothing to work on"),
            WireError::BadValue(what) => write!(f, "bad value: {what}"),
            WireError::NoResult => write!(f, "the result is empty"),
            WireError::Beside { by } => write!(f, "it falls {by:.3} mm beside the surface"),
            WireError::Coincident => write!(f, "the surfaces coincide"),
            WireError::Unbounded => write!(f, "both elements are unbounded"),
            WireError::RadiusTooLarge { vertex } => {
                write!(f, "the radius at point {} does not fit", vertex + 1)
            }
            WireError::PointsCoincide { index } => {
                write!(f, "point {} is on the point before it", index + 1)
            }
            WireError::NotFree { edge } => write!(f, "edge {edge} is not a free edge"),
            WireError::NoBoundary => write!(f, "the sheet has no free boundary"),
            WireError::Intersect(e) => write!(f, "{e}"),
            WireError::Face(e) => write!(f, "face boundary: {e}"),
            WireError::Fit(e) => write!(f, "curve fit: {e}"),
        }
    }
}

impl std::error::Error for WireError {}

impl From<IsectError> for WireError {
    fn from(e: IsectError) -> Self {
        WireError::Intersect(e)
    }
}

/// An element intersected with or projected onto: a face of a body's
/// solid (trimmed by its boundary) or a whole plane.
#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    Face(&'a Solid, FaceId),
    Plane(Plane),
}

/// The faces of `solid` as targets.
pub fn faces_of(solid: &Solid) -> Vec<Target<'_>> {
    (0..solid.faces.len())
        .map(|f| Target::Face(solid, f))
        .collect()
}

/// A surface with its boundary (`None`: unbounded).
struct Patch {
    surface: Surface,
    chart: Option<FaceChart>,
    /// The face's boundary edges (seams too): a point within the modelling
    /// tolerance of one is on the boundary, whatever the chart's corner
    /// tests say.
    edges: Vec<Piece>,
    /// The face's vertices: piece ends this close are put on them.
    corners: Vec<DVec3>,
}

/// Where a point lies relative to a face (or faces): inside, on the
/// boundary (within the modelling tolerance) or outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    In,
    On,
    Out,
}

impl Patch {
    fn new(target: &Target) -> Result<Patch, WireError> {
        Ok(match *target {
            Target::Face(solid, f) => {
                let face = solid
                    .faces
                    .get(f)
                    .ok_or(WireError::BadValue("unknown face"))?;
                let chart = FaceChart::new(&solid.vertices, &solid.edges, face)
                    .map_err(|e| WireError::Face(e.to_string()))?;
                let mut edges: Vec<Piece> = Vec::new();
                for ce in face.loops.iter().flatten() {
                    let e = &solid.edges[ce.edge];
                    if !edges
                        .iter()
                        .any(|(c, r)| c == &e.curve && r == &[e.t0, e.t1])
                    {
                        edges.push((e.curve.clone(), [e.t0, e.t1]));
                    }
                }
                let mut corners: Vec<DVec3> = Vec::new();
                for ce in face.loops.iter().flatten() {
                    let e = &solid.edges[ce.edge];
                    for v in [e.start, e.end] {
                        corners.push(solid.vertices[v]);
                    }
                }
                Patch {
                    surface: face.surface.clone(),
                    chart: Some(chart),
                    edges,
                    corners,
                }
            }
            Target::Plane(p) => Patch {
                surface: Surface::Plane(p),
                chart: None,
                edges: Vec::new(),
                corners: Vec::new(),
            },
        })
    }

    /// Where the surface point `p` lies relative to the face.
    fn side(&self, p: DVec3) -> Side {
        let on_edge = self
            .edges
            .iter()
            .any(|(c, [t0, t1])| c.eval(c.project_in(p, *t0, *t1)).distance(p) <= tol::LINEAR);
        if on_edge {
            return Side::On;
        }
        match self.chart.as_ref().map(|c| c.contains(p)) {
            None | Some(Where::In) => Side::In,
            Some(Where::On | Where::Near) => Side::On,
            Some(Where::Out) => Side::Out,
        }
    }

    /// Whether the surface point `p` is in the face (or on its boundary).
    fn holds(&self, p: DVec3) -> bool {
        self.side(p) != Side::Out
    }
}

fn patches(targets: &[Target]) -> Result<Vec<Patch>, WireError> {
    targets.iter().map(Patch::new).collect()
}

/// The box around the faces among `targets` (planes have none).
fn bounds(targets: &[Target]) -> Option<Aabb> {
    let mut out: Option<Aabb> = None;
    let mut add = |p: DVec3| {
        out = Some(match out {
            None => Aabb::new(p, p),
            Some(b) => Aabb::new(b.min.min(p), b.max.max(p)),
        });
    };
    let mut seen: Vec<*const Solid> = Vec::new();
    for t in targets {
        if let Target::Face(solid, _) = t {
            let key = *solid as *const Solid;
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            if let Some((lo, hi)) = crate::tess::tessellate_with(solid, 16).bounds() {
                add(lo);
                add(hi);
            }
            for v in &solid.vertices {
                add(*v);
            }
        }
    }
    out
}

/// `b` grown by a tenth of its size and a millimetre on every side.
fn grown(b: Aabb) -> Aabb {
    let m = DVec3::splat(0.1 * b.diagonal() + 1.0);
    Aabb::new(b.min - m, b.max + m)
}

/// The parameter interval of a line inside the box, if it passes through.
fn clip_line(l: &Line, b: &Aabb) -> Option<[f64; 2]> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        let (o, d) = (l.origin[k], l.dir[k]);
        if d.abs() <= 1e-15 {
            if o < b.min[k] || o > b.max[k] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b.min[k] - o) / d, (b.max[k] - o) / d);
        lo = lo.max(a.min(c));
        hi = hi.min(a.max(c));
    }
    (hi - lo > tol::LINEAR).then_some([lo, hi])
}

/// The intervals of `[t0, t1]` where the curve is not outside: sampled,
/// with the ends placed by bisection on the boundary (midway across the
/// tolerance band where the side is `On`). Pieces shorter than the
/// modelling tolerance are dropped.
pub fn runs(curve: &Curve, t0: f64, t1: f64, side: &dyn Fn(DVec3) -> Side) -> Vec<[f64; 2]> {
    runs_past(curve, [t0, t1], &[], side)
}

/// [`runs`] that looks at the places `also` too: between two samples a short
/// piece would be missed.
fn runs_past(
    curve: &Curve,
    [t0, t1]: [f64; 2],
    also: &[f64],
    side: &dyn Fn(DVec3) -> Side,
) -> Vec<[f64; 2]> {
    let mut ts: Vec<f64> = (0..=SAMPLES)
        .map(|k| t0 + (t1 - t0) * k as f64 / SAMPLES as f64)
        .collect();
    // Only strictly inside: a place at a corner the curve passes is no piece.
    let within = |t: &&f64| t0 < **t && **t < t1 && side(curve.eval(**t)) == Side::In;
    ts.extend(also.iter().filter(within));
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    let last = ts.len() - 1;
    let at = |k: usize| ts[k];
    let inside = |t: f64| side(curve.eval(t)) != Side::Out;
    let strictly = |t: f64| side(curve.eval(t)) == Side::In;
    let flags: Vec<bool> = (0..=last).map(|k| inside(at(k))).collect();
    // The parameter between `a` (where `test` gives `from`) and `b` where
    // it changes.
    let bisect = |test: &dyn Fn(f64) -> bool, mut a: f64, mut b: f64, from: bool| {
        for _ in 0..BISECT {
            let m = 0.5 * (a + b);
            if test(m) == from {
                a = m;
            } else {
                b = m;
            }
        }
        0.5 * (a + b)
    };
    // The end of a run between the inside sample `a` and the outside one
    // `b`: midway between the band's outer edge and the inner one.
    let end = |a: f64, b: f64| {
        let outer = bisect(&inside, a, b, true);
        if !strictly(a) {
            return outer;
        }
        let inner = bisect(&strictly, a, outer, true);
        if curve.eval(inner).distance(curve.eval(outer)) <= 4.0 * tol::LINEAR {
            0.5 * (inner + outer)
        } else {
            outer
        }
    };
    let mut out = Vec::new();
    let mut start: Option<f64> = flags[0].then_some(t0);
    for k in 1..=last {
        match (flags[k - 1], flags[k]) {
            (false, true) => start = Some(end(at(k), at(k - 1))),
            (true, false) => {
                if let Some(s) = start.take() {
                    out.push([s, end(at(k - 1), at(k))]);
                }
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push([s, t1]);
    }
    out.retain(|r| {
        curve.eval(r[0]).distance(curve.eval(r[1])) > tol::LINEAR || {
            // A closed piece: its ends meet but it has length.
            curve.eval(0.5 * (r[0] + r[1])).distance(curve.eval(r[0])) > tol::LINEAR
        }
    });
    out
}

/// The ends of piece `r` (within `range` of the curve) put on the corners
/// they are within the tolerance band of: a piece along a face boundary
/// ends where the boundary does.
fn snap_ends<'a>(
    curve: &Curve,
    r: [f64; 2],
    range: [f64; 2],
    corners: impl Iterator<Item = &'a DVec3>,
) -> [f64; 2] {
    let ends = [curve.eval(r[0]), curve.eval(r[1])];
    let mut out = r;
    for v in corners {
        for k in 0..2 {
            if ends[k].distance(*v) <= 4.0 * tol::LINEAR {
                let t = curve.project_in(*v, range[0], range[1]);
                if curve.eval(t).distance(*v) <= tol::LINEAR {
                    out[k] = t;
                }
            }
        }
    }
    if out[1] > out[0] {
        out
    } else {
        r
    }
}

/// Places on a line inside every piece it can have on the faces `on`: midway
/// between the crossings of their straight edges, and nearest to their
/// corners. A line that cuts off a corner is on the face for so short a way
/// that no sample falls on it.
fn between_edges(curve: &Curve, range: [f64; 2], on: [&Patch; 2]) -> Vec<f64> {
    let Curve::Line(l) = curve else {
        let corners = on.iter().flat_map(|p| &p.corners);
        return corners
            .map(|c| curve.project_in(*c, range[0], range[1]))
            .collect();
    };
    let mut met: Vec<f64> = Vec::new();
    let mut out: Vec<f64> = Vec::new();
    for (c, r) in on.iter().flat_map(|p| &p.edges) {
        let [a, b] = r.map(|t| c.eval(t));
        out.push((a - l.origin).dot(l.dir));
        if let Curve::Line(e) = c {
            let w = e.origin - l.origin;
            let uv = l.dir.dot(e.dir);
            let det = 1.0 - uv * uv;
            if det > 1e-12 {
                met.push((w.dot(l.dir) - w.dot(e.dir) * uv) / det);
            }
        } else {
            let t = |p: DVec3| (p - l.origin).dot(l.dir);
            met.extend([t(a), t(b)]);
        }
    }
    met.sort_by(f64::total_cmp);
    out.extend(met.windows(2).map(|w| 0.5 * (w[0] + w[1])));
    out
}

/// The ends of piece `r` (within `range` of the curve) put where the curve
/// crosses the face boundary they lie by. Where it leaves at a small angle it
/// is within the tolerance of the boundary for long, and an end placed by
/// that alone lies past the edge.
fn ends_on_edges(curve: &Curve, r: [f64; 2], range: [f64; 2], on: [&Patch; 2]) -> [f64; 2] {
    let mut out = r;
    for k in 0..2 {
        if r[k] == range[k] {
            continue;
        }
        let end = curve.eval(r[k]);
        let edges = on.iter().flat_map(|p| &p.edges);
        let crossed = edges
            .filter_map(|(c, [s0, s1])| {
                let s = c.project_in(end, *s0, *s1);
                if c.eval(s).distance(end) > 4.0 * tol::LINEAR {
                    return None;
                }
                let t = crossing(curve, r[k], c, s, [*s0, *s1])?;
                let moved = curve.eval(t).distance(end);
                ((range[0]..=range[1]).contains(&t) && moved <= FLAT_END).then_some((moved, t))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, t)) = crossed {
            out[k] = t;
        }
    }
    if out[1] > out[0] {
        out
    } else {
        r
    }
}

/// How far an end is moved along its curve at most to the boundary it lies
/// by: a curve this long within the tolerance of an edge runs along it.
const FLAT_END: f64 = 1e3 * tol::LINEAR;

/// The parameter of `a` near `t` where it comes nearest to `b`, looked for
/// from `s`. `None` when they do not meet, run along each other, or meet
/// beyond the `range` of `b`.
fn crossing(a: &Curve, t: f64, b: &Curve, s: f64, range: [f64; 2]) -> Option<f64> {
    let (mut t, mut s) = (t, s);
    for _ in 0..20 {
        let d = b.eval(s) - a.eval(t);
        let (u, v) = (a.d1(t), b.d1(s));
        let (uu, vv, uv) = (u.length_squared(), v.length_squared(), u.dot(v));
        let det = uu * vv - uv * uv;
        // A sine below 1e-3.
        if det <= 1e-6 * uu * vv {
            return None;
        }
        let dt = (d.dot(u) * vv - d.dot(v) * uv) / det;
        let ds = (d.dot(u) * uv - d.dot(v) * uu) / det;
        (t, s) = (t + dt, s + ds);
        if dt.abs() * uu.sqrt() < 1e-12 && ds.abs() * vv.sqrt() < 1e-12 {
            break;
        }
    }
    let beyond = 1e-9 / b.d1(s).length().max(1e-300);
    let within = s >= range[0] - beyond && s <= range[1] + beyond;
    (within && a.eval(t).distance(b.eval(s)) <= tol::LINEAR).then_some(t)
}

/// What an intersection made: curve pieces and isolated points.
#[derive(Clone, Debug, Default)]
pub struct Section {
    pub curves: Vec<Piece>,
    pub points: Vec<DVec3>,
}

impl Section {
    fn is_empty(&self) -> bool {
        self.curves.is_empty() && self.points.is_empty()
    }

    /// Pieces met twice (a curve along an edge two faces share) and points
    /// met twice kept once; points on a curve dropped.
    fn dedup(&mut self) {
        let mut kept: Vec<Piece> = Vec::new();
        for (c, r) in std::mem::take(&mut self.curves) {
            let key =
                |c: &Curve, r: &[f64; 2]| [c.eval(r[0]), c.eval(0.5 * (r[0] + r[1])), c.eval(r[1])];
            let k = key(&c, &r);
            let same = kept.iter().any(|(d, s)| {
                let q = key(d, s);
                let fwd = (0..3).all(|i| k[i].distance(q[i]) <= 1e-5);
                let back = (0..3).all(|i| k[i].distance(q[2 - i]) <= 1e-5);
                fwd || back
            });
            if !same {
                kept.push((c, r));
            }
        }
        self.curves = kept;
        let mut points: Vec<DVec3> = Vec::new();
        for p in std::mem::take(&mut self.points) {
            let on_curve = self
                .curves
                .iter()
                .any(|(c, r)| c.eval(c.project_in(p, r[0], r[1])).distance(p) <= 1e-5);
            if !on_curve && !points.iter().any(|q| q.distance(p) <= 1e-5) {
                points.push(p);
            }
        }
        self.points = points;
    }
}

/// The intersection of two sets of surfaces (faces of sheets or solids, or
/// planes), each curve trimmed to the faces it lies on. Refused when the
/// result is empty, when it is a surface (coincident faces and nothing
/// else), and between two unbounded planes.
pub fn section(a: &[Target], b: &[Target]) -> Result<Section, WireError> {
    if a.is_empty() || b.is_empty() {
        return Err(WireError::Empty);
    }
    let region = match (bounds(a), bounds(b)) {
        (None, None) => return Err(WireError::Unbounded),
        (Some(x), None) | (None, Some(x)) => grown(x),
        (Some(x), Some(y)) => grown(Aabb::new(x.min.min(y.min), x.max.max(y.max))),
    };
    let (pa, pb) = (patches(a)?, patches(b)?);
    let mut out = Section::default();
    let mut coincident = false;
    // The faces that lie in a cutting plane, and what face each piece is of.
    let mut held = [Vec::new(), Vec::new()];
    let mut of = Vec::new();
    for (i, p) in pa.iter().enumerate() {
        for (j, q) in pb.iter().enumerate() {
            let found = intersect::surface_surface(&p.surface, &q.surface, &region)?;
            let (curves, points) = match &found {
                SurfaceSurface::Coincident(_) => {
                    coincident = true;
                    held[0].extend(in_face::held(a, i, &b[j]));
                    held[1].extend(in_face::held(b, j, &a[i]));
                    continue;
                }
                SurfaceSurface::Curves { curves, points } => (curves, points),
            };
            let both = |x: DVec3| p.side(x).max(q.side(x));
            for c in curves {
                let (curve, range) = match &c.geom {
                    IsectGeom::Exact { curve, range } => {
                        let range = match curve {
                            Curve::Line(l) => match clip_line(l, &region) {
                                Some(r) => [r[0].max(range[0]), r[1].min(range[1])],
                                None => continue,
                            },
                            _ => *range,
                        };
                        (curve.clone(), range)
                    }
                    IsectGeom::Marched(m) => {
                        let range = m.range();
                        (Curve::Intersection(Arc::new((**m).clone())), range)
                    }
                };
                if range[1] - range[0] <= tol::PARAM {
                    continue;
                }
                let also = between_edges(&curve, range, [p, q]);
                for r in runs_past(&curve, range, &also, &both) {
                    let corners = p.corners.iter().chain(&q.corners);
                    let r = snap_ends(&curve, r, range, corners);
                    let r = ends_on_edges(&curve, r, range, [p, q]);
                    out.curves.push((curve.clone(), r));
                    of.push((i, j));
                }
            }
            out.points.extend(
                points
                    .iter()
                    .map(|x| x.point)
                    .filter(|&x| both(x) != Side::Out),
            );
        }
    }
    for (held, faces, patches, second) in [(&held[0], a, &pa, false), (&held[1], b, &pb, true)] {
        if held.is_empty() {
            continue;
        }
        let mut kept = Vec::new();
        for (piece, (i, j)) in std::mem::take(&mut out.curves).into_iter().zip(&of) {
            let face = if second { *j } else { *i };
            match faces[face] {
                Target::Face(solid, _) => {
                    kept.extend(in_face::outline(piece, solid, held, patches))
                }
                Target::Plane(_) => kept.push(piece),
            }
        }
        out.curves = kept;
        // Only one side can be a body cut by a plane of the other that holds
        // one of its faces, but for lists that mix both: those stay as they are.
        break;
    }
    out.dedup();
    if out.is_empty() {
        return Err(if coincident {
            WireError::Coincident
        } else {
            WireError::NoResult
        });
    }
    Ok(out)
}

/// The intersection of curves with surfaces: the points where they cross
/// the faces, and the parts of a curve that lie in a face.
pub fn curve_section(curves: &[Piece], targets: &[Target]) -> Result<Section, WireError> {
    if curves.is_empty() || targets.is_empty() {
        return Err(WireError::Empty);
    }
    let ps = patches(targets)?;
    let mut out = Section::default();
    for (curve, [t0, t1]) in curves {
        for p in &ps {
            let hit = intersect::curve_surface_in(curve, *t0, *t1, &p.surface)?;
            if hit.on_surface.is_some() {
                for r in runs(curve, *t0, *t1, &|x| p.side(x)) {
                    out.curves.push((curve.clone(), r));
                }
                continue;
            }
            out.points
                .extend(hit.hits.iter().map(|h| h.point).filter(|&x| p.holds(x)));
        }
    }
    out.dedup();
    if out.is_empty() {
        return Err(WireError::NoResult);
    }
    Ok(out)
}

/// The projection of `p` onto the faces: along `dir` (the nearest hit on
/// either side), or normal to them (the nearest foot inside a face).
/// `None` when it falls on no face.
pub fn project_point(
    p: DVec3,
    targets: &[Target],
    dir: Option<DVec3>,
) -> Result<Option<DVec3>, WireError> {
    let ps = patches(targets)?;
    Ok(project_with(&ps, p, dir).or_else(|| beside::on_border(&ps, p, dir)))
}

fn project_with(ps: &[Patch], p: DVec3, dir: Option<DVec3>) -> Option<DVec3> {
    let mut best: Option<(f64, DVec3)> = None;
    let mut keep = |d: f64, q: DVec3| {
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, q));
        }
    };
    for patch in ps {
        match dir {
            None => {
                let (_, q) = patch.surface.closest(p);
                if q.is_finite() && patch.holds(q) {
                    keep(q.distance(p), q);
                }
            }
            Some(d) => {
                let line = Curve::Line(Line { origin: p, dir: d });
                let Ok(hit) = intersect::curve_surface(&line, &patch.surface) else {
                    continue;
                };
                for h in hit.hits {
                    if patch.holds(h.point) {
                        keep(h.t.abs(), h.point);
                    }
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// The projection of a curve onto the faces, normal to them or along
/// `dir`: one piece for every stretch whose points fall on a face. Onto a
/// single plane the curve maps exactly (lines, circles, ellipses and
/// B-splines through their NURBS form); onto anything else the projected
/// points are interpolated by a cubic B-spline refined until it is within
/// [`FIT_TOL`] of the projection.
pub fn project_curve(
    piece: &Piece,
    targets: &[Target],
    dir: Option<DVec3>,
) -> Result<Vec<Piece>, WireError> {
    let (curve, [t0, t1]) = piece;
    if targets.is_empty() {
        return Err(WireError::Empty);
    }
    if let Some(d) = dir {
        if d.length() <= 0.0 || !d.is_finite() {
            return Err(WireError::BadValue("projection direction"));
        }
    }
    let dir = dir.map(|d| d.normalize());
    let ps = patches(targets)?;
    // A single plane: the exact affine image.
    if let [patch] = ps.as_slice() {
        if let Surface::Plane(plane) = &patch.surface {
            if let Some(mapped) = affine_image(curve, *t0, *t1, plane, dir)? {
                let (c, r) = mapped;
                let pieces: Vec<Piece> = runs(&c, r[0], r[1], &|x| patch.side(x))
                    .into_iter()
                    .map(|r| (c.clone(), r))
                    .collect();
                return if pieces.is_empty() {
                    Err(WireError::NoResult)
                } else {
                    Ok(pieces)
                };
            }
        }
    }
    let foot = |t: f64| project_with(&ps, curve.eval(t), dir);
    let stretches = runs(curve, *t0, *t1, &|x| match project_with(&ps, x, dir) {
        Some(_) => Side::In,
        None => Side::Out,
    });
    let closed = curve.eval(*t0).distance(curve.eval(*t1)) <= tol::LINEAR;
    let mut out = Vec::new();
    for [a, b] in stretches {
        let whole = closed && (a - t0).abs() <= tol::PARAM && (b - t1).abs() <= tol::PARAM;
        out.push(fit(&foot, a, b, whole)?);
    }
    if out.is_empty() {
        return beside::along_border(piece, &ps, dir);
    }
    Ok(out)
}

/// The curve through the feet of `[a, b]` (closed: a periodic curve),
/// refined until every midpoint foot is within [`FIT_TOL`].
pub fn fit(
    foot: &dyn Fn(f64) -> Option<DVec3>,
    a: f64,
    b: f64,
    closed: bool,
) -> Result<Piece, WireError> {
    let mut n = FIT_FIRST;
    loop {
        let at = |k: usize| a + (b - a) * k as f64 / n as f64;
        let last = if closed { n - 1 } else { n };
        let pts: Vec<DVec3> = (0..=last)
            .map(|k| foot(at(k)).ok_or(WireError::NoResult))
            .collect::<Result<_, _>>()?;
        let opts = Interpolation {
            closed,
            ..Interpolation::default()
        };
        let spline =
            BsplineCurve::interpolate(&pts, &opts).map_err(|e| WireError::Fit(e.to_string()))?;
        let curve = Curve::Bspline(Arc::new(spline));
        let worst = (0..n)
            .filter_map(|k| foot(0.5 * (at(k) + at(k + 1))))
            .map(|q| curve.distance(q))
            .fold(0.0, f64::max);
        if worst <= FIT_TOL {
            let range = match curve.domain() {
                Some(r) => r,
                None => return Err(WireError::Fit("no domain".into())),
            };
            return Ok((curve, range));
        }
        if n >= FIT_MOST {
            return Err(WireError::Fit(format!(
                "deviation {worst:.2e} mm after {n} points"
            )));
        }
        n *= 2;
    }
}

/// The exact image of the curve projected onto `plane` (normal or along
/// `dir`); `None` for a curve without an exact NURBS form (a marched
/// intersection curve: fitted instead).
fn affine_image(
    curve: &Curve,
    t0: f64,
    t1: f64,
    plane: &Plane,
    dir: Option<DVec3>,
) -> Result<Option<Piece>, WireError> {
    let n = plane.normal();
    let d = dir.unwrap_or(n);
    let dn = d.dot(n);
    if dn.abs() <= 1e-9 {
        return Err(WireError::BadValue(
            "the direction is parallel to the plane",
        ));
    }
    let map = |p: DVec3| p - d * ((p - plane.origin).dot(n) / dn);
    if let Curve::Line(l) = curve {
        let (a, b) = (map(l.eval(t0)), map(l.eval(t1)));
        if a.distance(b) <= tol::LINEAR {
            return Err(WireError::NoResult);
        }
        return Ok(Some((
            Curve::Line(Line::through(a, b)),
            [0.0, a.distance(b)],
        )));
    }
    if let Curve::Circle(c) = curve {
        if dir.is_none() && c.normal().cross(n).length() <= 1e-12 {
            let circle = Circle {
                center: map(c.center),
                ..*c
            };
            return Ok(Some((Curve::Circle(circle), [t0, t1])));
        }
    }
    let spline = match curve {
        Curve::Spline(s) => {
            let lifted = s.curve.lift(|q| s.lift(q));
            let dom = lifted.domain();
            if t0 <= dom[0] && t1 >= dom[1] {
                lifted
            } else {
                lifted
                    .segment(t0, t1)
                    .map_err(|e| WireError::Fit(e.to_string()))?
            }
        }
        _ => match BsplineCurve::from_curve(curve, t0, t1) {
            Ok((s, _)) => s,
            Err(_) => return Ok(None),
        },
    };
    let mapped = spline.map_points(map);
    let dom = mapped.domain();
    let c = Curve::Bspline(Arc::new(mapped));
    let flat = c.eval(dom[0]).distance(c.eval(0.5 * (dom[0] + dom[1]))) <= tol::LINEAR
        && c.eval(dom[0]).distance(c.eval(dom[1])) <= tol::LINEAR;
    if flat {
        return Err(WireError::NoResult);
    }
    Ok(Some((c, dom)))
}

/// A polyline through `points` (closed: back to the first), with a
/// circular arc of `radii[i]` (0: a sharp corner) at each corner, tangent
/// to both its segments.
pub fn polyline(points: &[DVec3], radii: &[f64], closed: bool) -> Result<Vec<Piece>, WireError> {
    let n = points.len();
    if n < 2 || (closed && n < 3) {
        return Err(WireError::Empty);
    }
    for i in 1..n {
        if points[i].distance(points[i - 1]) <= tol::LINEAR {
            return Err(WireError::PointsCoincide { index: i });
        }
    }
    if closed && points[0].distance(points[n - 1]) <= tol::LINEAR {
        return Err(WireError::PointsCoincide { index: 0 });
    }
    let radius = |i: usize| radii.get(i).copied().unwrap_or(0.0);
    if (0..n).any(|i| radius(i).is_nan() || radius(i) < 0.0 || !radius(i).is_finite()) {
        return Err(WireError::BadValue("negative radius"));
    }
    let corner = |i: usize| closed || (i > 0 && i + 1 < n);
    // Each corner: its arc (circle, sweep) and the setback along both
    // segments.
    let mut arcs: Vec<Option<(Circle, f64, f64)>> = vec![None; n];
    for i in 0..n {
        let r = radius(i);
        if !corner(i) || r <= 0.0 {
            continue;
        }
        let prev = points[(i + n - 1) % n];
        let next = points[(i + 1) % n];
        let din = (points[i] - prev).normalize();
        let dout = (next - points[i]).normalize();
        let turn = din.angle_between(dout);
        if turn <= 1e-9 {
            continue;
        }
        if turn >= std::f64::consts::PI - 1e-9 {
            return Err(WireError::RadiusTooLarge { vertex: i });
        }
        let setback = r * (0.5 * turn).tan();
        let start = points[i] - din * setback;
        let x = (din.cross(dout)).cross(din).normalize();
        // The centre lies towards the inside of the turn from the start.
        let center = start + x * r;
        let circle = Circle {
            center,
            x: -x,
            y: din,
            radius: r,
        };
        arcs[i] = Some((circle, turn, setback));
    }
    let setback = |i: usize| arcs[i].map_or(0.0, |a| a.2);
    let mut out = Vec::new();
    let segments = if closed { n } else { n - 1 };
    for s in 0..segments {
        let (i, j) = (s, (s + 1) % n);
        let a = points[i] + (points[j] - points[i]).normalize() * setback(i);
        let b = points[j] - (points[j] - points[i]).normalize() * setback(j);
        let len = points[i].distance(points[j]);
        if setback(i) + setback(j) > len + tol::LINEAR {
            let worse = if setback(i) >= setback(j) { i } else { j };
            return Err(WireError::RadiusTooLarge { vertex: worse });
        }
        if a.distance(b) > tol::LINEAR {
            out.push((Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]));
        }
        if let Some((circle, turn, _)) = arcs[j] {
            out.push((Curve::Circle(circle), [0.0, turn]));
        }
    }
    Ok(out)
}

/// The circle through three points (`None` when they are on one line).
pub fn circle_through(a: DVec3, b: DVec3, c: DVec3) -> Option<Circle> {
    let (u, v) = (b - a, c - a);
    let w = u.cross(v);
    let ww = w.length_squared();
    if ww <= 1e-18 * u.length_squared() * v.length_squared() || ww == 0.0 {
        return None;
    }
    let center = a + (v * u.length_squared() - u * v.length_squared()).cross(w) / (2.0 * ww);
    let radius = center.distance(a);
    let x = (a - center).normalize();
    let y = w.normalize().cross(x);
    Some(Circle {
        center,
        x,
        y,
        radius,
    })
}

/// The edges of the free boundary of `solid` (a sheet): all of them, or,
/// from edge `from`, the chain connected to it (`tangent`: only while the
/// edges continue each other tangentially).
pub fn boundary(
    solid: &Solid,
    from: Option<EdgeId>,
    tangent: bool,
) -> Result<Vec<EdgeId>, WireError> {
    let free = solid.free_edges();
    if free.is_empty() {
        return Err(WireError::NoBoundary);
    }
    let Some(e) = from else {
        return Ok(free);
    };
    if !free.contains(&e) {
        return Err(WireError::NotFree { edge: e });
    }
    Ok(chain(solid, &[e], Some(&free), tangent))
}

/// The outgoing unit tangent of edge `e` at its vertex `v`.
fn out_dir(solid: &Solid, e: EdgeId, v: VertexId) -> DVec3 {
    let edge = &solid.edges[e];
    if edge.start == v {
        edge.curve.d1(edge.t0).normalize_or_zero()
    } else {
        -edge.curve.d1(edge.t1).normalize_or_zero()
    }
}

/// The edges `seeds` and the edges connected to them through shared
/// vertices (among `within` when given); with `tangent` only those that
/// continue tangentially.
pub fn chain(
    solid: &Solid,
    seeds: &[EdgeId],
    within: Option<&[EdgeId]>,
    tangent: bool,
) -> Vec<EdgeId> {
    chain_turning(solid, seeds, within, tangent.then_some(2.0 * TANGENT_ANGLE))
}

/// [`chain`], going on only where the edges turn by at most `turn`
/// (radians; `None`: wherever they are connected).
pub fn chain_turning(
    solid: &Solid,
    seeds: &[EdgeId],
    within: Option<&[EdgeId]>,
    turn: Option<f64>,
) -> Vec<EdgeId> {
    let mut out: Vec<EdgeId> = Vec::new();
    for &e in seeds {
        if e < solid.edges.len() && !out.contains(&e) {
            out.push(e);
        }
    }
    let limit = turn.map(|a| 2.0 * (0.5 * a).sin());
    let mut k = 0;
    while k < out.len() {
        let e = out[k];
        let edge = &solid.edges[e];
        for v in [edge.start, edge.end] {
            for (f, other) in solid.edges.iter().enumerate() {
                if out.contains(&f) || other.seam || within.is_some_and(|w| !w.contains(&f)) {
                    continue;
                }
                if other.start != v && other.end != v {
                    continue;
                }
                let bend = (out_dir(solid, e, v) + out_dir(solid, f, v)).length();
                if limit.is_some_and(|l| bend > l) {
                    continue;
                }
                out.push(f);
            }
        }
        k += 1;
    }
    out
}

/// The faces `seeds` and the faces joined to them across edges where they
/// continue each other tangentially (within [`TANGENT_ANGLE`]).
pub fn tangent_faces(solid: &Solid, seeds: &[FaceId]) -> Vec<FaceId> {
    faces_turning(solid, seeds, TANGENT_ANGLE)
}

/// [`tangent_faces`] with the angle (radians) up to which faces continue
/// each other.
pub fn faces_turning(solid: &Solid, seeds: &[FaceId], turn: f64) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = Vec::new();
    for &f in seeds {
        if f < solid.faces.len() && !out.contains(&f) {
            out.push(f);
        }
    }
    let cos = turn.cos();
    let mut k = 0;
    while k < out.len() {
        let f = out[k];
        let edges: Vec<EdgeId> = solid.faces[f]
            .loops
            .iter()
            .flatten()
            .map(|ce| ce.edge)
            .collect();
        for e in edges {
            let edge = &solid.edges[e];
            if edge.seam {
                continue;
            }
            let mid = edge.eval(0.5 * (edge.t0 + edge.t1));
            for g in solid.edge_faces(e) {
                if g == f || out.contains(&g) {
                    continue;
                }
                let normal = |h: FaceId| {
                    let face = &solid.faces[h];
                    face.normal(face.surface.project(mid))
                };
                if normal(f).dot(normal(g)) >= cos {
                    out.push(g);
                }
            }
        }
        k += 1;
    }
    out
}

mod beside;
mod in_face;
mod length;
pub use length::{at_length, length};
#[cfg(test)]
mod tests_beside;
#[cfg(test)]
mod tests_ends;
