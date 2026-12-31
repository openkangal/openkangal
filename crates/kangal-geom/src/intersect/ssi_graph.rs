// SPDX-License-Identifier: AGPL-3.0-or-later
//! A B-spline surface whose parameter lines of one direction all run through
//! the other surface: the intersection solved along them
//! (docs/design/intersections.md §5, "A graph over one parameter").
//!
//! The flank of a thread meets the cylinder of its shank, its crest the end
//! plane, a loft's side a plane across it: along every line `t = const` of
//! the B-spline surface `S(w, t)` the signed distance `f(w)` to the other
//! surface `O` only grows (or only falls). Then each line meets `O` at most
//! once, there is no closed loop and no branch point, and the intersection
//! is the curve `w(t)` over the intervals of `t` where the two ends of the
//! line lie on different sides of `O`. Every point is solved on its line by
//! a bracketed search: no marching, so no step to choose and no end to
//! creep up to, however many turns the surface makes.
//!
//! Whether the lines cross `O` everywhere is judged on a grid finer than the
//! knot spans. Anything not decided with a margin (a line nearly along `O`,
//! an end of the lines touching `O`) goes to the general method (the
//! caller's `None`).

use super::marched::{tangent_at, End, MarchedCurve};
use super::poly::golden_min;
use super::{signed_distance, Aabb};
use crate::bspline::BsplineSurface;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// Grid intervals per knot span along the solved lines and across them.
const PER_LINE: usize = 3;
const PER_SPAN: usize = 4;
/// Most grid points tried.
const MAX_GRID: usize = 120_000;
/// Smallest sine of the angle between a parameter line and `O` on the grid
/// (a square thread's flank meets an end plane at its lead angle: 0.002 is
/// a pitch of 0.6 on a diameter of 100).
const MIN_SINE: f64 = 0.002;
/// Largest change of that sine between neighbouring grid points, as a
/// share of the sine itself: it cannot reach zero between them.
const MAX_CHANGE: f64 = 0.5;
/// How far past the ends of the domain the curve is followed (a share of
/// the domain; the surface is defined a little further): it crosses the
/// face's boundary instead of ending on it.
const PAD: f64 = 1e-3;
/// Largest turn of the curve over one chord (as the tracer's step).
const MAX_TURN: f64 = 0.1;
/// Deepest bisection of one skeleton chord.
const MAX_DEPTH: u32 = 30;

/// The intersection of `x` and `y` in `region`, one of them a B-spline
/// surface, the other an analytic one; the curves are kept with `march`
/// (the same surfaces, or those they are the forms of). `None`: not a graph
/// (module documentation).
pub(super) fn graph(
    x: &Surface,
    y: &Surface,
    march: [&Surface; 2],
    region: &Aabb,
) -> Option<Vec<MarchedCurve>> {
    let (s, o) = match (x, y) {
        (Surface::Bspline(s), o) | (o, Surface::Bspline(s)) => (s.as_ref(), o),
        _ => return None,
    };
    if !matches!(
        o,
        Surface::Plane(_)
            | Surface::Cylinder(_)
            | Surface::Cone(_)
            | Surface::Sphere(_)
            | Surface::Torus(_)
    ) {
        return None;
    }
    (0..2).find_map(|line| Lines::new(s, o, line)?.curves(march, region))
}

/// The parameters of direction `dir` on a grid of `per` intervals per knot
/// span, from a little before the domain to a little past it.
fn grid(s: &BsplineSurface, dir: usize, per: usize) -> Vec<f64> {
    let br = s.breaks(dir);
    let mut out = Vec::with_capacity(per * br.len() + 2);
    let pad = (0.5 * s.extension(dir)).min(PAD * (br[br.len() - 1] - br[0]));
    if pad > 0.0 {
        out.push(br[0] - pad);
    }
    for w in br.windows(2) {
        out.extend((0..per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
    }
    out.push(br[br.len() - 1]);
    if pad > 0.0 {
        out.push(br[br.len() - 1] + pad);
    }
    out
}

/// The parameter lines of `s` along direction `line`, crossing `o`.
struct Lines<'a> {
    s: &'a BsplineSurface,
    o: &'a Surface,
    line: usize,
    /// The range of the lines' parameter.
    w: [f64; 2],
    /// The grid across the lines.
    ts: Vec<f64>,
    /// `+1` when the signed distance to `o` grows along the lines, else `-1`.
    sign: f64,
}

impl<'a> Lines<'a> {
    /// The lines along `line` when each crosses `o` at a clear angle
    /// everywhere, all in one sense.
    fn new(s: &'a BsplineSurface, o: &'a Surface, line: usize) -> Option<Lines<'a>> {
        if s.periodic()[line] {
            return None;
        }
        let ws = grid(s, line, PER_LINE);
        let ts = grid(s, 1 - line, PER_SPAN);
        if ws.len() * ts.len() > MAX_GRID {
            return None;
        }
        let sine = |w: f64, t: f64| {
            let uv = at(line, w, t);
            let d = s.d1(uv)[line];
            let n = o.normal(o.project(s.eval(uv)));
            let l = d.length();
            (l > tol::LINEAR).then(|| n.dot(d) / l)
        };
        let sign = sine(ws[0], ts[0])?.signum();
        let mut before: Vec<f64> = Vec::new();
        for &t in &ts {
            let mut row = Vec::with_capacity(ws.len());
            for (i, &w) in ws.iter().enumerate() {
                let c = sine(w, t)? * sign;
                let change = |other: f64| (c - other).abs() > MAX_CHANGE * c.min(other);
                // Not a number fails the comparison too.
                if !(c >= MIN_SINE)
                    || (i > 0 && change(row[i - 1]))
                    || (!before.is_empty() && change(before[i]))
                {
                    return None;
                }
                row.push(c);
            }
            before = row;
        }
        Some(Lines {
            s,
            o,
            line,
            w: [ws[0], ws[ws.len() - 1]],
            ts,
            sign,
        })
    }

    fn point(&self, w: f64, t: f64) -> DVec3 {
        self.s.eval(at(self.line, w, t))
    }

    /// The signed distance to `o`, growing with `w`.
    fn f(&self, w: f64, t: f64) -> f64 {
        self.sign * signed_distance(self.o, self.point(w, t))
    }

    /// Whether the line at `t` reaches `o`.
    fn meets(&self, t: f64) -> bool {
        self.f(self.w[0], t) <= 0.0 && self.f(self.w[1], t) >= 0.0
    }

    /// The point where the line at `t` (which meets `o`) crosses it: secant
    /// steps kept inside the bracket, halved when they converge slowly.
    fn cross(&self, t: f64) -> Option<DVec3> {
        let [mut a, mut b] = self.w;
        let (mut fa, mut fb) = (self.f(a, t), self.f(b, t));
        for k in 0..100 {
            let m = if k % 3 == 2 || fb - fa <= 0.0 {
                0.5 * (a + b)
            } else {
                (a - fa * (b - a) / (fb - fa)).clamp(a, b)
            };
            let fm = self.f(m, t);
            if fm.abs() <= 1e-6 * tol::LINEAR || m <= a || m >= b {
                let p = self.point(m, t);
                return (fm.abs() <= 1e-3 * tol::LINEAR).then_some(p);
            }
            if fm < 0.0 {
                (a, fa) = (m, fm);
            } else {
                (b, fb) = (m, fm);
            }
        }
        None
    }

    /// The ends of the lines cross `o` only where the grid shows it: no end
    /// comes near `o` between two grid points without a change of side.
    fn ends_clear(&self) -> bool {
        self.w.iter().all(|&w| {
            let fs: Vec<f64> = self.ts.iter().map(|&t| self.f(w, t)).collect();
            (1..fs.len().saturating_sub(1)).all(|i| {
                let (l, m, r) = (fs[i - 1], fs[i], fs[i + 1]);
                let turns = m.abs() <= l.abs() && m.abs() <= r.abs();
                if !turns || (l < 0.0) != (m < 0.0) || (r < 0.0) != (m < 0.0) {
                    return true;
                }
                if m.abs() > (l - m).abs().max((r - m).abs()) {
                    return true;
                }
                let s = m.signum();
                let least = golden_min(|t| s * self.f(w, t), self.ts[i - 1], self.ts[i + 1], 60);
                least.1 > 10.0 * tol::LINEAR
            })
        })
    }

    /// Which way the line at `t` misses `o`: `1` when it starts past it,
    /// `-1` when it ends before it, `0` when it meets it.
    fn misses(&self, t: f64) -> i8 {
        i8::from(self.f(self.w[0], t) > 0.0) - i8::from(self.f(self.w[1], t) < 0.0)
    }

    /// The grid across the lines, and between its places those where the
    /// curve is in the `region` though it is not at either neighbour: all
    /// of it between two of them (a narrow strip crossed far from square,
    /// its lines short), or passing through a region narrower than they are
    /// apart (a small tool in a large face).
    fn places(&self, region: &Aabb, margin: f64) -> Option<Vec<f64>> {
        let mut ts = vec![self.ts[0]];
        for w in self.ts.windows(2) {
            // From one side of `o` to the other: some line between meets it
            // in its middle.
            if self.misses(w[0]) * self.misses(w[1]) < 0 {
                let middle = 0.5 * (self.w[0] + self.w[1]);
                let before = self.f(middle, w[0]) < 0.0;
                ts.push(last_where(w[0], w[1], |t| {
                    (self.f(middle, t) < 0.0) == before
                }));
            }
            ts.push(w[1]);
        }
        let mut out = vec![ts[0]];
        for w in ts.windows(2) {
            out.extend(self.passing(w[0], w[1], region, margin)?);
            out.push(w[1]);
        }
        Some(out)
    }

    /// Where the curve is in the region between `a` and `b`, when it is not
    /// at either of them.
    fn passing(&self, a: f64, b: f64, region: &Aabb, margin: f64) -> Option<Option<f64>> {
        let meets = |t: f64| self.meets(t);
        let (a, b) = match (meets(a), meets(b)) {
            (true, true) => (a, b),
            (true, false) => (a, last_where(a, b, meets)),
            (false, true) => (last_where(b, a, meets), b),
            (false, false) => return Some(None),
        };
        let away = |p: DVec3| region.distance(p);
        let (p, q) = (self.cross(a)?, self.cross(b)?);
        let inside = |p: DVec3| region.contains(p, margin);
        if inside(p) || inside(q) || away(p).min(away(q)) > 2.0 * p.distance(q) {
            return Some(None);
        }
        let at = |t: f64| self.cross(t).map_or(f64::INFINITY, away);
        let (t, _) = golden_min(at, a, b, 40);
        Some(self.cross(t).is_some_and(inside).then_some(t))
    }

    /// The curves over the intervals where the lines meet `o` in `region`.
    fn curves(&self, march: [&Surface; 2], region: &Aabb) -> Option<Vec<MarchedCurve>> {
        if !self.ends_clear() {
            return None;
        }
        let diag = region.diagonal().max(tol::LINEAR);
        let margin = 1e-3 * diag.max(1.0);
        // The point at `t`, when the curve is there and in the region.
        let on = |t: f64| -> Option<Option<DVec3>> {
            if !self.meets(t) {
                return Some(None);
            }
            let p = self.cross(t)?;
            Some(region.contains(p, margin).then_some(p))
        };
        let ts = self.places(region, margin)?;
        let at_grid: Vec<Option<DVec3>> = ts.iter().map(|&t| on(t)).collect::<Option<_>>()?;
        // The last place of the curve between `i` (on it) and `j` (off it).
        let limit = |i: usize, j: usize| -> Option<(f64, DVec3)> {
            let (mut lo, mut hi) = (ts[i], ts[j]);
            let mut p = at_grid[i]?;
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                match on(m)? {
                    Some(q) => (lo, p) = (m, q),
                    None => hi = m,
                }
            }
            Some((lo, p))
        };
        let n = ts.len();
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            if at_grid[i].is_none() {
                i += 1;
                continue;
            }
            let first = i;
            while i + 1 < n && at_grid[i + 1].is_some() {
                i += 1;
            }
            let last = i;
            i += 1;
            let mut run: Vec<(f64, DVec3)> = Vec::new();
            if first > 0 {
                run.push(limit(first, first - 1)?);
            }
            // One grid point per knot span: the curve is refined from them.
            run.extend(
                (first..=last)
                    .filter(|k| k % PER_SPAN == 0 || *k == first || *k == last)
                    .filter_map(|k| Some((ts[k], at_grid[k]?))),
            );
            if last + 1 < n {
                run.push(limit(last, last + 1)?);
            }
            let mut pts = vec![run[0].1];
            for w in run.windows(2) {
                self.fill(w[0], w[1], diag / 16.0, 0, &mut pts)?;
            }
            // A joint within the tolerance of its neighbour adds nothing.
            let end = pts[pts.len() - 1];
            pts.dedup_by(|b, a| b.distance(*a) <= tol::LINEAR);
            if let Some(p) = pts.last_mut() {
                *p = end;
            }
            if pts.len() < 2 {
                continue;
            }
            let round = self.s.periodic()[1 - self.line] && first == 0 && last == n - 1;
            let kind = if round { End::Closed } else { End::Region };
            if round {
                let start = pts[0];
                if let Some(p) = pts.last_mut() {
                    *p = start;
                }
            }
            let [a, b] = march;
            if tangent_at(a, b, pts[0])?.dot(pts[1] - pts[0]) < 0.0 {
                pts.reverse();
            }
            out.push(MarchedCurve::from_points(a, b, pts, kind, kind));
        }
        Some(out)
    }

    /// Skeleton points after `a` up to `b`, bisected until each chord turns
    /// little (its sagitta) and is at most `max_len` long.
    fn fill(
        &self,
        a: (f64, DVec3),
        b: (f64, DVec3),
        max_len: f64,
        depth: u32,
        out: &mut Vec<DVec3>,
    ) -> Option<()> {
        let chord = b.1 - a.1;
        let len = chord.length();
        if len <= tol::LINEAR || depth >= MAX_DEPTH {
            out.push(b.1);
            return (depth < MAX_DEPTH).then_some(());
        }
        let t = 0.5 * (a.0 + b.0);
        let m = (t, self.cross(t)?);
        let off = (m.1 - a.1).reject_from(chord).length();
        // A sagitta of len·turn/8 for a chord turning by `turn`.
        if off <= 0.125 * MAX_TURN * len + 0.01 * tol::LINEAR && len <= max_len {
            out.push(b.1);
            return Some(());
        }
        self.fill(a, m, max_len, depth + 1, out)?;
        self.fill(m, b, max_len, depth + 1, out)
    }
}

/// The last place from `a` (where `holds`) towards `b` (where it does not)
/// where it still holds.
fn last_where(a: f64, b: f64, holds: impl Fn(f64) -> bool) -> f64 {
    let (mut on, mut off) = (a, b);
    for _ in 0..60 {
        let m = 0.5 * (on + off);
        if holds(m) {
            on = m;
        } else {
            off = m;
        }
    }
    on
}

/// The surface parameters of the place `w` along the lines of direction
/// `line` and `t` across them.
fn at(line: usize, w: f64, t: f64) -> DVec2 {
    if line == 0 {
        DVec2::new(w, t)
    } else {
        DVec2::new(t, w)
    }
}

#[cfg(test)]
#[path = "ssi_graph_tests.rs"]
mod tests;
