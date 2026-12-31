// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces in their parameter plane for the booleans (docs/design/booleans.md §4).
//!
//! A [`FaceChart`] holds the loops of a face as polygons in the unwrapped
//! parameter plane (with pole segments, as in [`crate::uv`]) plus the exact
//! boundary curves. [`FaceChart::contains`] decides whether a point of the
//! surface is inside the face: exactly near the boundary (side of the nearest
//! edge, or the sector of the nearest corner), by polygon parity elsewhere.

use crate::along::Along;
use crate::brep::{CoEdge, Edge, Face};
use crate::curve::{nearest_periodic, Curve};
use crate::kept::Kept;
use crate::recent::Digest;
use crate::surface::{PoleSide, Surface};
use crate::tol;
use crate::uv::{piece_segments, UvError};
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

/// Samples per full turn of a curved edge in the charts.
pub(crate) const SEGMENTS: usize = 128;

/// Points along an edge from its start to its end vertex (both exact).
pub(crate) fn sample(verts: &[DVec3], e: &Edge, n: usize) -> Vec<DVec3> {
    let mut pts = vec![verts[e.start]];
    if let Curve::Intersection(m) = &e.curve {
        pts.extend(m.sample_points(e.t0, e.t1, n).iter());
    } else if let Curve::Spline(s) = &e.curve {
        // Knots and turn-angle steps, as in `uv::sample_edge`.
        let ts = s.sample_params(e.t0, e.t1, n);
        pts.extend(ts[1..ts.len() - 1].iter().map(|&t| s.eval(t)));
    } else if let Curve::Bspline(b) = &e.curve {
        let ts = crate::sweep::sample_params(b, e.t0, e.t1, n);
        pts.extend(ts[1..ts.len() - 1].iter().map(|&t| b.eval(t)));
    } else if !matches!(e.curve, Curve::Line(_)) {
        let span = e.t1 - e.t0;
        let k = piece_segments(span, n);
        pts.extend((1..k).map(|i| e.eval(e.t0 + span * i as f64 / k as f64)));
    }
    crate::uv::drop_lost(e, &mut pts, verts[e.end]);
    pts.push(verts[e.end]);
    pts
}

/// The points along the edges of one face.
pub(crate) struct EdgePoints {
    /// The edges, in rising order, and the points of each.
    ids: Vec<usize>,
    points: Vec<Vec<DVec3>>,
    /// The places of the points of each that are there for the edges beside
    /// it only, in rising order.
    added: Vec<Vec<usize>>,
}

impl EdgePoints {
    /// The [`sample`]s of the edges `ids`.
    pub fn plain(verts: &[DVec3], edges: &[Edge], ids: impl Iterator<Item = usize>) -> EdgePoints {
        let mut ids: Vec<usize> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        let points = (ids.iter())
            .map(|&e| sample(verts, &edges[e], SEGMENTS))
            .collect();
        let added = vec![Vec::new(); ids.len()];
        EdgePoints { ids, points, added }
    }

    /// [`EdgePoints::plain`], with samples beside each other where the edges
    /// lie close ([`crate::close_edges`]).
    pub fn apart(verts: &[DVec3], edges: &[Edge], ids: impl Iterator<Item = usize>) -> EdgePoints {
        let mut all = EdgePoints::plain(verts, edges, ids);
        let of_face: Vec<&Edge> = all.ids.iter().map(|&e| &edges[e]).collect();
        all.added = crate::close_edges::part_close_edges(&of_face, &mut all.points);
        all
    }

    /// The points of an edge from its start to its end.
    pub fn of(&self, edge: usize) -> &[DVec3] {
        let at = self.ids.binary_search(&edge);
        at.map_or(&[], |k| self.points[k].as_slice())
    }

    /// The places of the added points of an edge among those of a co-edge.
    pub fn added(&self, ce: CoEdge) -> Vec<usize> {
        let Ok(k) = self.ids.binary_search(&ce.edge) else {
            return Vec::new();
        };
        let last = self.points[k].len() - 1;
        match ce.reversed {
            true => self.added[k].iter().rev().map(|i| last - i).collect(),
            false => self.added[k].clone(),
        }
    }

    /// The points of a co-edge in loop direction.
    fn along(&self, ce: CoEdge) -> Vec<DVec3> {
        let mut p = self.of(ce.edge).to_vec();
        if ce.reversed {
            p.reverse();
        }
        p
    }
}

/// Unit tangent of a co-edge at its start (`end = false`) or end, in loop
/// direction.
pub fn use_tangent(edges: &[Edge], ce: CoEdge, end: bool) -> DVec3 {
    let e = &edges[ce.edge];
    let t = if end != ce.reversed { e.t1 } else { e.t0 };
    let d = e.curve.d1(t).normalize_or_zero();
    if ce.reversed {
        -d
    } else {
        d
    }
}

/// The face parameters of a point of a face's boundary: [`Surface::project`],
/// except that a point within [`tol::LINEAR`] of a side of a free-form
/// surface's parameter rectangle takes that side's parameters. An edge
/// sewn on from a neighbour lies on the side without being its iso; where
/// the surface is degenerate (the corners of a fill whose sides meet
/// tangentially) the plain projection of such a point strays inside.
pub fn face_uv(s: &Surface, p: DVec3) -> DVec2 {
    on_side(s, p, s.project(p))
}

/// [`face_uv`] of a boundary point whose parameters are about `near`.
pub(crate) fn face_uv_near(s: &Surface, p: DVec3, near: DVec2) -> DVec2 {
    let found = match s {
        Surface::Bspline(b) => b.project_from(p, near, tol::LINEAR),
        _ => None,
    };
    on_side(s, p, found.unwrap_or_else(|| s.project(p)))
}

/// `uv`, the parameters of `p`, moved onto a side it lies on ([`face_uv`]).
pub(crate) fn on_side(s: &Surface, p: DVec3, uv: DVec2) -> DVec2 {
    let Surface::Bspline(b) = s else {
        return uv;
    };
    match b.nearest_side_within(p, uv, tol::LINEAR) {
        Some((side, d)) if d <= tol::LINEAR && d <= s.eval(uv).distance(p) + tol::LINEAR => side,
        _ => uv,
    }
}

/// Parameters of a polyline on `s`, unwrapped continuously; points at a pole
/// take `u` from their neighbour.
pub(crate) fn polyline_uv(s: &Surface, pts: &[DVec3]) -> Vec<DVec2> {
    let dom = s.domain();
    let pole: Vec<bool> = pts
        .iter()
        .map(|&p| s.pole_at(p, tol::LINEAR).is_some())
        .collect();
    let mut run = Along::new(s);
    let mut uv: Vec<DVec2> = pts.iter().map(|&p| on_side(s, p, run.project(p))).collect();
    let mut prev: Option<DVec2> = None;
    for i in 0..uv.len() {
        if pole[i] {
            continue;
        }
        if let Some(q) = prev {
            if let Some(p) = dom.u_period {
                uv[i].x = nearest_periodic(uv[i].x, q.x, p);
            }
            if let Some(p) = dom.v_period {
                uv[i].y = nearest_periodic(uv[i].y, q.y, p);
            }
        }
        prev = Some(uv[i]);
    }
    for i in 0..uv.len() {
        if pole[i] {
            let nb = (0..i)
                .rev()
                .find(|&j| !pole[j])
                .or_else(|| (i + 1..uv.len()).find(|&j| !pole[j]));
            if let Some(j) = nb {
                uv[i].x = uv[j].x;
            }
        }
    }
    uv
}

/// Shift `uv` by whole periods so that its first point is nearest `target`.
pub(crate) fn align(s: &Surface, uv: &mut [DVec2], target: DVec2) {
    let Some(&first) = uv.first() else { return };
    let d = period_shift(s, first, target);
    for q in uv.iter_mut() {
        *q += d;
    }
}

/// The multiple of the periods that moves `from` nearest to `to`.
pub(crate) fn period_shift(s: &Surface, from: DVec2, to: DVec2) -> DVec2 {
    let dom = s.domain();
    let mut d = DVec2::ZERO;
    if let Some(p) = dom.u_period {
        d.x = nearest_periodic(from.x, to.x, p) - from.x;
    }
    if let Some(p) = dom.v_period {
        d.y = nearest_periodic(from.y, to.y, p) - from.y;
    }
    d
}

/// A co-edge of a loop in the parameter plane, or a pole segment
/// (`ce = None`, from one `u` to another at a pole vertex).
#[derive(Clone, Debug)]
pub(crate) struct UvHalf {
    pub ce: Option<CoEdge>,
    pub uv: Vec<DVec2>,
    /// The places in `uv` of points added for the sake of edges beside this
    /// one ([`EdgePoints::apart`]): unevenly spaced, they say little of its
    /// direction.
    pub added: Vec<usize>,
    pub start: usize,
    pub end: usize,
    /// A cut edge inside the face (both directions present), not a boundary
    /// co-edge of the face.
    pub cut: bool,
}

/// Direction in which a loop walks along the pole line (material on the
/// left; docs/design/kernel.md §5).
fn pole_sign(side: PoleSide, reversed: bool) -> f64 {
    let s = if side == PoleSide::Min { 1.0 } else { -1.0 };
    if reversed {
        -s
    } else {
        s
    }
}

/// A loop as a chain of [`UvHalf`]s on `surface` (which need not be the
/// face's own surface, only the same one: merging faces maps all of them into
/// one chart).
fn loop_halves(
    points: &EdgePoints,
    edges: &[Edge],
    surface: &Surface,
    reversed: bool,
    lp: &[CoEdge],
) -> Result<Vec<UvHalf>, UvError> {
    let period = surface.domain().u_period.unwrap_or(TAU);
    let mut out: Vec<UvHalf> = Vec::new();
    let mut prev_end: Option<DVec2> = None;
    let mut first_pole = None;
    for (k, &ce) in lp.iter().enumerate() {
        let pts = points.along(ce);
        let mut uv = polyline_uv(surface, &pts);
        let pole = surface.pole_at(pts[0], tol::LINEAR);
        let (start, end) = {
            let e = &edges[ce.edge];
            if ce.reversed {
                (e.end, e.start)
            } else {
                (e.start, e.end)
            }
        };
        match (prev_end, pole) {
            (Some(pe), Some(pole)) => {
                // Align everything but u, then walk along the pole line.
                let mut d = period_shift(surface, uv[0], pe);
                d.x = 0.0;
                for q in uv.iter_mut() {
                    *q += d;
                }
                let s = pole_sign(pole.side, reversed);
                let mut du = (s * (uv[0].x - pe.x)).rem_euclid(period);
                if du <= tol::PARAM {
                    du = period;
                }
                let u_new = pe.x + s * du;
                let shift = u_new - uv[0].x;
                for q in uv.iter_mut() {
                    q.x += shift;
                }
                out.push(UvHalf {
                    ce: None,
                    uv: vec![DVec2::new(pe.x, pole.v), DVec2::new(u_new, pole.v)],
                    added: Vec::new(),
                    start,
                    end: start,
                    cut: false,
                });
            }
            (Some(pe), None) => align(surface, &mut uv, pe),
            (None, p) => {
                if k == 0 {
                    first_pole = p;
                }
            }
        }
        prev_end = uv.last().copied();
        out.push(UvHalf {
            ce: Some(ce),
            uv,
            added: points.added(ce),
            start,
            end,
            cut: false,
        });
    }
    let (Some(last), Some(first)) = (prev_end, out.first().map(|h| h.uv[0])) else {
        return Err(UvError::OnlyPoles);
    };
    if let Some(pole) = first_pole {
        let s = pole_sign(pole.side, reversed);
        let mut du = (s * (first.x - last.x)).rem_euclid(period);
        if du <= tol::PARAM {
            du = period;
        }
        let u_new = last.x + s * du;
        if (u_new - first.x).abs() > tol::CLOSE || (last.y - first.y).abs() > tol::CLOSE {
            return Err(UvError::NotClosed);
        }
        let v = out[0].start;
        out.push(UvHalf {
            ce: None,
            uv: vec![DVec2::new(last.x, pole.v), DVec2::new(first.x, pole.v)],
            added: Vec::new(),
            start: v,
            end: v,
            cut: false,
        });
    } else if (last - first).abs().max_element() > tol::CLOSE {
        return Err(UvError::NotClosed);
    }
    Ok(out)
}

/// The loops of a face as chains of halves, holes shifted by whole periods
/// into the window of the outer loop (see [`crate::uv::align_holes`]).
pub(crate) fn face_halves(
    points: &EdgePoints,
    edges: &[Edge],
    surface: &Surface,
    reversed: bool,
    loops: &[Vec<CoEdge>],
) -> Result<Vec<Vec<UvHalf>>, UvError> {
    let mut out = loops
        .iter()
        .map(|lp| loop_halves(points, edges, surface, reversed, lp))
        .collect::<Result<Vec<_>, _>>()?;
    let mut uvs: Vec<Vec<crate::uv::UvPoint>> = out
        .iter()
        .map(|h| {
            polygon(h)
                .into_iter()
                .map(|uv| crate::uv::UvPoint { uv, p: DVec3::ZERO })
                .collect()
        })
        .collect();
    let before: Vec<DVec2> = uvs.iter().map(|l| l[0].uv).collect();
    crate::uv::align_holes(surface, &mut uvs);
    for (k, h) in out.iter_mut().enumerate() {
        let d = uvs[k][0].uv - before[k];
        if d != DVec2::ZERO {
            for half in h.iter_mut() {
                for q in half.uv.iter_mut() {
                    *q += d;
                }
            }
        }
    }
    Ok(out)
}

/// A closed polygon from a chain of halves (the closing point not repeated).
pub(crate) fn polygon(halves: &[UvHalf]) -> Vec<DVec2> {
    let mut poly = Vec::new();
    for h in halves {
        poly.extend_from_slice(&h.uv[..h.uv.len() - 1]);
    }
    poly
}

/// Signed area of a polygon (positive counter-clockwise).
pub fn area(poly: &[DVec2]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| poly[i].perp_dot(poly[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}

/// The edges of a set of polygons by the height they span, for the parity
/// test of a face with many holes: a point asks only the edges at its
/// height.
#[derive(Clone, Debug)]
struct Slabs {
    lo: f64,
    /// Slabs per unit of height.
    per: f64,
    slabs: Vec<Vec<[DVec2; 2]>>,
}

impl Slabs {
    fn new(polys: &[Vec<DVec2>], lo: f64, hi: f64) -> Slabs {
        let count = polys.iter().map(Vec::len).sum::<usize>();
        let n = (count / 8).clamp(1, 1024);
        let mut s = Slabs {
            lo,
            per: if hi > lo { n as f64 / (hi - lo) } else { 0.0 },
            slabs: vec![Vec::new(); n],
        };
        for poly in polys {
            for (i, &a) in poly.iter().enumerate() {
                let b = poly[(i + 1) % poly.len()];
                if a.y != b.y {
                    // (`slab` rises with the height: every height between the
                    // two falls between their slabs.)
                    for k in s.slab(a.y.min(b.y))..=s.slab(a.y.max(b.y)) {
                        s.slabs[k].push([a, b]);
                    }
                }
            }
        }
        s
    }

    fn slab(&self, y: f64) -> usize {
        (((y - self.lo) * self.per).max(0.0) as usize).min(self.slabs.len() - 1)
    }

    /// [`parity`] of the polygons at `q`.
    fn parity(&self, q: DVec2) -> bool {
        self.slabs[self.slab(q.y)]
            .iter()
            .filter(|[a, b]| {
                (a.y > q.y) != (b.y > q.y) && a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) > q.x
            })
            .count()
            % 2
            == 1
    }
}

/// Even-odd parity of a set of polygons at `q` (horizontal ray to +u).
pub(crate) fn parity(polys: &[Vec<DVec2>], q: DVec2) -> bool {
    let mut inside = false;
    for poly in polys {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > q.x {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

/// Bounds of a set of polygons.
pub(crate) fn bounds(polys: &[Vec<DVec2>]) -> (DVec2, DVec2) {
    polys.iter().flatten().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

/// Every representative of `uv` (shifted by whole periods) inside the bounds.
pub fn shifts(surface: &Surface, uv: DVec2, lo: DVec2, hi: DVec2) -> Vec<DVec2> {
    let dom = surface.domain();
    let range = |x: f64, lo: f64, hi: f64, p: Option<f64>| -> Vec<f64> {
        match p {
            None => vec![0.0],
            Some(p) => {
                let k0 = ((lo - x) / p).floor() as i64 - 1;
                let k1 = ((hi - x) / p).ceil() as i64 + 1;
                (k0..=k1.min(k0 + 8)).map(|k| k as f64 * p).collect()
            }
        }
    };
    let mut out = Vec::new();
    for du in range(uv.x, lo.x, hi.x, dom.u_period) {
        for dv in range(uv.y, lo.y, hi.y, dom.v_period) {
            out.push(uv + DVec2::new(du, dv));
        }
    }
    out
}

/// Tiny fixed offset that keeps parity tests off exact degeneracies (a
/// point exactly on a seam line, a scan line through a vertex).
const NUDGE: DVec2 = DVec2::new(1.234_567e-9, 2.345_678e-9);

/// Scale of the parameter directions at `uv` (length in space per unit).
pub fn metric(surface: &Surface, uv: DVec2) -> DVec2 {
    let [pu, pv] = surface.d1(uv);
    DVec2::new(pu.length().max(1e-9), pv.length().max(1e-9))
}

/// A point well inside the region bounded by `polys` (even-odd): the middle
/// of the widest scan-line interval, scored by its clearance in both
/// directions (in space units via `scale`).
pub fn interior_uv(polys: &[Vec<DVec2>], scale: DVec2) -> Option<DVec2> {
    interior_uvs(polys, scale).first().copied()
}

/// Every candidate of [`interior_uv`] with a positive clearance, best first. A
/// piece touched by the other solid along a line or at a point (a tangent
/// contact that is no edge of the piece) can have its best point exactly on the
/// other solid's boundary, where no ray decides; the others lie elsewhere.
pub(crate) fn interior_uvs(polys: &[Vec<DVec2>], scale: DVec2) -> Vec<DVec2> {
    let (lo, hi) = bounds(polys);
    if !(lo.is_finite() && hi.is_finite()) || hi.y <= lo.y || hi.x <= lo.x {
        return Vec::new();
    }
    let crossings = |horizontal: bool, c: f64| -> Vec<f64> {
        let mut xs = Vec::new();
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let (mut a, mut b) = (poly[i], poly[(i + 1) % n]);
                if !horizontal {
                    a = DVec2::new(a.y, a.x);
                    b = DVec2::new(b.y, b.x);
                }
                if (a.y > c) != (b.y > c) {
                    xs.push(a.x + (c - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        xs
    };
    let mut found: Vec<(f64, DVec2)> = Vec::new();
    for frac in [
        0.5, 0.31, 0.69, 0.17, 0.83, 0.42, 0.58, 0.07, 0.93, 0.25, 0.75,
    ] {
        let y = lo.y + (hi.y - lo.y) * (frac + 1.3e-7);
        let xs = crossings(true, y);
        for w in xs.chunks_exact(2) {
            // The middle of the interval, and points a third of the way in
            // from its ends (the middles of all scan lines of a symmetric
            // piece can lie on one line).
            for t in [0.5, 0.3, 0.7] {
                let x = w[0] + t * (w[1] - w[0]);
                let clear_x = (x - w[0]).min(w[1] - x) * scale.x;
                let ys = crossings(false, x);
                let mut clear_y = 0.0;
                for v in ys.chunks_exact(2) {
                    if v[0] <= y && y <= v[1] {
                        clear_y = (y - v[0]).min(v[1] - y) * scale.y;
                    }
                }
                let score = clear_x.min(clear_y);
                if score > 0.0 {
                    found.push((score, DVec2::new(x, y)));
                }
            }
        }
    }
    // Stable: equal scores keep the order of the scan lines.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|f| f.1).collect()
}

/// Where a point is relative to a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    In,
    /// On the boundary (within `LINEAR` of a boundary edge, or its gap).
    On,
    Out,
    /// Near a corner where the side cannot be decided (a cusp).
    Near,
}

#[derive(Clone, Debug)]
struct Seg {
    curve: Curve,
    t0: f64,
    t1: f64,
    rev: bool,
    /// Beyond this distance the polygon parity is exact.
    band: f64,
    /// The gap of the edge: within it a point is on the boundary.
    gap: f64,
    start: DVec3,
    end: DVec3,
    /// Points of the curve, for an upper bound of the distance to it.
    pts: Vec<DVec3>,
    /// A box holding the whole curve (the points' box grown by twice their
    /// largest spacing): a lower bound of the distance to it.
    lo: DVec3,
    hi: DVec3,
}

/// Points along an edge curve over `[t0, t1]` and a box holding the curve.
pub(super) fn seg_hull(curve: &Curve, t0: f64, t1: f64) -> (Vec<DVec3>, DVec3, DVec3) {
    const N: usize = 16;
    let pts: Vec<DVec3> = (0..=N)
        .map(|k| curve.eval(t0 + (t1 - t0) * k as f64 / N as f64))
        .collect();
    let gap = pts
        .windows(2)
        .map(|w| w[0].distance(w[1]))
        .fold(0.0, f64::max);
    let (lo, hi) = pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let sag = if matches!(curve, Curve::Line(_)) {
        0.0
    } else {
        2.0 * gap
    };
    let m = DVec3::splat(sag + 10.0 * tol::LINEAR);
    (pts, lo - m, hi + m)
}

#[derive(Clone, Copy, Debug)]
struct Corner {
    at: DVec3,
    /// Unit tangent of the outgoing co-edge.
    out: DVec3,
    /// Unit tangent pointing back along the incoming co-edge.
    back: DVec3,
    /// The face goes on across the outgoing, the incoming co-edge: a seam.
    across: [bool; 2],
}

/// A face mapped into its parameter plane, for point containment.
#[derive(Clone, Debug)]
pub struct FaceChart {
    pub surface: Surface,
    pub reversed: bool,
    pub polys: Vec<Vec<DVec2>>,
    pub lo: DVec2,
    pub hi: DVec2,
    segs: Vec<Seg>,
    corners: Vec<Corner>,
    /// Made by the first parity test.
    slabs: OnceLock<Slabs>,
}

/// Charts of faces seen recently, sized by their points (some 50 MB).
static KEPT: Kept<Arc<FaceChart>> = Kept::new(1 << 20);

/// Size of a curve for the chord error of its samples.
fn curve_size(c: &Curve) -> f64 {
    match c {
        Curve::Line(_) => 0.0,
        Curve::Circle(k) => k.radius,
        Curve::Ellipse(e) => e.a.max(e.b),
        // Samples of intersection curves are spaced like those of a circle
        // of half the curve's size (`MarchedCurve::sample_params`).
        Curve::Intersection(m) => {
            let (lo, hi) = m.points.iter().fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(lo, hi), &p| (lo.min(p), hi.max(p)),
            );
            0.5 * (hi - lo).length()
        }
        // Samples follow the turn of the tangent like a circle's: the
        // smallest radius of curvature bounds the chord error.
        Curve::Spline(s) => s.min_radius(),
        Curve::Bspline(b) => crate::sweep::min_radius(b),
    }
}

impl FaceChart {
    /// [`FaceChart::new`], or the chart made for the same face last time.
    /// The faces of a part are charted by every operation on it.
    pub fn shared(verts: &[DVec3], edges: &[Edge], face: &Face) -> Result<Arc<FaceChart>, UvError> {
        let mut key = Digest::new();
        key.placed_face(verts, edges, face);
        let key = key.key();
        if let Some(chart) = KEPT.get(key) {
            return Ok(chart);
        }
        let chart = Arc::new(FaceChart::new(verts, edges, face)?);
        KEPT.put(key, chart.clone(), chart.points());
        Ok(chart)
    }

    /// How many points it holds.
    fn points(&self) -> usize {
        let on_edges: usize = self.segs.iter().map(|s| s.pts.len()).sum();
        on_edges + self.polys.iter().map(Vec::len).sum::<usize>()
    }

    pub fn new(verts: &[DVec3], edges: &[Edge], face: &Face) -> Result<FaceChart, UvError> {
        let mut polys = Vec::new();
        let mut segs = Vec::new();
        let mut corners = Vec::new();
        let sagitta = 1.0 - (PI / SEGMENTS as f64).cos();
        let of_loops = face.loops.iter().flatten().map(|ce| ce.edge);
        // A seam is what the loops use twice. (The edge's own mark may be that
        // of the other solid, which had the edge first.)
        let mut used: Vec<usize> = of_loops.clone().collect();
        used.sort_unstable();
        let seam = |ce: CoEdge| {
            let first = used.partition_point(|&e| e < ce.edge);
            used.get(first + 1) == Some(&ce.edge)
        };
        let points = EdgePoints::apart(verts, edges, of_loops);
        let all = face_halves(&points, edges, &face.surface, face.reversed, &face.loops)?;
        for (lp, halves) in face.loops.iter().zip(&all) {
            polys.push(polygon(halves));
            for (k, &ce) in lp.iter().enumerate() {
                let e = &edges[ce.edge];
                if !e.seam {
                    let (pts, lo, hi) = seg_hull(&e.curve, e.t0, e.t1);
                    segs.push(Seg {
                        curve: e.curve.clone(),
                        t0: e.t0,
                        t1: e.t1,
                        rev: ce.reversed,
                        band: 8.0 * curve_size(&e.curve) * sagitta + 10.0 * tol::LINEAR + e.gap,
                        gap: e.gap,
                        start: verts[e.start],
                        end: verts[e.end],
                        pts,
                        lo,
                        hi,
                    });
                }
                let next = lp[(k + 1) % lp.len()];
                let at = verts[if ce.reversed { e.start } else { e.end }];
                corners.push(Corner {
                    at,
                    out: use_tangent(edges, next, false),
                    back: -use_tangent(edges, ce, true),
                    across: [seam(next), seam(ce)],
                });
            }
        }
        let (lo, hi) = bounds(&polys);
        Ok(FaceChart {
            surface: face.surface.clone(),
            reversed: face.reversed,
            polys,
            lo,
            hi,
            segs,
            corners,
            slabs: OnceLock::new(),
        })
    }

    /// Points well inside the face, the best first ([`interior_uvs`]). In the
    /// crescent between two edges that lie close the chords of both stand off
    /// their curves farther than these are apart: what is inside the polygons
    /// may be outside the face, and points between a sample of the one edge
    /// and the other are taken instead.
    pub(crate) fn interior(&self) -> Vec<DVec2> {
        let scale = metric(&self.surface, (self.lo + self.hi) / 2.0);
        let found = interior_uvs(&self.polys, scale);
        let inside = |uv: &DVec2| self.contains_at(*uv) != Where::Out;
        if found.first().is_some_and(inside) {
            return found;
        }
        let mut all = self.between_edges(scale);
        all.extend(found.iter().copied().filter(inside));
        if all.is_empty() {
            all = found;
        }
        all
    }

    /// The middles between samples of the boundary and the boundary across
    /// from them, the widest first.
    fn between_edges(&self, scale: DVec2) -> Vec<DVec2> {
        const LOOKS: usize = 48;
        let polys: Vec<Vec<DVec2>> = (self.polys.iter())
            .map(|poly| poly.iter().map(|&q| q * scale).collect())
            .collect();
        let sides = |poly: &[DVec2]| {
            let n = poly.len();
            (0..n)
                .map(|i| [poly[i], poly[(i + 1) % n]])
                .collect::<Vec<_>>()
        };
        let all: Vec<[DVec2; 2]> = polys.iter().flat_map(|p| sides(p)).collect();
        let mut found: Vec<(f64, DVec2)> = Vec::new();
        for poly in &polys {
            let n = poly.len();
            for i in (0..n).step_by(n.div_ceil(LOOKS)) {
                let at = poly[i];
                let along = poly[(i + 1) % n] - poly[(i + n - 1) % n];
                let Some(across) = along.perp().try_normalize() else {
                    continue;
                };
                for way in [across, -across] {
                    let far = (all.iter())
                        .filter(|[a, b]| *a != at && *b != at)
                        .filter_map(|&[a, b]| {
                            let side = b - a;
                            let turn = way.perp_dot(side);
                            let s = (a - at).perp_dot(way) / turn;
                            let reach = (a - at).perp_dot(side) / turn;
                            ((0.0..=1.0).contains(&s) && reach > 0.0).then_some(reach)
                        })
                        .fold(f64::INFINITY, f64::min);
                    let middle = (at + way * (0.5 * far)) / scale;
                    if far.is_finite() && self.contains_at(middle) == Where::In {
                        found.push((far, middle));
                    }
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().map(|f| f.1).collect()
    }

    fn outward(&self, p: DVec3) -> DVec3 {
        let n = self.surface.normal(self.surface.project(p));
        if self.reversed {
            -n
        } else {
            n
        }
    }

    /// Whether the parameter point (any period) is inside by parity.
    pub fn inside_uv(&self, uv: DVec2) -> bool {
        let test = |q: DVec2| {
            // Outside the bounds the parity is even.
            q.cmpge(self.lo).all()
                && q.cmple(self.hi).all()
                && self
                    .slabs
                    .get_or_init(|| Slabs::new(&self.polys, self.lo.y, self.hi.y))
                    .parity(q)
        };
        let dom = self.surface.domain();
        if dom.u_period.is_none() && dom.v_period.is_none() {
            return test(uv + NUDGE);
        }
        shifts(&self.surface, uv, self.lo, self.hi)
            .into_iter()
            .any(|q| test(q + NUDGE))
    }

    /// Where the surface point `p` lies relative to the face.
    pub fn contains(&self, p: DVec3) -> Where {
        self.contains_by(p, || self.surface.project(p))
    }

    /// [`FaceChart::contains`] of the point of the surface at `uv`.
    pub(crate) fn contains_at(&self, uv: DVec2) -> Where {
        self.contains_by(self.surface.eval(uv), || uv)
    }

    /// [`FaceChart::contains`], with the parameters of `p` for when they are
    /// asked for.
    fn contains_by(&self, p: DVec3, uv: impl Fn() -> DVec2) -> Where {
        let by_parity = || match self.inside_uv(uv()) {
            true => Where::In,
            false => Where::Out,
        };
        // Farther than its band from every segment, by their boxes: the
        // parity says it (most points of a face with many holes).
        let gap = |s: &Seg| (s.lo - p).max(p - s.hi).max(DVec3::ZERO).length();
        if !self.segs.iter().any(|s| gap(s) < s.band) {
            return by_parity();
        }
        // The nearest point of the boundary is no farther than the nearest
        // of the segments' points: a segment whose box is farther cannot hold
        // it and is not projected onto (projecting onto marched curves is
        // what costs).
        let bound = self
            .segs
            .iter()
            .flat_map(|s| s.pts.iter())
            .map(|q| q.distance_squared(p))
            .fold(f64::INFINITY, f64::min)
            .sqrt();
        let mut best: Option<(f64, usize, f64, DVec3)> = None;
        for (i, s) in self.segs.iter().enumerate() {
            if gap(s) > bound.max(s.gap) {
                continue;
            }
            let t = s.curve.project_in(p, s.t0, s.t1);
            let q = s.curve.eval(t);
            let d = q.distance(p);
            if d <= s.gap {
                return Where::On;
            }
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, i, t, q));
            }
        }
        if let Some((d, i, t, q)) = best {
            if d <= tol::LINEAR {
                return Where::On;
            }
            let s = &self.segs[i];
            if d < s.band {
                // An edge with a gap ends beside its vertices, up to the whole
                // gap away.
                let near = s.gap.max(1e-9);
                // A fitted curve ends beside its vertex too, by less than the
                // tolerance: a foot at the end of the range is at the corner.
                let slip = 1e-9 * (s.t1 - s.t0);
                let at_start = q.distance(s.start) <= near || t <= s.t0 + slip;
                let at_end = q.distance(s.end) <= near || t >= s.t1 - slip;
                if at_start || at_end {
                    return self.corner_test(p, if at_start { s.start } else { s.end });
                }
                let mut tan = s.curve.d1(t).normalize_or_zero();
                if s.rev {
                    tan = -tan;
                }
                let inward = self.outward(q).cross(tan);
                return if (p - q).dot(inward) > 0.0 {
                    Where::In
                } else {
                    Where::Out
                };
            }
        }
        by_parity()
    }

    /// Side of `p` at the corner(s) of the face at vertex `v`: inside if in
    /// the material sector of any corner there.
    fn corner_test(&self, p: DVec3, v: DVec3) -> Where {
        let n = self.outward(v);
        let w = (p - v).reject_from_normalized(n);
        let ang = |a: DVec3, x: DVec3| -> f64 { n.dot(a.cross(x)).atan2(a.dot(x)).rem_euclid(TAU) };
        let mut near = false;
        for c in self.corners.iter().filter(|c| c.at.distance(v) < 1e-9) {
            let (a, b) = (c.out.reject_from(n), c.back.reject_from(n));
            let tb = ang(a, b);
            if !(1e-9..=TAU - 1e-9).contains(&tb) {
                near = true;
                continue;
            }
            let tw = ang(a, w);
            // On a seam that leaves the corner the point is in no sector
            // beside it, or in either by rounding: it is inside the face.
            let along = [tw.min(TAU - tw), (tw - tb).abs()];
            let on_seam = (0..2).any(|k| c.across[k] && along[k] <= tol::ANGULAR);
            if on_seam || tw > 0.0 && tw < tb {
                return Where::In;
            }
        }
        if near {
            Where::Near
        } else {
            Where::Out
        }
    }
}

#[cfg(test)]
#[path = "chart_tests.rs"]
mod tests;
