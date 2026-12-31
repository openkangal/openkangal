// SPDX-License-Identifier: AGPL-3.0-or-later
//! The toe of a weld on a mesh: the line where a plate meets the weld or
//! what is welded to it, and the stress of the plate beside it
//! (docs/design/weld-fatigue.md).

use super::HotSpot;
use glam::DVec3;
use kangal_geom::triangle::closest_on_triangle;
use std::collections::{BTreeMap, BTreeSet};

/// The face of a plate, as triangles of nodes, outwards.
#[derive(Clone, Debug)]
pub struct Plate<'a> {
    pub nodes: &'a [DVec3],
    pub triangles: Vec<[u32; 3]>,
}

/// A node of the toe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toe {
    pub node: u32,
    /// mm from the start of its line.
    pub at: f64,
    /// Unit lengths in the plate: away from the weld, and along it.
    pub across: DVec3,
    pub along: DVec3,
}

/// A place counts as on the plate up to this part of its distance from the
/// toe beside it: a bent plate lies a little below its tangent.
const OFF: f64 = 0.2;

fn sides(t: [u32; 3]) -> [(u32, u32); 3] {
    [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
}

impl Plate<'_> {
    fn point(&self, node: u32) -> DVec3 {
        self.nodes[node as usize]
    }

    /// The lines along which the plate meets the triangles `other`. Each one
    /// runs with the plate on its left, seen from outside; one that closes
    /// starts at any of its nodes.
    pub fn toes(&self, other: &[[u32; 3]]) -> Vec<Vec<Toe>> {
        let of_other: BTreeSet<_> = other.iter().flat_map(|t| sides(*t)).collect();
        // Beside each other, two triangles run along a side both ways.
        let own = self.triangles.iter();
        let shared = own.flat_map(|t| {
            let out = self.normal(*t);
            sides(*t).map(|s| (s, out))
        });
        let shared = shared.filter(|((a, b), _)| of_other.contains(&(*b, *a)));
        let mut next: BTreeMap<u32, (u32, DVec3)> = BTreeMap::new();
        for ((a, b), out) in shared {
            next.insert(a, (b, out));
        }
        let mut lines = Vec::new();
        while let Some(start) = first(&next) {
            let mut steps = Vec::new();
            let mut at = start;
            while let Some((to, out)) = next.remove(&at) {
                steps.push((at, to, out));
                at = to;
            }
            lines.push(self.line(&steps));
        }
        lines
    }

    /// Outwards, as long as twice the area.
    fn normal(&self, t: [u32; 3]) -> DVec3 {
        let [a, b, c] = t.map(|n| self.point(n));
        (b - a).cross(c - a)
    }

    fn line(&self, steps: &[(u32, u32, DVec3)]) -> Vec<Toe> {
        let closed = steps.first().map(|s| s.0) == steps.last().map(|s| s.1);
        let before = |i: usize| match (i, closed) {
            (0, true) => steps.last(),
            (0, false) => None,
            (i, _) => steps.get(i - 1),
        };
        let mut nodes: Vec<u32> = steps.iter().map(|s| s.0).collect();
        nodes.extend(steps.last().filter(|_| !closed).map(|s| s.1));
        let mut at = 0.0;
        let mut out = Vec::with_capacity(nodes.len());
        for (i, node) in nodes.into_iter().enumerate() {
            let beside = [before(i), steps.get(i)];
            let beside = || beside.iter().flatten();
            let along: DVec3 = beside().map(|s| self.point(s.1) - self.point(s.0)).sum();
            let up: DVec3 = beside().map(|s| s.2.normalize_or_zero()).sum();
            let along = along.normalize_or_zero();
            out.push(Toe {
                node,
                at,
                across: up.cross(along).normalize_or_zero(),
                along,
            });
            if let Some(s) = steps.get(i) {
                at += self.point(s.1).distance(self.point(s.0));
            }
        }
        out
    }

    /// The stress `field` of the nodes, carried on to the toe from beside
    /// it; `None` where the plate ends too close by.
    pub fn structural(
        &self,
        toe: &Toe,
        field: &[[f64; 6]],
        spot: HotSpot,
        thickness: f64,
    ) -> Option<[f64; 6]> {
        let from = self.point(toe.node);
        let places = spot.places(thickness);
        let read = places.iter().map(|d| {
            let (t, on) = self.nearest(from + toe.across * *d)?;
            let missed = on.distance(from + toe.across * *d);
            (missed <= OFF * d).then(|| self.between(t, on, field))
        });
        let read: Option<Vec<[f64; 6]>> = read.collect();
        spot.stress(&read?).ok()
    }

    /// The point of the plate next to `p` and its triangle.
    fn nearest(&self, p: DVec3) -> Option<([u32; 3], DVec3)> {
        let of = |t: &[u32; 3]| (*t, closest_on_triangle(p, t.map(|n| self.point(n))));
        let far = |c: &([u32; 3], DVec3)| c.1.distance_squared(p);
        let all = self.triangles.iter().map(of);
        all.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// The value of `field` at `p` in triangle `t`, straight between its
    /// corners.
    fn between(&self, t: [u32; 3], p: DVec3, field: &[[f64; 6]]) -> [f64; 6] {
        let [a, b, c] = t.map(|n| self.point(n));
        let n = (b - a).cross(c - a);
        let whole = n.length_squared();
        let share = |u: DVec3, v: DVec3| (u - p).cross(v - p).dot(n) / whole;
        let parts = match whole > 0.0 {
            true => [share(b, c), share(c, a), share(a, b)],
            false => [1.0, 0.0, 0.0],
        };
        let mut out = [0.0; 6];
        for (node, part) in t.iter().zip(parts) {
            for (o, v) in out.iter_mut().zip(&field[*node as usize]) {
                *o += part * v;
            }
        }
        out
    }
}

/// Where a line starts: at a node nothing leads to, else anywhere.
fn first(next: &BTreeMap<u32, (u32, DVec3)>) -> Option<u32> {
    let reached: BTreeSet<u32> = next.values().map(|v| v.0).collect();
    let mut all = next.keys().copied();
    let start = all.find(|n| !reached.contains(n));
    start.or_else(|| next.keys().next().copied())
}
