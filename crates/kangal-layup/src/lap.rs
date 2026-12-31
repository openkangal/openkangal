// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is cut beyond the ply (docs/design/composites.md, "Borders and
//! joints"): a border that is trimmed off after curing, and the overlap or
//! the gap where two pieces of a ply meet. Both are laid off in the flat
//! pattern, along the cloth: beyond the edge of a skin there is nothing to
//! lay them off on.

use crate::area::{Area, Side};
use crate::error::LayupError;
use crate::flat::Pattern;
use crate::skin::{Skin, Spot};
use glam::{DVec2, DVec3};

/// How much is added to the pieces, mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Allowance {
    /// Outside of the edges of the ply.
    pub border: f64,
    /// Of two pieces on each other at a joint, half of it from each; below 0:
    /// the gap between them.
    pub joint: f64,
}

/// A corner goes out no farther than so many times the wider of its two
/// allowances; a sharper one is cut off.
const POINTED: f64 = 3.0;
/// Of an allowance, by how much a corner may come nearer to the ply.
const SLACK: f64 = 1e-6;

/// Which sides of a piece are joints with other pieces, contour by contour:
/// those that do not run along the edge of the whole ply.
pub fn joints(skin: &Skin, whole: &Area, piece: &Area, close: f64) -> Vec<Vec<bool>> {
    let joint = |s: &Side| {
        let long = |w: &&[DVec3]| w[0].distance(w[1]);
        let piece = (s.points.windows(2)).max_by(|a, b| long(a).total_cmp(&long(b)));
        let Some(w) = piece else {
            return false;
        };
        let spot = skin.at(w[0].lerp(w[1], 0.5), None);
        let near = whole.nearest(spot.point, spot.normal);
        near.is_some_and(|n| n.distance > 2.0 * close)
    };
    let own = |l: &crate::area::Loop| l.sides.iter().map(joint).collect();
    piece.loops.iter().map(own).collect()
}

/// A straight piece of an outline with what is added there.
struct Edge {
    from: DVec2,
    to: DVec2,
    /// Away from the ply, unit.
    out: DVec2,
    by: f64,
}

impl Edge {
    fn distance(&self, p: DVec2) -> f64 {
        let d = self.to - self.from;
        let t = (p - self.from).dot(d) / d.length_squared();
        p.distance(self.from + d * t.clamp(0.0, 1.0))
    }
}

/// Where the lines of two edges meet when each is moved out by its own.
fn corner(a: &Edge, b: &Edge) -> Option<DVec2> {
    let det = a.out.perp_dot(b.out);
    if det.abs() < 1e-9 {
        return None;
    }
    let off = |e: &Edge| e.from.dot(e.out) + e.by;
    let (da, db) = (off(a), off(b));
    Some(DVec2::new(da * b.out.y - db * a.out.y, db * a.out.x - da * b.out.x) / det)
}

/// One contour moved out; `None` when nothing is left of it, as of a hole
/// that is narrower than two borders.
fn grown(edges: &[Edge]) -> Option<Vec<DVec2>> {
    // Each place of the new contour with the edges before and after it.
    let mut all: Vec<(DVec2, usize, usize)> = Vec::new();
    let n = edges.len();
    for k in 0..n {
        let before = (k + n - 1) % n;
        let (a, b) = (&edges[before], &edges[k]);
        let ends = [b.from + a.out * a.by, b.from + b.out * b.by];
        let most = POINTED * a.by.abs().max(b.by.abs());
        match corner(a, b).filter(|p| p.distance(b.from) <= most) {
            Some(p) => all.push((p, before, k)),
            None if ends[0].distance(ends[1]) < 1e-9 => all.push((ends[0], before, k)),
            None => all.extend([(ends[0], before, before), (ends[1], k, k)]),
        }
    }
    // Where the contour turns in more tightly than it is moved, the new one
    // crosses itself: what comes too near to the old one is no part of it.
    let far = |p: DVec2| {
        let least = |e: &Edge| e.by.abs() - SLACK.max(SLACK * e.by.abs());
        edges.iter().all(|e| e.distance(p) >= least(e))
    };
    let kept: Vec<bool> = all.iter().map(|c| far(c.0)).collect();
    let mut out = Vec::new();
    let count = all.len();
    for k in (0..count).filter(|k| kept[*k]) {
        out.push(all[k].0);
        let next = (1..=count).map(|s| (k + s) % count).find(|m| kept[*m])?;
        if next != (k + 1) % count {
            // The two edges the loop was cut off between meet in one place.
            let (a, b) = (&edges[all[k].2], &edges[all[next].1]);
            let room = all[k]
                .0
                .distance(all[next].0)
                .max(a.by.abs())
                .max(b.by.abs());
            let near = |p: &DVec2| all[k].0.distance(*p).max(all[next].0.distance(*p)) <= room;
            out.extend(corner(a, b).filter(|p| near(p) && far(*p)));
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    let out = untangled(out);
    let twice = |r: &[DVec2]| -> f64 {
        let next = r.iter().cycle().skip(1);
        r.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum()
    };
    let old: Vec<DVec2> = edges.iter().map(|e| e.from).collect();
    (out.len() > 2 && twice(&out) * twice(&old) > 0.0).then_some(out)
}

/// Where two pieces cross each other inside of both.
fn crossing([a, b]: [DVec2; 2], [c, d]: [DVec2; 2]) -> Option<DVec2> {
    let (u, v) = (b - a, d - c);
    let det = u.perp_dot(v);
    if det.abs() < 1e-12 {
        return None;
    }
    let (s, t) = ((c - a).perp_dot(v) / det, (c - a).perp_dot(u) / det);
    let within = |x: f64| x > 1e-9 && x < 1.0 - 1e-9;
    (within(s) && within(t)).then(|| a + u * s)
}

/// A contour without the small loops and the ways there and back that are left
/// where it was cut off.
fn untangled(mut ring: Vec<DVec2>) -> Vec<DVec2> {
    let back = |r: &[DVec2]| {
        let n = r.len();
        (0..n).find(|k| {
            let (a, b) = (r[*k] - r[(k + n - 1) % n], r[(k + 1) % n] - r[*k]);
            a.dot(b) < 0.0 && a.perp_dot(b).abs() < 1e-9 * a.length() * b.length()
        })
    };
    // Each turn takes at least one point out.
    while ring.len() > 3 {
        if let Some(k) = back(&ring) {
            ring.remove(k);
            continue;
        }
        let n = ring.len();
        let side = |k: usize| [ring[k], ring[(k + 1) % n]];
        let pairs = (0..n).flat_map(|i| (i + 2..n).map(move |j| (i, j)));
        let mut met = pairs.filter_map(|(i, j)| Some((i, j, crossing(side(i), side(j))?)));
        let Some((i, j, at)) = met.next() else {
            break;
        };
        // The part with fewer points is the loop.
        if j - i <= n - (j - i) {
            ring.splice(i + 1..=j, [at]);
        } else {
            ring.truncate(j + 1);
            ring.drain(..=i);
            ring.push(at);
        }
    }
    ring
}

impl Pattern {
    /// The pattern as it is cut, with a border along the edges of the ply and
    /// half of the overlap or gap along its joints ([`joints`]).
    pub fn with(&self, joints: &[Vec<bool>], by: &Allowance) -> Result<Pattern, LayupError> {
        if *by == Allowance::default() {
            return Ok(self.clone());
        }
        let mut loops = Vec::new();
        for (n, l) in self.loops.iter().enumerate() {
            let mut edges = Vec::new();
            for (m, side) in l.iter().enumerate() {
                let joint = joints.get(n).and_then(|j| j.get(m)) == Some(&true);
                let by = if joint { 0.5 * by.joint } else { by.border };
                for w in side.windows(2).filter(|w| w[0].distance(w[1]) > 1e-9) {
                    // The ply lies to the left.
                    let out = -(w[1] - w[0]).normalize().perp();
                    let (from, to) = (w[0], w[1]);
                    edges.push(Edge { from, to, out, by });
                }
            }
            match grown(&edges) {
                Some(mut ring) => {
                    ring.push(ring[0]);
                    loops.push(vec![ring]);
                }
                None if n == 0 => {
                    return Err(LayupError::Value("a gap leaves nothing of a piece"));
                }
                // A hole too narrow for its border is cut after curing.
                None => {}
            }
        }
        Ok(Pattern { loops })
    }
}

/// How many layers of one ply lie on each other at a place of it beyond the
/// first, with pieces that overlap by `overlap`.
pub fn doubled(pieces: &[Area], spot: &Spot, overlap: f64) -> usize {
    if overlap <= 0.0 || pieces.len() < 2 {
        return 0;
    }
    let there = |a: &&Area| {
        let near = a.nearest(spot.point, spot.normal);
        near.is_some_and(|n| n.inside || n.distance <= 0.5 * overlap)
    };
    pieces.iter().filter(there).count().saturating_sub(1)
}

/// Plies as pieces with the whole of each.
pub type Pieces<'a> = &'a [(&'a Area, &'a [Area])];

/// Places where `heap` overlaps or more lie on each other, no two nearer than
/// `overlap`. Looked for along the joints, in the middle and at both rims of
/// the overlap.
pub fn heaps(skin: &Skin, plies: Pieces, overlap: f64, heap: usize, close: f64) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    if overlap <= 0.0 {
        return out;
    }
    let extra = |spot: &Spot| -> usize {
        let own = plies
            .iter()
            .filter(|p| p.0.contains(spot.point, spot.normal));
        own.map(|p| doubled(p.1, spot, overlap)).sum()
    };
    for (whole, pieces) in plies.iter().filter(|p| p.1.len() > 1) {
        for piece in *pieces {
            let joints = joints(skin, whole, piece, close);
            let sides = piece.loops.iter().zip(&joints);
            let sides = sides.flat_map(|(l, j)| l.sides.iter().zip(j));
            for (side, _) in sides.filter(|s| *s.1) {
                for (at, along) in along(side, 0.25 * overlap) {
                    let spot = skin.at(at, None);
                    let across = spot.normal.cross(along);
                    for s in [0.0_f64, 0.49, -0.49] {
                        let there = match s == 0.0 {
                            true => spot,
                            false => skin.walk(spot, across * s.signum(), s.abs() * overlap).0,
                        };
                        let known = |p: &DVec3| p.distance(there.point) < 2.0 * overlap;
                        if !out.iter().any(known) && extra(&there) >= heap {
                            out.push(there.point);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Places on a side no farther apart than `step`, with the way it runs.
fn along(side: &Side, step: f64) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
    side.points.windows(2).flat_map(move |w| {
        let (a, b) = (w[0], w[1]);
        let count = (a.distance(b) / step).ceil().max(1.0) as usize;
        let way = (b - a).normalize_or_zero();
        (0..=count).map(move |k| (a.lerp(b, k as f64 / count as f64), way))
    })
}

#[cfg(test)]
#[path = "lap_tests.rs"]
mod tests;
