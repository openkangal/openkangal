// SPDX-License-Identifier: AGPL-3.0-or-later
//! The caps of the holes of a mesh (docs/design/voxel-grid.md, *From a
//! mesh*).

use super::rims::{rims, Rim};
use crate::triangle_tree::{area_normal, Triangle};
use glam::DVec3;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

/// A hole: its cap, and how wide a round hole of the same area is. A long
/// tear is a small hole.
#[derive(Clone, Debug)]
pub(super) struct Hole {
    pub cap: Vec<Triangle>,
    pub size: f64,
}

impl Hole {
    fn new(points: &[DVec3], rim: &[u32]) -> Hole {
        let cap = cap(points, rim);
        let area: f64 = cap.iter().map(|t| area_normal(t).length()).sum();
        Hole {
            cap,
            size: (4.0 * area / PI).sqrt(),
        }
    }
}

/// The holes, the largest first; not all of them once `stopped`.
pub(super) fn holes(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Vec<Hole> {
    let rims = rims(points, triangles, stopped);
    let mut found: Vec<Hole> = rims
        .iter()
        .take_while(|_| !stopped())
        .map(|r: &Rim| Hole::new(points, r))
        .collect();
    // Found in the order of their points: the same for every run.
    found.sort_by(|a, b| b.size.total_cmp(&a.size));
    found
}

/// The triangles over a rim: the corner whose two neighbours are nearest to
/// each other is cut off, again and again. A tear, whose two sides run along each other, is so closed across,
/// and a flat opening gets a lid. The winding number is
/// right however the rim runs; where parts of caps cover each other they
/// cancel out, which [`super`] finds and leaves out.
fn cap(points: &[DVec3], rim: &[u32]) -> Vec<Triangle> {
    let n = rim.len();
    let at = |k: usize| points[rim[k] as usize];
    let mut before: Vec<usize> = (0..n).map(|k| (k + n - 1) % n).collect();
    let mut after: Vec<usize> = (0..n).map(|k| (k + 1) % n).collect();
    // The gap a corner leaves, as bits that sort like the number.
    let gap = |a: usize, b: usize| at(a).distance_squared(at(b)).to_bits();
    let mut next: BinaryHeap<Reverse<(u64, usize)>> = (0..n)
        .map(|k| Reverse((gap(before[k], after[k]), k)))
        .collect();
    let mut gone = vec![false; n];
    let mut out = Vec::with_capacity(n);
    while let Some(Reverse((size, k))) = next.pop() {
        let (a, b) = (before[k], after[k]);
        // An old entry: the neighbours have changed since.
        if gone[k] || size != gap(a, b) {
            continue;
        }
        out.push([at(a), at(k), at(b)]);
        if out.len() + 2 >= n {
            break;
        }
        gone[k] = true;
        after[a] = b;
        before[b] = a;
        next.push(Reverse((gap(before[a], b), a)));
        next.push(Reverse((gap(a, after[b]), b)));
    }
    out
}

/// The side to [`cut`] `caps` to: `least`, or more where that would make over
/// `most` pieces. Long thin triangles count by their length, not their area.
pub(super) fn side(caps: &[Triangle], least: f64, most: f64) -> f64 {
    let sides: Vec<[f64; 2]> = (caps.iter())
        .map(|t| {
            let of = [0, 1, 2].map(|k| t[k].distance(t[(k + 1) % 3]));
            let short = of[0].min(of[1]).min(of[2]);
            [short, of[0].max(of[1]).max(of[2])]
        })
        .collect();
    let longest = sides.iter().fold(0.0, |m: f64, s| m.max(s[1]));
    let mut side = least;
    // At the longest side every triangle stays whole.
    while side < longest {
        let rows = |v: f64| (v / side).ceil().max(1.0);
        let pieces: f64 = sides.iter().map(|s| 2.0 * rows(s[0]) * rows(s[1])).sum();
        if pieces <= most {
            break;
        }
        side *= 1.25;
    }
    side
}

/// `t` in pieces with no side over about `most`: rows along its shortest side
/// first, as a cap has long and thin triangles, and halving their sides
/// makes ten times as many.
pub(super) fn cut(t: Triangle, most: f64, out: &mut Vec<Triangle>) {
    let side = |k: usize| t[k].distance_squared(t[(k + 1) % 3]);
    let k = (0..3)
        .min_by(|a, b| side(*a).total_cmp(&side(*b)))
        .unwrap_or(0);
    let (a, b, tip) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
    let long = a.distance(tip).max(b.distance(tip));
    let rings = (long / most).ceil().max(1.0) as usize;
    let at = |p: DVec3, k: usize| tip + (p - tip) * (k as f64 / rings as f64);
    for k in 1..=rings {
        let (oa, ob, ia, ib) = (at(a, k), at(b, k), at(a, k - 1), at(b, k - 1));
        let across = (oa.distance(ob) / most).ceil().max(1.0) as usize;
        let on = |p: DVec3, q: DVec3, n: usize| p + (q - p) * (n as f64 / across as f64);
        for n in 0..across {
            let (o1, o2) = (on(oa, ob, n), on(oa, ob, n + 1));
            let (i1, i2) = (on(ia, ib, n), on(ia, ib, n + 1));
            out.push([o1, o2, i1]);
            if k > 1 {
                out.push([o2, i2, i1]);
            }
        }
    }
}
