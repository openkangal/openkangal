// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that end on another wall: the points of their rims follow the middle
//! of that one. The way between both goes through the material.

use crate::Midsurface;
use glam::DVec3;
use kangal_geom::bvh::Bvh;
use kangal_geom::solid_distance::SolidDistance;
use std::collections::{BTreeMap, BTreeSet};

/// A wall within so many times the thickness of both is near.
const REACH: f64 = 1.5;
/// The same for a rim that does not run up to the other wall but lies beside it.
const BESIDE: f64 = 0.6;
/// Triangles that turn less than this (cosine) from the wall of the point go
/// on with it and are no other wall (20 degrees).
const OTHER: f64 = 0.94;

/// The shares of the corners at the point of a triangle nearest to `p`.
pub fn nearest(p: DVec3, [a, b, c]: [DVec3; 3]) -> [f64; 3] {
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    let by = n.length_squared();
    let ap = p - a;
    let v = ap.cross(ac).dot(n) / by;
    let w = ab.cross(ap).dot(n) / by;
    if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
        return [1.0 - v - w, v, w];
    }
    let side = |from: DVec3, to: DVec3| {
        let across = to - from;
        ((p - from).dot(across) / across.length_squared()).clamp(0.0, 1.0)
    };
    let (s, t, u) = (side(a, b), side(b, c), side(c, a));
    let all = [[1.0 - s, s, 0.0], [0.0, 1.0 - t, t], [u, 0.0, 1.0 - u]];
    let away = |m: &[f64; 3]| (a * m[0] + b * m[1] + c * m[2]).distance_squared(p);
    let mut best = all[0];
    for m in &all[1..] {
        if away(m) < away(&best) {
            best = *m;
        }
    }
    best
}

pub(crate) fn ties(own: &Midsurface, solid: &SolidDistance) -> Vec<(u32, [(u32, f64); 3])> {
    let corners = |n: usize| own.triangles[n].map(|p| own.points[p as usize]);
    let normal = |n: usize| {
        let [a, b, c] = corners(n);
        (b - a).cross(c - a).normalize_or_zero()
    };
    let boxes: Vec<(DVec3, DVec3)> = (0..own.triangles.len())
        .map(|n| {
            let [a, b, c] = corners(n);
            (a.min(b).min(c), a.max(b).max(c))
        })
        .collect();
    let index = Bvh::new(&boxes);
    let thickest = own.drawn.iter().copied().fold(0.0, f64::max);

    // The rims: sides of one triangle only.
    let mut sides: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (n, t) in own.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            sides.entry((a.min(b), a.max(b))).or_default().push(n);
        }
    }
    let mut rim: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    // Where each wall would go on from the pieces of its rim at a point.
    let mut onward: BTreeMap<u32, Vec<DVec3>> = BTreeMap::new();
    for ((a, b), triangles) in &sides {
        if let [n] = triangles[..] {
            rim.entry(*a).or_default().push(n);
            rim.entry(*b).or_default().push(n);
            let along = own.points[*b as usize] - own.points[*a as usize];
            let middle: DVec3 = corners(n).iter().sum::<DVec3>() / 3.0;
            let out = along.cross(normal(n)).normalize_or_zero();
            let out = out * (own.points[*a as usize] - middle).dot(out).signum();
            onward.entry(*a).or_default().push(out);
            onward.entry(*b).or_default().push(out);
        }
    }

    let mut out = Vec::new();
    let mut tied = BTreeSet::new();
    let mut carries = BTreeSet::new();
    // First the walls that run up to another one, then rims that only have one
    // beside them: of a plate with a wall on it the wall hangs on the plate.
    let turns = [true, false].map(|up_to| rim.iter().map(move |r| (up_to, r)));
    for (up_to, (point, around)) in turns.into_iter().flatten() {
        if tied.contains(point) {
            continue;
        }
        let x = own.points[*point as usize];
        let mine = around.iter().map(|n| own.drawn[*n]).fold(0.0, f64::max);
        let far = DVec3::splat(REACH * (mine + thickest));
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        for n in index.overlapping(x - far, x + far) {
            let t = &own.triangles[n];
            let goes_on = around
                .iter()
                .any(|a| normal(*a).dot(normal(n)).abs() > OTHER);
            if goes_on || t.contains(point) || t.iter().any(|p| tied.contains(p)) {
                continue;
            }
            let c = corners(n);
            let shares = nearest(x, c);
            let foot = c[0] * shares[0] + c[1] * shares[1] + c[2] * shares[2];
            let away = foot.distance(x);
            let runs_up = (onward[point].iter()).any(|o| o.dot(foot - x) >= 0.7 * away);
            let reach = if up_to { REACH } else { BESIDE };
            if up_to && !runs_up {
                continue;
            }
            if away > reach * (mine + own.drawn[n]) || best.is_some_and(|b| b.0 <= away) {
                continue;
            }
            // Through the material, give or take its skin.
            let skin = 1e-3 * mine;
            let inside = [0.0, 0.25, 0.5, 0.75, 1.0]
                .into_iter()
                .all(|s| solid.signed_distance(x.lerp(foot, s)) < skin);
            if inside {
                best = Some((away, n, shares));
            }
        }
        if let Some((_, n, shares)) = best {
            if carries.contains(point) {
                // Another rim hangs on this point already.
                continue;
            }
            let t = own.triangles[n];
            tied.insert(*point);
            carries.extend(t);
            out.push((*point, [0, 1, 2].map(|k| (t[k], shares[k]))));
        }
    }
    out
}
