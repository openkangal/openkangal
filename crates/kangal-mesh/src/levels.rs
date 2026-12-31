// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fewer triangles for a mesh that is far away (docs/design/
//! large-products.md, "Pictures").
//!
//! Edges are contracted, the cheapest first. Every corner carries the planes
//! of the triangles about it; the cost of a place is the sum of its squared
//! distances to them, and a contracted edge goes to the best place for the
//! planes of both its ends (M. Garland, P. S. Heckbert, Surface
//! simplification using quadric error metrics, 1997). Open borders and the
//! lines between two labels are held by planes across them.
//!
//! The cost is no distance: how far the result is off is measured afterwards
//! ([`off`]).

use crate::MeshBody;
use glam::{DMat3, DVec3};
use kangal_voxel::triangle_tree::Tree;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// How much a plane across a border or a line between labels counts.
const HELD: f64 = 1000.0;
/// A triangle may not turn further than this, as the cosine.
const TURNED: f64 = 0.2;
/// The equations of the best place are not used beyond this condition.
const ILL: f64 = 1e8;
/// A level has at most this share of the triangles, or it is not worth it.
const WORTH: f64 = 0.5;
/// How often a level that came out too far off is made again, finer.
const TRIES: usize = 3;

/// The sum of the squared distances to some planes, as a function of place.
#[derive(Clone, Copy)]
struct Planes {
    a: DMat3,
    b: DVec3,
    c: f64,
}

impl Planes {
    const NONE: Planes = Planes {
        a: DMat3::ZERO,
        b: DVec3::ZERO,
        c: 0.0,
    };

    /// The plane through `p` with unit normal `n`, `weight` times.
    fn one(n: DVec3, p: DVec3, weight: f64) -> Planes {
        let d = -n.dot(p);
        Planes {
            a: DMat3::from_cols(n * n.x, n * n.y, n * n.z) * weight,
            b: n * d * weight,
            c: d * d * weight,
        }
    }

    fn with(&self, o: &Planes) -> Planes {
        Planes {
            a: self.a + o.a,
            b: self.b + o.b,
            c: self.c + o.c,
        }
    }

    fn cost(&self, p: DVec3) -> f64 {
        (p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c).max(0.0)
    }

    /// The place of the least cost; `None`: the planes do not say.
    fn best(&self) -> Option<DVec3> {
        let size = |m: &DMat3| {
            let cols = [m.x_axis, m.y_axis, m.z_axis];
            cols.iter().map(|c| c.length_squared()).sum::<f64>().sqrt()
        };
        if self.a.determinant() == 0.0 {
            return None;
        }
        let back = self.a.inverse();
        let ill = size(&self.a) * size(&back);
        (ill.is_finite() && ill < ILL).then(|| -(back * self.b))
    }
}

/// An edge to contract, as it was when it was looked at.
struct Edge {
    cost: f64,
    ends: [u32; 2],
    stamps: [u32; 2],
    to: DVec3,
}

impl PartialEq for Edge {
    fn eq(&self, o: &Edge) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Edge {}

impl PartialOrd for Edge {
    fn partial_cmp(&self, o: &Edge) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Edge {
    /// The cheapest is the greatest; of the same cost the first ends.
    fn cmp(&self, o: &Edge) -> Ordering {
        (o.cost.total_cmp(&self.cost)).then_with(|| o.ends.cmp(&self.ends))
    }
}

struct Work {
    at: Vec<DVec3>,
    planes: Vec<Planes>,
    triangles: Vec<[u32; 3]>,
    alive: Vec<bool>,
    /// The triangles about each corner, dead ones among them.
    about: Vec<Vec<u32>>,
    /// On a border.
    open: Vec<bool>,
    stamp: Vec<u32>,
    left: usize,
    heap: BinaryHeap<Edge>,
}

fn normal([a, b, c]: [DVec3; 3]) -> DVec3 {
    (b - a).cross(c - a)
}

impl Work {
    fn new(mesh: &MeshBody, labels: &[u32], middle: DVec3) -> Work {
        let at: Vec<DVec3> = mesh.positions.iter().map(|p| *p - middle).collect();
        let n = at.len();
        let mut w = Work {
            planes: vec![Planes::NONE; n],
            triangles: mesh.triangles.clone(),
            alive: vec![true; mesh.triangles.len()],
            about: vec![Vec::new(); n],
            open: vec![false; n],
            stamp: vec![0; n],
            left: 0,
            heap: BinaryHeap::new(),
            at,
        };
        // Each edge with its triangle, sorted: those of one edge together.
        let mut sides: Vec<([u32; 2], u32)> = Vec::with_capacity(3 * w.triangles.len());
        for t in 0..w.triangles.len() {
            let tri = w.triangles[t];
            let sound = tri.iter().all(|&v| (v as usize) < n)
                && tri[0] != tri[1]
                && tri[1] != tri[2]
                && tri[2] != tri[0];
            if !sound {
                w.alive[t] = false;
                continue;
            }
            w.left += 1;
            let unit = normal(w.corners(tri)).normalize_or_zero();
            let plane = Planes::one(unit, w.at[tri[0] as usize], 1.0);
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                w.about[a as usize].push(t as u32);
                w.planes[a as usize] = w.planes[a as usize].with(&plane);
                sides.push(([a.min(b), a.max(b)], t as u32));
            }
        }
        sides.sort_unstable();
        let mut edges = Vec::new();
        for same in sides.chunk_by(|x, y| x.0 == y.0) {
            let ends = same[0].0;
            edges.push(ends);
            let label = |s: &([u32; 2], u32)| labels.get(s.1 as usize).copied();
            let line = same.iter().any(|s| label(s) != label(&same[0]));
            if same.len() == 2 && !line {
                continue;
            }
            let [a, b] = ends.map(|v| v as usize);
            if same.len() != 2 {
                w.open[a] = true;
                w.open[b] = true;
            }
            for (_, t) in same {
                let n = normal(w.corners(w.triangles[*t as usize]));
                let across = n.cross(w.at[b] - w.at[a]).normalize_or_zero();
                let held = Planes::one(across, w.at[a], HELD);
                w.planes[a] = w.planes[a].with(&held);
                w.planes[b] = w.planes[b].with(&held);
            }
        }
        for ends in edges {
            w.look_at(ends);
        }
        w
    }

    fn corners(&self, t: [u32; 3]) -> [DVec3; 3] {
        t.map(|v| self.at[v as usize])
    }

    fn look_at(&mut self, ends: [u32; 2]) {
        let [i, j] = ends.map(|v| v as usize);
        let planes = self.planes[i].with(&self.planes[j]);
        let (a, b) = (self.at[i], self.at[j]);
        let to = planes.best().unwrap_or_else(|| {
            let all = [a, b, (a + b) * 0.5];
            let least = |x: &&DVec3, y: &&DVec3| planes.cost(**x).total_cmp(&planes.cost(**y));
            all.iter().min_by(least).copied().unwrap_or(a)
        });
        let cost = planes.cost(to);
        if to.is_finite() && cost.is_finite() {
            self.heap.push(Edge {
                cost,
                ends,
                stamps: [self.stamp[i], self.stamp[j]],
                to,
            });
        }
    }

    fn around(&self, v: u32) -> impl Iterator<Item = u32> + '_ {
        let all = self.about[v as usize].iter().copied();
        all.filter(|&t| self.alive[t as usize])
    }

    /// The corners joined to `v`, each once.
    fn neighbours(&self, v: u32) -> Vec<u32> {
        let mut out: Vec<u32> = (self.around(v))
            .flat_map(|t| self.triangles[t as usize])
            .filter(|&k| k != v)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// May the edge go to `to` and leave a surface as sound as it was?
    fn may(&self, [i, j]: [u32; 2], to: DVec3) -> bool {
        let both = |t: &u32| self.triangles[*t as usize].contains(&j);
        let between = self.around(i).filter(both).count();
        if between == 0 {
            return false;
        }
        // Another ring of three about the edge would fold together.
        let others = self.neighbours(j);
        let shared = self.neighbours(i).into_iter();
        if shared.filter(|k| others.binary_search(k).is_ok()).count() != between {
            return false;
        }
        // Two borders would meet in a point.
        if self.open[i as usize] && self.open[j as usize] && between != 1 {
            return false;
        }
        for (v, other) in [(i, j), (j, i)] {
            for t in self.around(v) {
                let tri = self.triangles[t as usize];
                if tri.contains(&other) {
                    continue;
                }
                let before = normal(self.corners(tri)).normalize_or_zero();
                let moved = tri.map(|k| if k == v { to } else { self.at[k as usize] });
                let after = normal(moved).normalize_or_zero();
                if before != DVec3::ZERO && before.dot(after) <= TURNED {
                    return false;
                }
            }
        }
        true
    }

    fn contract(&mut self, [i, j]: [u32; 2], to: DVec3) {
        let gone = std::mem::take(&mut self.about[j as usize]);
        for t in gone {
            let k = t as usize;
            if !self.alive[k] {
                continue;
            }
            if self.triangles[k].contains(&i) {
                self.alive[k] = false;
                self.left -= 1;
                continue;
            }
            for v in &mut self.triangles[k] {
                if *v == j {
                    *v = i;
                }
            }
            self.about[i as usize].push(t);
        }
        let (a, b) = (i as usize, j as usize);
        self.at[a] = to;
        self.planes[a] = self.planes[a].with(&self.planes[b]);
        self.open[a] |= self.open[b];
        self.stamp[a] += 1;
        self.stamp[b] += 1;
        let alive = &self.alive;
        self.about[a].retain(|t| alive[*t as usize]);
        for k in self.neighbours(i) {
            self.look_at([i.min(k), i.max(k)]);
        }
    }

    /// Contracts while there are more than `least` triangles and the
    /// cheapest edge costs no more than `most`.
    fn run(&mut self, least: usize, most: f64) {
        // A closed surface has four at the least.
        while self.left > least.max(4) {
            let Some(e) = self.heap.pop() else { return };
            if e.cost > most {
                return;
            }
            let [i, j] = e.ends;
            if e.stamps == [self.stamp[i as usize], self.stamp[j as usize]]
                && self.may(e.ends, e.to)
            {
                self.contract(e.ends, e.to);
            }
        }
    }
}

/// `mesh` with its edges contracted until `least` triangles are left or the
/// next one costs more than `most` (mm²), and the label of each triangle left.
/// `labels`: one for each triangle; lines between two stay where they are.
/// None given: all are alike.
pub fn contracted(
    mesh: &MeshBody,
    labels: &[u32],
    least: usize,
    most: f64,
) -> (MeshBody, Vec<u32>) {
    let middle = mesh
        .bounds()
        .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5);
    let mut w = Work::new(mesh, labels, middle);
    w.run(least, most);
    let mut place = vec![u32::MAX; w.at.len()];
    let (mut out, mut kept) = (MeshBody::default(), Vec::new());
    for (t, tri) in w.triangles.iter().enumerate().filter(|(t, _)| w.alive[*t]) {
        out.triangles.push(tri.map(|v| {
            let p = &mut place[v as usize];
            if *p == u32::MAX {
                *p = out.positions.len() as u32;
                out.positions.push(w.at[v as usize] + middle);
            }
            *p
        }));
        kept.push(labels.get(t).copied().unwrap_or(0));
    }
    (out, kept)
}

/// How far `coarse` is off `fine`: the greatest distance of a corner or the
/// middle of a triangle of `fine` to it. Beyond `enough` it is not told how
/// far.
pub fn off(fine: &MeshBody, coarse: &MeshBody, enough: f64) -> f64 {
    let triangles = coarse.triangles.iter().filter_map(|t| coarse.corners(t));
    let tree = Tree::new(triangles.collect());
    let mut far = 0.0f64;
    for corners in fine.triangles.iter().filter_map(|t| fine.corners(t)) {
        let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
        for p in corners.into_iter().chain([middle]) {
            far = far.max(tree.distance(p, enough));
            if far >= enough {
                return enough;
            }
        }
    }
    far
}

/// `mesh` with as few triangles as may be that is nowhere further off than
/// `sag`, its labels, and how far it is off; `None`: it would save less than
/// half of the triangles.
pub fn coarser(mesh: &MeshBody, labels: &[u32], sag: f64) -> Option<(MeshBody, Vec<u32>, f64)> {
    let mut most = sag;
    for _ in 0..TRIES {
        let (made, kept) = contracted(mesh, labels, 0, most * most);
        if made.triangles.len() as f64 > WORTH * mesh.triangles.len() as f64 {
            return None;
        }
        let far = off(mesh, &made, 2.0 * sag);
        if far <= sag {
            return Some((made, kept, far));
        }
        most *= 0.5;
    }
    None
}

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;
