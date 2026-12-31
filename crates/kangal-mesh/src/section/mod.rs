// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a plane cuts a mesh (docs/design/mesh-fit.md, *Section*): chains of
//! points in the plane, and [`outline`]: lines and arcs through them.

pub mod outline;
#[cfg(test)]
mod tests;

use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, HashMap};

/// Points in order, in the axes of the plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub points: Vec<DVec2>,
    /// The last point is joined to the first, which is not repeated.
    pub closed: bool,
}

impl Chain {
    pub fn length(&self) -> f64 {
        let last = self
            .closed
            .then(|| [self.points.last(), self.points.first()]);
        let closing = match last {
            Some([Some(a), Some(b)]) => a.distance(*b),
            _ => 0.0,
        };
        closing
            + self
                .points
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum::<f64>()
    }
}

/// An edge of the mesh, the smaller point first.
type Edge = (u32, u32);

/// The chains in which the plane through `origin` with the axes `x` and `y`
/// cuts the triangles. Ends no farther apart than `gap` are joined: a scan is
/// torn into strips.
pub fn section(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    [origin, x, y]: [DVec3; 3],
    gap: f64,
) -> Vec<Chain> {
    let normal = x.cross(y);
    let height: Vec<f64> = points.iter().map(|p| (*p - origin).dot(normal)).collect();
    let mut at: HashMap<Edge, DVec2> = HashMap::new();
    // From edge to edge through each triangle that is cut, with the upper
    // side on the left. A corner in the plane counts as above it.
    let mut next: BTreeMap<Edge, Vec<Edge>> = BTreeMap::new();
    let mut ways = 0usize;
    for t in triangles {
        let up = t.map(|i| height.get(i as usize).map(|h| *h >= 0.0));
        let [Some(a), Some(b), Some(c)] = up else {
            continue;
        };
        if a == b && b == c {
            continue;
        }
        let mut ends = [None; 2];
        for k in 0..3 {
            let (i, j) = (t[k], t[(k + 1) % 3]);
            let (from, to) = (height[i as usize], height[j as usize]);
            if (from >= 0.0) == (to >= 0.0) {
                continue;
            }
            let edge = (i.min(j), i.max(j));
            at.entry(edge).or_insert_with(|| {
                let (p, q) = (points[edge.0 as usize], points[edge.1 as usize]);
                let (a, b) = (height[edge.0 as usize], height[edge.1 as usize]);
                let on = p.lerp(q, a / (a - b)) - origin;
                DVec2::new(on.dot(x), on.dot(y))
            });
            ends[usize::from(from >= 0.0)] = Some(edge);
        }
        if let [Some(rises), Some(falls)] = ends {
            next.entry(falls).or_default().push(rises);
            ways += 1;
        }
    }
    let mut chains = follow(next, ways, &at);
    join(&mut chains, gap);
    chains
}

/// Walks the ways, those that begin nowhere else first.
fn follow(
    mut next: BTreeMap<Edge, Vec<Edge>>,
    mut left: usize,
    at: &HashMap<Edge, DVec2>,
) -> Vec<Chain> {
    let mut arrivals: HashMap<Edge, usize> = HashMap::new();
    for to in next.values().flatten() {
        *arrivals.entry(*to).or_default() += 1;
    }
    let starts: Vec<Edge> = (next.keys())
        .filter(|e| !arrivals.contains_key(e))
        .chain(next.keys())
        .copied()
        .collect();
    let mut out = Vec::new();
    for start in starts {
        while let Some(mut to) = next.get_mut(&start).and_then(Vec::pop) {
            left -= 1;
            let mut points = vec![at[&start]];
            let mut closed = false;
            loop {
                if to == start {
                    closed = true;
                    break;
                }
                points.push(at[&to]);
                match next.get_mut(&to).and_then(Vec::pop) {
                    Some(further) => to = further,
                    None => break,
                }
                left -= 1;
            }
            points.dedup_by(|a, b| a.distance_squared(*b) < 1e-18);
            if closed
                && points.len() > 1
                && points[0].distance_squared(points[points.len() - 1]) < 1e-18
            {
                points.pop();
            }
            if points.len() > 1 {
                out.push(Chain { points, closed });
            }
        }
        if left == 0 {
            break;
        }
    }
    out
}

/// Joins ends that lie beside each other, the nearest first. All chains run
/// with the material on one side, so an end meets a beginning.
fn join(chains: &mut Vec<Chain>, gap: f64) {
    let open: Vec<usize> = (0..chains.len()).filter(|k| !chains[*k].closed).collect();
    let mut near = Vec::new();
    for &i in &open {
        let end = chains[i].points[chains[i].points.len() - 1];
        for &j in &open {
            let d = chains[j].points[0].distance(end);
            // A hair-short piece must not close onto itself.
            if d <= gap && (i != j || chains[i].length() >= 4.0 * gap) {
                near.push((d, i, j));
            }
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut after: Vec<Option<usize>> = vec![None; chains.len()];
    let mut before = after.clone();
    for (_, i, j) in near {
        if after[i].is_none() && before[j].is_none() {
            (after[i], before[j]) = (Some(j), Some(i));
        }
    }
    let mut own: Vec<Option<Chain>> = chains.drain(..).map(Some).collect();
    // Rows that begin somewhere first, then the rings.
    let starts = (0..own.len()).filter(|k| before[*k].is_none());
    for start in starts.chain(0..own.len()) {
        let Some(mut chain) = own[start].take() else {
            continue;
        };
        let mut at = start;
        while let Some(next) = after[at] {
            if next == start {
                chain.closed = true;
                break;
            }
            let Some(more) = own[next].take() else { break };
            chain.points.extend(more.points);
            at = next;
        }
        chains.push(chain);
    }
}
