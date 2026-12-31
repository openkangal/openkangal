// SPDX-License-Identifier: AGPL-3.0-or-later
//! Intersections of planar B-splines with lines, circles, other B-splines
//! and themselves (docs/design/bspline.md).
//!
//! - **Line, circle:** on every Bezier piece the intersection condition is a
//!   polynomial in Bernstein form (line: `w_i (P_i − o)·n`; circle: the
//!   product form of `|A − cW|² − r²W²`). Its coefficients bound it, so
//!   pieces without a root are dropped, a single sign change isolates a
//!   simple root (refined by bisection on the exact distance), and places
//!   where it stays within the tolerance are classified by sampling: a sign
//!   change is a crossing, none a touch; a whole piece within the tolerance
//!   is an overlap (a polynomial that vanishes on an interval vanishes on its
//!   piece).
//! - **B-spline / B-spline:** recursive subdivision of pairs of Bezier pieces
//!   whose boxes (grown by the tolerance) meet; a pair where one piece lies
//!   on the other within the tolerance is an overlap and is not subdivided
//!   further; flat pairs seed Newton's method on `A(s) = B(t)`, with a
//!   closest-pair iteration where the curves are tangent.
//! - **Self-intersection:** the curve cut into pieces whose tangent cone is
//!   narrower than a half-turn (such a piece cannot meet itself), then every
//!   pair of pieces as above, ignoring the joints of neighbouring pieces.
//!
//! Every distance uses [`tol::LINEAR`]: points closer than it are one point.

use super::query::{flatness, hull, split_bezier};
use super::{BsplineCurve2, H};
use crate::tol;
use glam::DVec2;
use std::f64::consts::TAU;

/// How two curves meet at an intersection point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// They cross (also a tangential crossing, as at an inflection).
    Cross,
    /// They touch tangentially and stay on one side.
    Touch,
}

/// An intersection of two planar curves. `a` is the parameter on the
/// B-spline, `b` on the other curve (line: `origin + b·dir`; circle: the
/// angle in `[0, 2π)`; B-spline: its parameter).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit2 {
    Point {
        a: f64,
        b: f64,
        p: DVec2,
        contact: Contact,
    },
    /// The curves coincide (within the tolerance) for `a` in `[a[0], a[1]]`;
    /// `b[0]`, `b[1]` are the other curve's parameters at those ends.
    Overlap { a: [f64; 2], b: [f64; 2] },
}

impl Hit2 {
    /// The parameter on the B-spline (an overlap: its start).
    pub fn a(&self) -> f64 {
        match self {
            Hit2::Point { a, .. } => *a,
            Hit2::Overlap { a, .. } => a[0],
        }
    }
}

type Piece = (f64, f64, Vec<H<DVec2>>);

fn binom(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

fn split_scalar(c: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = c.len();
    let mut w = c.to_vec();
    let mut left = vec![w[0]];
    let mut right = vec![w[n - 1]];
    for level in 1..n {
        for i in 0..n - level {
            w[i] = 0.5 * (w[i] + w[i + 1]);
        }
        left.push(w[0]);
        right.push(w[n - 1 - level]);
    }
    right.reverse();
    (left, right)
}

/// Bisection for a sign change of `f` in `[lo, hi]`.
fn bisect(f: &dyn Fn(f64) -> f64, mut lo: f64, mut hi: f64) -> f64 {
    let flo = f(lo);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            break;
        }
        if (f(mid) > 0.0) == (flo > 0.0) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Where a scalar condition vanishes on the curve's pieces.
#[derive(Default)]
struct Roots {
    /// Simple roots (sign changes).
    roots: Vec<f64>,
    /// Intervals within the tolerance; `true` when a whole piece.
    zones: Vec<(f64, f64, bool)>,
}

fn scalar_rec(
    c: &[f64],
    lo: f64,
    hi: f64,
    eps: f64,
    depth: usize,
    out: &mut Roots,
    f: &dyn Fn(f64) -> f64,
) {
    let (mn, mx) = c
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| {
            (a.min(v), b.max(v))
        });
    if mn > eps || mx < -eps {
        return;
    }
    if mn >= -eps && mx <= eps {
        out.zones.push((lo, hi, depth == 0));
        return;
    }
    if depth >= 52 || hi - lo <= 1e-14 * (1.0 + lo.abs().max(hi.abs())) {
        out.zones.push((lo, hi, false));
        return;
    }
    let (c0, cn) = (c[0], c[c.len() - 1]);
    let changes = c
        .windows(2)
        .filter(|w| (w[0] > 0.0) != (w[1] > 0.0) && w[0] != 0.0 && w[1] != 0.0)
        .count();
    if changes == 1 && c0.abs() > eps && cn.abs() > eps && (c0 > 0.0) != (cn > 0.0) {
        out.roots.push(bisect(f, lo, hi));
        return;
    }
    let mid = 0.5 * (lo + hi);
    let (l, r) = split_scalar(c);
    scalar_rec(&l, lo, mid, eps, depth + 1, out, f);
    scalar_rec(&r, mid, hi, eps, depth + 1, out, f);
}

/// Classifies the zero set of the signed distance `f` (whose Bernstein
/// coefficients per piece `coefs` gives with the bound `eps`).
fn scalar_hits(
    pieces: &[(f64, f64, Vec<f64>, f64)],
    f: &dyn Fn(f64) -> f64,
    pt: &dyn Fn(f64) -> DVec2,
) -> (Vec<(f64, Contact)>, Vec<[f64; 2]>) {
    let mut r = Roots::default();
    for (t0, t1, c, eps) in pieces {
        scalar_rec(c, *t0, *t1, *eps, 0, &mut r, f);
    }
    r.zones.sort_by(|x, y| x.0.total_cmp(&y.0));
    // Merge touching zones (an overlap only from whole pieces).
    let mut merged: Vec<(f64, f64, bool)> = Vec::new();
    for z in r.zones {
        match merged.last_mut() {
            Some(m) if z.0 <= m.1 && z.2 == m.2 => m.1 = m.1.max(z.1),
            _ => merged.push(z),
        }
    }
    let mut points: Vec<(f64, Contact)> = r.roots.iter().map(|&t| (t, Contact::Cross)).collect();
    let mut overlaps = Vec::new();
    for (z0, z1, whole) in merged {
        if whole {
            overlaps.push([z0, z1]);
            continue;
        }
        let k = 16;
        let ts: Vec<f64> = (0..=k)
            .map(|j| z0 + (z1 - z0) * j as f64 / k as f64)
            .collect();
        let vs: Vec<f64> = ts.iter().map(|&t| f(t)).collect();
        let mut crossed = false;
        for j in 0..k {
            if (vs[j] > 0.0) != (vs[j + 1] > 0.0) && vs[j] != 0.0 && vs[j + 1] != 0.0 {
                points.push((bisect(f, ts[j], ts[j + 1]), Contact::Cross));
                crossed = true;
            }
        }
        if !crossed {
            // A touch: the smallest |f| (golden-section refinement).
            let j = (0..=k)
                .min_by(|&a, &b| vs[a].abs().total_cmp(&vs[b].abs()))
                .unwrap_or(0);
            let (mut lo, mut hi) = (ts[j.saturating_sub(1)], ts[(j + 1).min(k)]);
            let g = 0.5 * (5f64.sqrt() - 1.0);
            for _ in 0..200 {
                let (x1, x2) = (hi - g * (hi - lo), lo + g * (hi - lo));
                if x2 - x1 <= 0.0 || hi - lo <= 1e-15 * (1.0 + hi.abs()) {
                    break;
                }
                if f(x1).abs() <= f(x2).abs() {
                    hi = x2;
                } else {
                    lo = x1;
                }
            }
            let t = 0.5 * (lo + hi);
            if f(t).abs() <= tol::LINEAR {
                points.push((t, Contact::Touch));
            }
        }
    }
    points.retain(|&(t, _)| !overlaps.iter().any(|o| t >= o[0] && t <= o[1]));
    // Roots closer than the tolerance are one point: an odd number of
    // crossings crosses, an even number touches.
    points.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<(f64, Contact)> = Vec::new();
    let mut k = 0;
    while k < points.len() {
        let mut j = k + 1;
        while j < points.len() && (pt(points[j].0) - pt(points[j - 1].0)).length() <= tol::LINEAR {
            j += 1;
        }
        let crossings = points[k..j]
            .iter()
            .filter(|p| p.1 == Contact::Cross)
            .count();
        let contact = if crossings % 2 == 1 {
            Contact::Cross
        } else {
            Contact::Touch
        };
        out.push((points[(k + j - 1) / 2].0, contact));
        k = j;
    }
    (out, overlaps)
}

impl BsplineCurve2 {
    fn pieces(&self) -> Vec<Piece> {
        self.bezier_hom()
    }

    /// Drops repeated points (closer than the tolerance, found from several
    /// pieces) and sorts the hits by `a`.
    fn tidy(&self, mut pts: Vec<(f64, f64, Contact)>, overlaps: Vec<Hit2>) -> Vec<Hit2> {
        pts.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut out: Vec<Hit2> = Vec::new();
        let mut last: Option<(f64, f64, DVec2, Contact)> = None;
        for (a, b, c) in pts {
            let p = self.eval(a);
            if let Some((la, lb, lp, lc)) = last {
                if lp.distance(p) <= tol::LINEAR {
                    continue;
                }
                out.push(Hit2::Point {
                    a: la,
                    b: lb,
                    p: lp,
                    contact: lc,
                });
            }
            last = Some((a, b, p, c));
        }
        if let Some((a, b, p, contact)) = last {
            out.push(Hit2::Point { a, b, p, contact });
        }
        out.extend(overlaps);
        out.sort_by(|x, y| x.a().total_cmp(&y.a()));
        out
    }

    /// Intersections with the infinite line `origin + b·dir`.
    pub fn intersect_line(&self, origin: DVec2, dir: DVec2) -> Vec<Hit2> {
        let len2 = dir.length_squared();
        if !(len2.is_finite() && len2 > 0.0) || !origin.is_finite() {
            return Vec::new();
        }
        let n = dir.perp() / len2.sqrt();
        let pieces: Vec<_> = self
            .pieces()
            .into_iter()
            .map(|(t0, t1, pts)| {
                let wmax = pts.iter().fold(0.0f64, |m, h| m.max(h.w));
                let c = pts.iter().map(|h| (h.p - origin * h.w).dot(n)).collect();
                (t0, t1, c, tol::LINEAR * wmax)
            })
            .collect();
        let f = |t: f64| (self.eval(t) - origin).dot(n);
        let (points, overlaps) = scalar_hits(&pieces, &f, &|t| self.eval(t));
        let b_of = |t: f64| (self.eval(t) - origin).dot(dir) / len2;
        let pts = points.into_iter().map(|(t, c)| (t, b_of(t), c)).collect();
        let ov = overlaps
            .into_iter()
            .map(|o| Hit2::Overlap {
                a: o,
                b: [b_of(o[0]), b_of(o[1])],
            })
            .collect();
        self.tidy(pts, ov)
    }

    /// Intersections with the circle around `center`; `b` is the angle.
    pub fn intersect_circle(&self, center: DVec2, radius: f64) -> Vec<Hit2> {
        if !(radius.is_finite() && radius > 0.0) || !center.is_finite() {
            return Vec::new();
        }
        let p = self.degree();
        let pieces: Vec<_> = self
            .pieces()
            .into_iter()
            .map(|(t0, t1, pts)| {
                let wmax = pts.iter().fold(0.0f64, |m, h| m.max(h.w));
                let v: Vec<DVec2> = pts.iter().map(|h| h.p - center * h.w).collect();
                let c = (0..=2 * p)
                    .map(|k| {
                        let mut s = 0.0;
                        for i in k.saturating_sub(p)..=k.min(p) {
                            let j = k - i;
                            s += binom(p, i)
                                * binom(p, j)
                                * (v[i].dot(v[j]) - radius * radius * pts[i].w * pts[j].w);
                        }
                        s / binom(2 * p, k)
                    })
                    .collect();
                let eps = wmax * wmax * tol::LINEAR * (2.0 * radius + tol::LINEAR);
                (t0, t1, c, eps)
            })
            .collect();
        let f = |t: f64| self.eval(t).distance(center) - radius;
        let (points, overlaps) = scalar_hits(&pieces, &f, &|t| self.eval(t));
        let b_of = |t: f64| crate::curve::wrap_angle((self.eval(t) - center).to_angle());
        let pts = points.into_iter().map(|(t, c)| (t, b_of(t), c)).collect();
        let ov = overlaps
            .into_iter()
            .map(|o| Hit2::Overlap {
                a: o,
                b: [b_of(o[0]), b_of(o[1])],
            })
            .collect();
        let mut out = self.tidy(pts, ov);
        for h in &mut out {
            if let Hit2::Point { b, .. } = h {
                if *b >= TAU {
                    *b = 0.0;
                }
            }
        }
        out
    }

    /// Intersections with another B-spline (`b` is its parameter).
    pub fn intersect(&self, other: &BsplineCurve2) -> Vec<Hit2> {
        let mut ctx = Pairs::default();
        for a in self.pieces() {
            for b in other.pieces() {
                pair_rec(self, other, &a, &b, 0, &mut ctx);
            }
        }
        ctx.finish(self, other, &|_, _| false)
    }

    /// Where the curve meets itself (crossings, touches, overlapping
    /// stretches; `a < b`), apart from the joint of a closed curve.
    pub fn self_intersections(&self) -> Vec<Hit2> {
        let mut pieces = Vec::new();
        for pc in self.pieces() {
            simple_pieces(pc, 0, &mut pieces);
        }
        let n = pieces.len();
        let [d0, d1] = self.domain();
        let closed = self.is_closed();
        let eps = 1e-9 * (d1 - d0);
        let mut ctx = Pairs::default();
        for i in 0..n {
            for j in i + 1..n {
                pair_rec(self, self, &pieces[i], &pieces[j], 0, &mut ctx);
            }
        }
        // Joints of neighbouring pieces (and the ends of a closed curve) are
        // no intersection.
        let joints: Vec<f64> = pieces.iter().skip(1).map(|p| p.0).collect();
        let is_joint = |a: f64, b: f64| {
            let (a, b) = (a.min(b), a.max(b));
            joints
                .iter()
                .any(|&j| (a - j).abs() <= eps && (b - j).abs() <= eps)
                || (closed && (a - d0).abs() <= eps && (b - d1).abs() <= eps)
        };
        let hits = ctx.finish(self, self, &is_joint);
        hits.into_iter()
            .map(|h| match h {
                Hit2::Point { a, b, p, contact } if a > b => Hit2::Point {
                    a: b,
                    b: a,
                    p,
                    contact,
                },
                other => other,
            })
            .collect()
    }

    /// Whether the curve neither crosses, touches nor overlaps itself.
    pub fn is_simple(&self) -> bool {
        self.self_intersections().is_empty()
    }
}

/// Splits a piece until its tangent cone (spanned by the differences of its
/// control points) is narrower than a half-turn.
fn simple_pieces(pc: Piece, depth: usize, out: &mut Vec<Piece>) {
    let pts: Vec<DVec2> = pc.2.iter().map(|h| h.point()).collect();
    let mut dirs = Vec::new();
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let d = pts[j] - pts[i];
            if d.length() > 0.0 {
                dirs.push(d);
            }
        }
    }
    let narrow = match dirs.first() {
        None => true,
        Some(&r) => {
            let (mut lo, mut hi) = (0.0f64, 0.0f64);
            for d in &dirs {
                let a = r.perp_dot(*d).atan2(r.dot(*d));
                lo = lo.min(a);
                hi = hi.max(a);
            }
            hi - lo < std::f64::consts::PI - 1e-3 && hi < 3.1 && lo > -3.1
        }
    };
    if narrow || depth >= 24 {
        out.push(pc);
        return;
    }
    let mid = 0.5 * (pc.0 + pc.1);
    let (l, r) = split_bezier(&pc.2, 0.5);
    simple_pieces((pc.0, mid, l), depth + 1, out);
    simple_pieces((mid, pc.1, r), depth + 1, out);
}

#[derive(Default)]
struct Pairs {
    points: Vec<(f64, f64)>,
    /// `(a0, a1, b0, b1)`
    overlaps: Vec<(f64, f64, f64, f64)>,
}

fn grow(lo: DVec2, hi: DVec2, by: f64) -> (DVec2, DVec2) {
    (lo - DVec2::splat(by), hi + DVec2::splat(by))
}

/// Is every sample of piece `a` within the tolerance of curve `cb` over
/// `[b0, b1]`? Returns the parameters on `cb` of `a`'s ends.
fn lies_on(ca: &BsplineCurve2, a: &Piece, cb: &BsplineCurve2, b: &Piece) -> Option<(f64, f64)> {
    let (lo, hi) = hull(&a.2);
    if (hi - lo).length() <= 10.0 * tol::LINEAR {
        return None;
    }
    let mut ends = (0.0, 0.0);
    for k in 0..=8 {
        let s = a.0 + (a.1 - a.0) * k as f64 / 8.0;
        let q = ca.eval(s);
        let t = cb.closest_on(q, b.0, b.1);
        if cb.eval(t).distance(q) > tol::LINEAR {
            return None;
        }
        if k == 0 {
            ends.0 = t;
        }
        if k == 8 {
            ends.1 = t;
        }
    }
    Some(ends)
}

impl BsplineCurve2 {
    /// Closest parameter to `q` within `[t0, t1]` by sampling and a
    /// safeguarded Newton iteration (no copy of the curve).
    fn closest_on(&self, q: DVec2, t0: f64, t1: f64) -> f64 {
        let k = 16;
        let (mut best, mut bd) = (t0, f64::INFINITY);
        for j in 0..=k {
            let t = t0 + (t1 - t0) * j as f64 / k as f64;
            let d = self.eval(t).distance(q);
            if d < bd {
                (best, bd) = (t, d);
            }
        }
        let h = (t1 - t0) / k as f64;
        let t = self.refine_min(q, best, (best - h).max(t0), (best + h).min(t1));
        if self.eval(t).distance(q) <= bd {
            t
        } else {
            best
        }
    }
}

fn pair_rec(
    ca: &BsplineCurve2,
    cb: &BsplineCurve2,
    a: &Piece,
    b: &Piece,
    depth: usize,
    ctx: &mut Pairs,
) {
    let (alo, ahi) = grow(hull(&a.2).0, hull(&a.2).1, tol::LINEAR);
    let (blo, bhi) = hull(&b.2);
    if alo.x > bhi.x || alo.y > bhi.y || blo.x > ahi.x || blo.y > ahi.y {
        return;
    }
    if let Some((b0, b1)) = lies_on(ca, a, cb, b) {
        ctx.overlaps.push((a.0, a.1, b0, b1));
        return;
    }
    if let Some((a0, a1)) = lies_on(cb, b, ca, a) {
        ctx.overlaps.push((a0, a1, b.0, b.1));
        return;
    }
    let (sa, sb) = ((ahi - alo).length(), (bhi - blo).length());
    let (fa, fb) = (flatness(&a.2), flatness(&b.2));
    let flat = |f: f64, s: f64| f <= tol::LINEAR || f <= 1e-2 * s;
    let (a_first, a_last) = (a.2[0].point(), a.2[a.2.len() - 1].point());
    let (b_first, b_last) = (b.2[0].point(), b.2[b.2.len() - 1].point());
    let (da, db) = (a_last - a_first, b_last - b_first);
    let sin = da.perp_dot(db).abs() / (da.length() * db.length()).max(1e-300);
    let leaf = depth >= 60
        || (flat(fa, sa)
            && flat(fb, sb)
            && (sin > 0.1 || (fa <= tol::LINEAR && fb <= tol::LINEAR)));
    if leaf {
        // Seed: where the chords meet (clamped), else the midpoints.
        let den = da.perp_dot(db);
        let (u, v) = if den.abs() > 1e-300 {
            let w = b_first - a_first;
            (
                (w.perp_dot(db) / den).clamp(0.0, 1.0),
                (w.perp_dot(da) / den).clamp(0.0, 1.0),
            )
        } else {
            (0.5, 0.5)
        };
        let s = a.0 + (a.1 - a.0) * u;
        let t = b.0 + (b.1 - b.0) * v;
        if let Some(st) = newton_pair(ca, cb, s, t, a, b) {
            ctx.points.push(st);
        }
        return;
    }
    let a_done = fa <= tol::LINEAR;
    let b_done = fb <= tol::LINEAR;
    if (sa >= sb && !a_done) || b_done {
        let mid = 0.5 * (a.0 + a.1);
        let (l, r) = split_bezier(&a.2, 0.5);
        pair_rec(ca, cb, &(a.0, mid, l), b, depth + 1, ctx);
        pair_rec(ca, cb, &(mid, a.1, r), b, depth + 1, ctx);
    } else {
        let mid = 0.5 * (b.0 + b.1);
        let (l, r) = split_bezier(&b.2, 0.5);
        pair_rec(ca, cb, a, &(b.0, mid, l), depth + 1, ctx);
        pair_rec(ca, cb, a, &(mid, b.1, r), depth + 1, ctx);
    }
}

/// Newton's method on `A(s) − B(t) = 0`, then (where the curves are
/// tangent and Newton stalls) on the closest pair; `Some` when the points
/// end within the tolerance. Parameters stay near the pieces.
fn newton_pair(
    ca: &BsplineCurve2,
    cb: &BsplineCurve2,
    s: f64,
    t: f64,
    a: &Piece,
    b: &Piece,
) -> Option<(f64, f64)> {
    let [da0, da1] = ca.domain();
    let [db0, db1] = cb.domain();
    let (ma, mb) = (a.1 - a.0, b.1 - b.0);
    let clamp_a = |s: f64| s.clamp((a.0 - ma).max(da0), (a.1 + ma).min(da1));
    let clamp_b = |t: f64| t.clamp((b.0 - mb).max(db0), (b.1 + mb).min(db1));
    let (mut s, mut t) = (s, t);
    for _ in 0..50 {
        let [pa, a1, _] = ca.ders(s);
        let [pb, b1, _] = cb.ders(t);
        let f = pa - pb;
        if f.length() <= 1e-14 * (1.0 + pa.length()) {
            break;
        }
        let det = -a1.perp_dot(b1);
        if det.abs() <= 1e-14 * a1.length() * b1.length() {
            break;
        }
        // [a1, -b1] (ds, dt) = -f
        let ds = (-f).perp_dot(-b1) / det;
        let dt = a1.perp_dot(-f) / det;
        let (ns, nt) = (clamp_a(s + ds), clamp_b(t + dt));
        if (ns - s).abs() <= 1e-16 * (1.0 + s.abs()) && (nt - t).abs() <= 1e-16 * (1.0 + t.abs()) {
            (s, t) = (ns, nt);
            break;
        }
        (s, t) = (ns, nt);
    }
    if ca.eval(s).distance(cb.eval(t)) > 1e-10 * (1.0 + ca.eval(s).length()) {
        // Closest pair: Newton on the gradient of |A(s) − B(t)|² / 2.
        for _ in 0..100 {
            let [pa, a1, a2] = ca.ders(s);
            let [pb, b1, b2] = cb.ders(t);
            let f = pa - pb;
            let g = [f.dot(a1), -f.dot(b1)];
            let h = [
                [a1.dot(a1) + f.dot(a2), -a1.dot(b1)],
                [-a1.dot(b1), b1.dot(b1) - f.dot(b2)],
            ];
            let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
            let (ds, dt) = if det > 0.0 && h[0][0] > 0.0 {
                (
                    -(h[1][1] * g[0] - h[0][1] * g[1]) / det,
                    -(h[0][0] * g[1] - h[1][0] * g[0]) / det,
                )
            } else {
                // Gradient step.
                let l = (a1.dot(a1) + b1.dot(b1)).max(1e-300);
                (-g[0] / l, -g[1] / l)
            };
            let (ns, nt) = (clamp_a(s + ds), clamp_b(t + dt));
            let done = (ns - s).abs() <= 1e-15 * (1.0 + s.abs())
                && (nt - t).abs() <= 1e-15 * (1.0 + t.abs());
            (s, t) = (ns, nt);
            if done {
                break;
            }
        }
    }
    (ca.eval(s).distance(cb.eval(t)) <= tol::LINEAR).then_some((s, t))
}

impl Pairs {
    fn finish(
        self,
        ca: &BsplineCurve2,
        cb: &BsplineCurve2,
        skip: &dyn Fn(f64, f64) -> bool,
    ) -> Vec<Hit2> {
        // Overlaps: merge fragments that follow each other along `a`.
        let mut ov = self.overlaps;
        ov.sort_by(|x, y| x.0.total_cmp(&y.0));
        let [d0, d1] = ca.domain();
        let gap = 1e-9 * (d1 - d0);
        let mut merged: Vec<(f64, f64, f64, f64)> = Vec::new();
        for o in ov {
            match merged.last_mut() {
                Some(m) if o.0 <= m.1 + gap => {
                    if o.1 > m.1 {
                        m.1 = o.1;
                        m.3 = o.3;
                    }
                }
                _ => merged.push(o),
            }
        }
        // For a curve against itself, an overlap is found twice (a on b and
        // b on a): keep each stretch once, with a before b.
        let same = std::ptr::eq(ca, cb);
        let mut overlaps: Vec<(f64, f64, f64, f64)> = Vec::new();
        for m in merged {
            if same {
                let (b_lo, b_hi) = (m.2.min(m.3), m.2.max(m.3));
                if b_hi < m.0 || (m.1 - m.0) <= gap || (skip(m.0, b_lo) && skip(m.1, b_hi)) {
                    continue;
                }
            }
            overlaps.push(m);
        }
        let in_overlap = |s: f64, t: f64| {
            overlaps.iter().any(|o| {
                let (b_lo, b_hi) = (o.2.min(o.3), o.2.max(o.3));
                (s >= o.0 - gap && s <= o.1 + gap && t >= b_lo - gap && t <= b_hi + gap)
                    || (same
                        && t >= o.0 - gap
                        && t <= o.1 + gap
                        && s >= b_lo - gap
                        && s <= b_hi + gap)
            })
        };
        let pts: Vec<(f64, f64, Contact)> = self
            .points
            .into_iter()
            .filter(|&(s, t)| !skip(s, t) && !in_overlap(s, t))
            .filter(|&(s, t)| !(same && (s - t).abs() <= gap))
            .map(|(s, t)| (s, t, contact_of(ca, cb, s, t)))
            .collect();
        let ov = overlaps
            .into_iter()
            .map(|o| Hit2::Overlap {
                a: [o.0, o.1],
                b: [o.2, o.3],
            })
            .collect();
        ca.tidy(pts, ov)
    }
}

/// Cross or touch at `A(s) = B(t)`: tangent there and `B` on one side of
/// `A` just before and after.
fn contact_of(ca: &BsplineCurve2, cb: &BsplineCurve2, s: f64, t: f64) -> Contact {
    let a1 = ca.d1(s);
    let b1 = cb.d1(t);
    let sin = a1.perp_dot(b1).abs() / (a1.length() * b1.length()).max(1e-300);
    if sin > 1e-6 {
        return Contact::Cross;
    }
    let [d0, d1] = cb.domain();
    let h = 1e-4 * (d1 - d0);
    let base = ca.eval(s);
    let side = |tt: f64| a1.perp_dot(cb.eval(tt) - base);
    let (l, r) = (side((t - h).max(d0)), side((t + h).min(d1)));
    if (l > 0.0) != (r > 0.0) && l != 0.0 && r != 0.0 {
        Contact::Cross
    } else {
        Contact::Touch
    }
}
