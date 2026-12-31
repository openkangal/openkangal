// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shortest way over a mesh between two places on it
//! (docs/design/mesh-fit.md, *Curve*): first along its edges, then pulled
//! straight, coarse steps before fine ones.

use super::Skin;
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// The place of the mesh nearest to a point.
pub type Foot<'a> = &'a dyn Fn(DVec3) -> Option<DVec3>;

/// Points of a way at most.
const MOST: usize = 1024;
/// Rounds of straightening for few points, and for many: those lie right but
/// for what the coarse ones could not show.
const ROUNDS: [usize; 2] = [400, 40];
const FEW: usize = 65;

struct Reached {
    far: f64,
    at: u32,
}

impl PartialEq for Reached {
    fn eq(&self, other: &Reached) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Reached {}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Reached) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Reached {
    /// The nearest is the greatest: a heap gives that one first.
    fn cmp(&self, other: &Reached) -> Ordering {
        (other.far.total_cmp(&self.far)).then(other.at.cmp(&self.at))
    }
}

/// The corner of triangle `t` nearest to `p`.
fn corner(skin: &Skin, t: u32, p: DVec3) -> Option<u32> {
    let own = skin.triangles.get(t as usize)?;
    let away = |i: &u32| skin.points[*i as usize].distance_squared(p);
    own.iter()
        .copied()
        .min_by(|a, b| away(a).total_cmp(&away(b)))
}

/// Along the edges from one point of the mesh to another; `None` when they do
/// not hang together.
fn along_edges(skin: &Skin, from: u32, to: u32) -> Option<Vec<DVec3>> {
    let mut best: HashMap<u32, (f64, u32)> = HashMap::from([(from, (0.0, from))]);
    let mut open = BinaryHeap::from([Reached { far: 0.0, at: from }]);
    while let Some(Reached { far, at }) = open.pop() {
        if at == to {
            let mut way = vec![skin.points[to as usize]];
            let mut k = to;
            while k != from {
                k = best[&k].1;
                way.push(skin.points[k as usize]);
            }
            way.reverse();
            return Some(way);
        }
        if far > best[&at].0 {
            continue;
        }
        for t in skin.at(at) {
            for next in skin.triangles[*t as usize] {
                let own = skin.points[at as usize].distance(skin.points[next as usize]);
                let far = far + own;
                if best.get(&next).is_none_or(|b| far < b.0) {
                    best.insert(next, (far, at));
                    open.push(Reached { far, at: next });
                }
            }
        }
    }
    None
}

/// `count + 1` places at equal lengths along `way`.
fn even(way: &[DVec3], count: usize) -> Vec<DVec3> {
    let mut far = vec![0.0];
    for w in way.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]));
    }
    let whole = far[far.len() - 1];
    let mut k = 0;
    let at = |i: usize| {
        let s = whole * i as f64 / count as f64;
        while k + 2 < way.len() && far[k + 1] < s {
            k += 1;
        }
        let long = far[k + 1] - far[k];
        let part = if long > 0.0 { (s - far[k]) / long } else { 0.0 };
        way[k].lerp(way[k + 1], part.clamp(0.0, 1.0))
    };
    (0..=count).map(at).collect()
}

/// The mean length of an edge of the triangles.
pub fn mean_edge(skin: &Skin) -> f64 {
    let area = skin.areas.iter().sum::<f64>() / skin.areas.len().max(1) as f64;
    (area * 4.0 / 3f64.sqrt()).sqrt()
}

/// The shortest way over the mesh from `from` on triangle `a` to `to` on
/// triangle `b`: points on it about an edge apart, the ends as given. `None`
/// when the mesh does not hang together between them.
pub fn way(
    skin: &Skin,
    [a, b]: [u32; 2],
    [from, to]: [DVec3; 2],
    foot: Foot,
) -> Option<Vec<DVec3>> {
    if from.distance(to) <= 1e-9 * skin.size {
        return None;
    }
    let mut first = vec![from];
    first.extend(along_edges(
        skin,
        corner(skin, a, from)?,
        corner(skin, b, to)?,
    )?);
    first.push(to);
    let long: f64 = first.windows(2).map(|w| w[0].distance(w[1])).sum();
    let steps = (long / mean_edge(skin)).ceil() as usize;
    let count = steps.clamp(8, MOST).next_power_of_two();
    let mut points = even(&first, count);
    let mut wide = count / 8;
    while wide >= 1 {
        let mut own: Vec<DVec3> = points.iter().step_by(wide).copied().collect();
        let rounds = ROUNDS[usize::from(own.len() > FEW)];
        for _ in 0..rounds {
            let mut most = 0.0_f64;
            let before = own.clone();
            for k in 1..own.len() - 1 {
                let middle = 0.5 * before[k] + 0.25 * (before[k - 1] + before[k + 1]);
                own[k] = foot(middle)?;
                most = most.max(own[k].distance(before[k]));
            }
            if most <= 1e-7 * long {
                break;
            }
        }
        for (k, w) in own.windows(2).enumerate() {
            for i in 0..wide {
                let p = w[0].lerp(w[1], i as f64 / wide as f64);
                points[k * wide + i] = if i == 0 { p } else { foot(p)? };
            }
        }
        wide /= 2;
    }
    Some(points)
}
