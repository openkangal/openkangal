// SPDX-License-Identifier: AGPL-3.0-or-later
//! Outlines as polygons and as convex pieces, and where two convex pieces
//! would lie on each other.

use super::hull::hull;
use glam::DVec2;
use kangal_kernel::profile::{area, contains, triangulate, Loop, LoopKind, Region, Seg};
use std::f64::consts::{PI, TAU};

/// How far a polygon may lie off a curved edge, of the size of the part.
const SAG: f64 = 3e-3;
/// And at least, mm.
const FINE: f64 = 0.02;
/// Corners of the polygon that stands for a circle around a corner.
const ROUND: usize = 12;
/// What rounding does not see, mm².
const FLAT: f64 = 1e-9;
/// This share of a part may be missing in its pieces.
const MISSING: f64 = 1e-3;

/// A flat part as it is laid.
#[derive(Clone, Debug)]
pub struct Shape {
    /// Counter-clockwise, within `sag` of the true outline.
    pub outer: Vec<DVec2>,
    /// Clockwise.
    pub holes: Vec<Vec<DVec2>>,
    /// How far the true outline may stand out of the polygon, mm; 0 when all
    /// of its edges are straight.
    pub sag: f64,
    /// The same into the holes. It counts only when parts may lie in them: a
    /// round hole in a plate must not cost the plate its exact fit.
    pub hole_sag: f64,
    /// Of the material, exact.
    pub area: f64,
}

impl Shape {
    pub fn of(region: &Region) -> Shape {
        let rough = region.outer.outline();
        let [lo, hi] = extent(&rough);
        let sag = (SAG * (hi - lo).max_element()).max(FINE);
        let straight =
            |l: &Loop| l.kind == LoopKind::Chain && l.segs.iter().all(|s| *s == Seg::Line);
        // The chords of a circle lie inside it: all of that room is free.
        let is_free = |l: &Loop| straight(l) || matches!(l.kind, LoopKind::Circle { .. });
        let off = |exact: bool| if exact { 0.0 } else { sag };
        let ring = |l: &Loop, sign: f64| {
            let mut out = polygon(l, sag);
            if area(&out) * sign < 0.0 {
                out.reverse();
            }
            out
        };
        Shape {
            outer: ring(&region.outer, 1.0),
            holes: region.holes.iter().map(|h| ring(h, -1.0)).collect(),
            sag: off(straight(&region.outer)),
            hole_sag: off(region.holes.iter().all(is_free)),
            area: region.outer.exact_area().abs()
                - region
                    .holes
                    .iter()
                    .map(|h| h.exact_area().abs())
                    .sum::<f64>(),
        }
    }

    /// Turned about the origin.
    pub fn turned(&self, angle: f64) -> Shape {
        // Quarter turns are exact, so that straight sides stay level.
        let quarters = angle / (0.5 * PI);
        let way = match (quarters - quarters.round()).abs() < 1e-12 {
            true => match (quarters.round() as i64).rem_euclid(4) {
                0 => DVec2::X,
                1 => DVec2::Y,
                2 => -DVec2::X,
                _ => -DVec2::Y,
            },
            false => DVec2::from_angle(angle),
        };
        let ring = |r: &Vec<DVec2>| r.iter().map(|p| way.rotate(*p)).collect();
        Shape {
            outer: ring(&self.outer),
            holes: self.holes.iter().map(ring).collect(),
            ..*self
        }
    }

    pub fn extent(&self) -> [DVec2; 2] {
        extent(&self.outer)
    }

    /// Convex pieces that make up the part; `open`: the holes at least this
    /// large (mm²) stay open, the others count as material.
    pub fn pieces(&self, open: f64) -> Vec<Vec<DVec2>> {
        let free = self.holes.iter().filter(|h| area(h).abs() >= open);
        let free: Vec<Vec<DVec2>> = free.cloned().collect();
        let (points, triangles) = triangulate(&self.outer, &free);
        let pieces = convex(&points, triangles);
        let sum = |rings: &[Vec<DVec2>]| rings.iter().map(|r| area(r).abs()).sum::<f64>();
        let whole = area(&self.outer).abs() - sum(&free);
        // Where a piece is missing another part would be laid on this one: a
        // ring that cannot be divided takes the room of its hull.
        if sum(&pieces) < (1.0 - MISSING) * whole {
            return vec![hull(self.outer.clone())];
        }
        pieces
    }
}

pub fn extent(ring: &[DVec2]) -> [DVec2; 2] {
    let start = [DVec2::INFINITY, DVec2::NEG_INFINITY];
    ring.iter()
        .fold(start, |[lo, hi], p| [lo.min(*p), hi.max(*p)])
}

/// A ring as corners, its curved edges by chords within `sag`.
fn polygon(ring: &Loop, sag: f64) -> Vec<DVec2> {
    let steps = |radius: f64, sweep: f64| {
        let one = 2.0 * (1.0 - (sag / radius).min(1.0)).acos();
        (sweep.abs() / one.max(1e-3)).ceil().max(1.0) as usize
    };
    if let LoopKind::Circle { center, radius } = ring.kind {
        let n = steps(radius, TAU).max(6);
        let at = |k: usize| center + DVec2::from_angle(TAU * k as f64 / n as f64) * radius;
        return (0..n).map(at).collect();
    }
    let n = ring.points.len();
    let mut out: Vec<DVec2> = Vec::new();
    for (i, seg) in ring.segs.iter().enumerate() {
        let (a, b) = (ring.points[i], ring.points[(i + 1) % n]);
        out.push(a);
        match seg {
            Seg::Line => {}
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let sweep = match ccw {
                    true => kangal_kernel::profile::arc_sweep(*center, a, b),
                    false => -kangal_kernel::profile::arc_sweep(*center, b, a),
                };
                let from = (a - *center).to_angle();
                let k = steps(*radius, sweep);
                for i in 1..k {
                    let turn = from + sweep * i as f64 / k as f64;
                    out.push(*center + DVec2::from_angle(turn) * *radius);
                }
            }
            Seg::Spline { .. } => {
                // Fine points of the curve, thinned out.
                let fine = seg.samples(a, b);
                let mut kept = a;
                let mut since: Vec<DVec2> = Vec::new();
                for p in fine {
                    let off = |q: &DVec2| off_line(*q, kept, p);
                    if since.iter().any(|q| off(q) > 0.5 * sag) {
                        kept = since[since.len() - 1];
                        out.push(kept);
                        since.clear();
                    }
                    since.push(p);
                }
            }
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    while out.len() > 1 && out[0].distance(out[out.len() - 1]) < 1e-9 {
        out.pop();
    }
    out
}

/// The distance of `p` from the piece `a`-`b`.
fn off_line(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = (p - a).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
    p.distance(a + d * t.clamp(0.0, 1.0))
}

/// Triangles joined to convex pieces across the edges they share, as long as
/// they stay convex (Hertel and Mehlhorn).
fn convex(points: &[DVec2], triangles: Vec<[usize; 3]>) -> Vec<Vec<DVec2>> {
    let size = |t: &[usize]| {
        let ring: Vec<DVec2> = t.iter().map(|i| points[*i]).collect();
        area(&ring)
    };
    let mut all: Vec<Vec<usize>> = (triangles.iter())
        .filter(|t| size(&t[..]) > FLAT)
        .map(|t| t.to_vec())
        .collect();
    let mut i = 0;
    while i < all.len() {
        let met = (i + 1..all.len()).find_map(|j| Some((j, merged(points, &all[i], &all[j])?)));
        match met {
            Some((j, whole)) => {
                all.swap_remove(j);
                all[i] = whole;
            }
            None => i += 1,
        }
    }
    // A side with many points on it, such as that of a flattened ply, bends to
    // and fro by rounding. The sums below take the sides by their directions and
    // would come out of order: they get the corners alone.
    let ring = |r: Vec<usize>| hull(r.into_iter().map(|i| points[i]).collect());
    let rings = all.into_iter().map(ring);
    rings.filter(|r| r.len() > 2).collect()
}

/// `a` and `b` as one ring across an edge both have, when it is convex.
fn merged(points: &[DVec2], a: &[usize], b: &[usize]) -> Option<Vec<usize>> {
    let (n, m) = (a.len(), b.len());
    let (i, j) = (0..n).find_map(|i| {
        let j = (0..m).find(|j| b[*j] == a[(i + 1) % n] && b[(j + 1) % m] == a[i])?;
        Some((i, j))
    })?;
    // Round `a` from the end of the edge to its start, then round `b`.
    let mut ring: Vec<usize> = (0..n).map(|k| a[(i + 1 + k) % n]).collect();
    ring.extend((2..m).map(|k| b[(j + k) % m]));
    let count = ring.len();
    let turns_left = |k: usize| {
        let [p, q, r] = [0, 1, 2].map(|s| points[ring[(k + s) % count]]);
        (q - p).perp_dot(r - q) >= -FLAT
    };
    (0..count).all(turns_left).then_some(ring)
}

/// Where the origin of the convex `b` may not be, so that it stays `gap` away
/// from the convex `a`: the inside of the sum of `a`, `b` turned about and a
/// polygon around a circle of `gap`, whose sides lie level and upright.
pub fn kept_free(a: &[DVec2], b: &[DVec2], gap: f64) -> Vec<DVec2> {
    let back: Vec<DVec2> = b.iter().map(|p| -*p).collect();
    let both = sum(a, &back);
    if gap <= 0.0 {
        return both;
    }
    let corner = gap / (PI / ROUND as f64).cos();
    let at = |k: usize| DVec2::from_angle(TAU * (k as f64 + 0.5) / ROUND as f64) * corner;
    let disc: Vec<DVec2> = (0..ROUND).map(at).collect();
    sum(&both, &disc)
}

/// The sum of two convex rings, both counter-clockwise: their edges in the
/// order of their directions.
fn sum(a: &[DVec2], b: &[DVec2]) -> Vec<DVec2> {
    let lowest = |r: &[DVec2]| {
        let below = |i: &usize, j: &usize| {
            let (p, q) = (r[*i], r[*j]);
            p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x))
        };
        (0..r.len()).min_by(below).unwrap_or(0)
    };
    let (n, m) = (a.len(), b.len());
    let (i0, j0) = (lowest(a), lowest(b));
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(n + m);
    while i < n || j < m {
        out.push(a[(i0 + i) % n] + b[(j0 + j) % m]);
        let u = a[(i0 + i + 1) % n] - a[(i0 + i) % n];
        let v = b[(j0 + j + 1) % m] - b[(j0 + j) % m];
        // By their angle from level on, over the half turn first.
        let half = |d: DVec2| d.y < 0.0 || d.y == 0.0 && d.x < 0.0;
        let turn = match (i < n, j < m) {
            (true, false) => 1.0,
            (false, _) => -1.0,
            _ if half(u) != half(v) => {
                if half(v) {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => u.perp_dot(v),
        };
        if turn >= 0.0 {
            i += 1;
        }
        if turn <= 0.0 {
            j += 1;
        }
    }
    out
}

/// The least distance of two shapes; 0 when they lie on each other.
pub fn apart(a: &Shape, b: &Shape) -> f64 {
    let rings = |s: &Shape| -> Vec<Vec<DVec2>> {
        std::iter::once(s.outer.clone())
            .chain(s.holes.iter().cloned())
            .collect()
    };
    let sides = |r: &[DVec2]| -> Vec<[DVec2; 2]> {
        let next = r.iter().cycle().skip(1);
        r.iter().zip(next).map(|(p, q)| [*p, *q]).collect()
    };
    let inside =
        |s: &Shape, p: DVec2| contains(&s.outer, p) && !s.holes.iter().any(|h| contains(h, p));
    let (ra, rb) = (rings(a), rings(b));
    let mut least = f64::INFINITY;
    for [p, q] in ra.iter().flat_map(|r| sides(r)) {
        for [c, d] in rb.iter().flat_map(|r| sides(r)) {
            let side = |o: DVec2, s: DVec2, t: DVec2| (s - o).perp_dot(t - o);
            if side(c, d, p) * side(c, d, q) < -FLAT && side(p, q, c) * side(p, q, d) < -FLAT {
                return 0.0;
            }
            for off in [
                off_line(p, c, d),
                off_line(q, c, d),
                off_line(c, p, q),
                off_line(d, p, q),
            ] {
                least = least.min(off);
            }
        }
    }
    // Two that are the same or lie in each other cross nowhere: the middles
    // of their pieces say so.
    let middle = |s: &Shape| -> Vec<DVec2> {
        let one = |r: &Vec<DVec2>| r.iter().copied().sum::<DVec2>() / r.len() as f64;
        s.pieces(0.0).iter().map(one).collect()
    };
    if middle(a).iter().any(|p| inside(b, *p)) || middle(b).iter().any(|p| inside(a, *p)) {
        return 0.0;
    }
    least
}
