// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rims of the holes of a mesh, as closed rings of its points
//! (docs/design/voxel-grid.md, *From a mesh*).

use crate::triangle_tree::area_normal;
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

/// The points of a rim, in the direction its cap goes round.
pub(super) type Rim = Vec<u32>;

/// Two rims are the sides of one ring-shaped gap when the points of the
/// smaller are, in the mean, nearer to the other than this share of its width.
const BESIDE: f64 = 0.25;
/// Points of a rim looked at for that.
const LOOKED_AT: usize = 48;

/// The open edges, as a cap uses them: the other way round than the
/// triangle beside them, with the direction that triangle faces.
type Edges = BTreeMap<u32, Vec<(u32, DVec3)>>;

fn open_edges(points: &[DVec3], triangles: &[[u32; 3]]) -> Edges {
    let sides = |t: &[u32; 3]| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    // How often an edge is used along its key, less how often against it.
    let mut uses: HashMap<(u32, u32), i32> = HashMap::with_capacity(triangles.len() * 2);
    for (a, b) in triangles.iter().flat_map(sides) {
        *uses.entry(key(a, b)).or_insert(0) += if a < b { 1 } else { -1 };
    }
    uses.retain(|_, n| *n != 0);
    let mut out = Edges::new();
    for t in triangles {
        for (a, b) in sides(t) {
            let Some(left) = uses.get_mut(&key(a, b)) else {
                continue;
            };
            let along = if a < b { 1 } else { -1 };
            if left.signum() == along {
                *left -= along;
                let facing = area_normal(&t.map(|i| points[i as usize])).normalize_or_zero();
                out.entry(b).or_default().push((a, facing));
            }
        }
    }
    out
}

/// All rims. The open edges of any triangles that share corners form closed
/// rings. Where more than one goes on from a point, the way back is taken:
/// so a tear between two shared points is a ring of its own, not a part of
/// a rim across the whole mesh. A ring that touches itself is cut there.
pub(super) fn rims(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    stopped: &(dyn Fn() -> bool + Sync),
) -> Vec<Rim> {
    let mut next = open_edges(points, triangles);
    let mut facing: HashMap<(u32, u32), DVec3> = HashMap::new();
    for (from, list) in &next {
        facing.extend(list.iter().map(|(to, n)| ((*from, *to), *n)));
    }
    let at = |i: u32| points[i as usize];
    let mut found = Vec::new();
    let starts: Vec<u32> = next.keys().copied().collect();
    let mut place: HashMap<u32, usize> = HashMap::new();
    for start in starts {
        let mut path = vec![start];
        place.insert(start, 0);
        loop {
            let here = path[path.len() - 1];
            let came = path.len().checked_sub(2).map(|k| at(here) - at(path[k]));
            let Some(list) = next.get_mut(&here).filter(|l| !l.is_empty()) else {
                break;
            };
            let along = |to: u32| {
                let came = came.unwrap_or(DVec3::ZERO).normalize_or_zero();
                came.dot((at(to) - at(here)).normalize_or_zero())
            };
            let best = (0..list.len())
                .min_by(|&a, &b| {
                    let (a, b) = (list[a].0, list[b].0);
                    along(a).total_cmp(&along(b)).then(a.cmp(&b))
                })
                .unwrap_or(0);
            let (to, _) = list.swap_remove(best);
            if let Some(&first) = place.get(&to) {
                // Round once: this ring is done, the way goes on from here.
                let rim = path.split_off(first);
                for v in &rim {
                    place.remove(v);
                }
                if rim.len() > 2 {
                    found.push(rim);
                }
            }
            place.insert(to, path.len());
            path.push(to);
        }
        place.clear();
    }
    join(points, &facing, found, stopped)
}

/// What is asked often of a rim.
struct Side {
    rim: Rim,
    lo: DVec3,
    hi: DVec3,
    /// The width of a circle as long.
    width: f64,
}

/// Makes one rim of two that run along each other: a tear all the way round,
/// or a ring the scanner did not see. Each capped by itself would cut the
/// part in two there.
fn join(
    points: &[DVec3],
    facing: &HashMap<(u32, u32), DVec3>,
    rims: Vec<Rim>,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Vec<Rim> {
    let at = |i: u32| points[i as usize];
    let mut sides: Vec<Side> = rims
        .into_iter()
        .map(|rim| {
            let first = at(rim[0]);
            let (lo, hi) = rim.iter().fold((first, first), |(lo, hi), i| {
                (lo.min(at(*i)), hi.max(at(*i)))
            });
            let n = rim.len();
            let long: f64 = (0..n)
                .map(|k| at(rim[k]).distance(at(rim[(k + 1) % n])))
                .sum();
            Side {
                rim,
                lo,
                hi,
                width: long / PI,
            }
        })
        .collect();
    // The larger one first: a rim looks for its other side among those.
    sides.sort_by(|a, b| b.width.total_cmp(&a.width));
    let mut out: Vec<Rim> = Vec::new();
    let mut taken = vec![false; sides.len()];
    for k in 0..sides.len() {
        if stopped() {
            break;
        }
        if taken[k] {
            continue;
        }
        let near = |other: &Side| BESIDE * other.width;
        let beside = (k + 1..sides.len()).find_map(|m| {
            let other = &sides[m];
            let room = DVec3::splat(4.0 * near(other));
            let within = other.lo.cmpge(sides[k].lo - room).all()
                && other.hi.cmple(sides[k].hi + room).all();
            if taken[m] || other.rim.len() < 4 || !within {
                return None;
            }
            bridge(points, facing, &other.rim, &sides[k].rim, near(other)).map(|r| (m, r))
        });
        match beside {
            Some((m, rim)) => {
                taken[m] = true;
                out.push(rim);
            }
            None => out.push(sides[k].rim.clone()),
        }
    }
    out
}

/// `a` and `b` as one rim, over the shortest way between them and back, if
/// they lie beside each other within `near` and the gap goes on from the
/// surface at `a` rather than back over it.
fn bridge(
    points: &[DVec3],
    facing: &HashMap<(u32, u32), DVec3>,
    a: &[u32],
    b: &[u32],
    near: f64,
) -> Option<Rim> {
    let at = |i: u32| points[i as usize];
    let step = a.len().div_ceil(LOOKED_AT);
    let (mut far, mut on, mut count) = (0.0, 0.0, 0.0);
    let mut best = (f64::INFINITY, 0, 0);
    for k in (0..a.len()).step_by(step) {
        let (u, v) = (a[k], a[(k + 1) % a.len()]);
        let (m, d) = b
            .iter()
            .map(|i| at(*i).distance(at(u)))
            .enumerate()
            .min_by(|x, y| x.1.total_cmp(&y.1))?;
        if d < best.0 {
            best = (d, k, m);
        }
        let over = (at(v) - at(u)).cross(at(b[m]) - at(u)).normalize_or_zero();
        on += over.dot(facing.get(&(u, v)).copied().unwrap_or(DVec3::ZERO));
        far += d;
        count += 1.0;
    }
    if far / count > near || on / count < -0.5 {
        return None;
    }
    let (_, k, m) = best;
    let round = |r: &[u32], from: usize| {
        let mut out: Vec<u32> = (0..=r.len()).map(|n| r[(from + n) % r.len()]).collect();
        out.shrink_to_fit();
        out
    };
    let mut rim = round(a, k);
    rim.extend(round(b, m));
    Some(rim)
}
