// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles with six nodes, the bodies they are of and the lines loads and
//! holds stand on.

use super::{FlatFault, Triangle, P2, SIDE_NODES};
use std::collections::{BTreeMap, BTreeSet};

/// The mesh of a slice. Bodies that lie on each other share the nodes between
/// them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlatMesh {
    pub nodes: Vec<P2>,
    /// Corners anticlockwise, then the middles of the sides 01, 12 and 20.
    pub triangles: Vec<[u32; 6]>,
    /// The body of each triangle.
    pub bodies: Vec<u32>,
    /// Named lines as sides of triangles: `(triangle, side)`, side `k` as in
    /// [`SIDE_NODES`].
    pub sides: BTreeMap<String, Vec<(u32, u8)>>,
}

type Ends = (u32, u32);

fn ends(a: u32, b: u32) -> Ends {
    (a.min(b), a.max(b))
}

impl FlatMesh {
    /// The mesh of triangles with three corners, as a mesher gives them. Points
    /// that no triangle has are left out, middle nodes come in the middles of
    /// the sides, and triangles that go round clockwise are turned over.
    /// `lines` are named chains of points along sides. A line between two
    /// bodies belongs to the first triangle on it.
    pub fn new(
        points: &[P2],
        corners: &[[u32; 3]],
        bodies: &[u32],
        lines: &[(String, Vec<u32>)],
    ) -> Result<FlatMesh, FlatFault> {
        if corners.is_empty() {
            return Err(FlatFault::NoTriangles);
        }
        if bodies.len() != corners.len() {
            return Err(FlatFault::Bodies);
        }
        let mut out = FlatMesh {
            bodies: bodies.to_vec(),
            ..FlatMesh::default()
        };
        let mut number = vec![u32::MAX; points.len()];
        let mut middles: BTreeMap<Ends, u32> = BTreeMap::new();
        let mut first: BTreeMap<Ends, (u32, u8)> = BTreeMap::new();
        for (triangle, own) in corners.iter().enumerate() {
            if own.iter().any(|n| *n as usize >= points.len()) {
                return Err(FlatFault::UnknownNode { triangle });
            }
            let [a, b, c] = own.map(|n| points[n as usize]);
            let double = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let turned = if double < 0.0 {
                [own[0], own[2], own[1]]
            } else {
                *own
            };
            let mut all = [0; 6];
            for (to, from) in all.iter_mut().zip(turned) {
                let own = &mut number[from as usize];
                if *own == u32::MAX {
                    *own = out.nodes.len() as u32;
                    out.nodes.push(points[from as usize]);
                }
                *to = *own;
            }
            for (side, [i, j, k]) in SIDE_NODES.into_iter().enumerate() {
                let key = ends(all[i], all[j]);
                all[k] = *middles.entry(key).or_insert_with(|| {
                    let [p, q] = [i, j].map(|n| out.nodes[all[n] as usize]);
                    out.nodes.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])]);
                    out.nodes.len() as u32 - 1
                });
                first.entry(key).or_insert((triangle as u32, side as u8));
            }
            out.triangles.push(all);
        }
        for (name, chain) in lines {
            let bad = || FlatFault::BadSide { name: name.clone() };
            let of = |n: u32| number.get(n as usize).copied().filter(|n| *n != u32::MAX);
            let own = out.sides.entry(name.clone()).or_default();
            for pair in chain.windows(2) {
                let [a, b] = [of(pair[0]), of(pair[1])];
                let key = a.zip(b).map(|(a, b)| ends(a, b));
                let side = key.and_then(|k| first.get(&k)).ok_or_else(bad)?;
                own.push(*side);
            }
            if own.is_empty() {
                return Err(bad());
            }
        }
        out.check()?;
        Ok(out)
    }

    /// Refuses a mesh that no engine can compute.
    pub fn check(&self) -> Result<(), FlatFault> {
        if self.triangles.is_empty() {
            return Err(FlatFault::NoTriangles);
        }
        if self.bodies.len() != self.triangles.len() {
            return Err(FlatFault::Bodies);
        }
        let bad = |p: &P2| p.iter().any(|v| !v.is_finite());
        if let Some(node) = self.nodes.iter().position(bad) {
            return Err(FlatFault::BadCoordinate { node });
        }
        let mut used = vec![false; self.nodes.len()];
        for (triangle, own) in self.triangles.iter().enumerate() {
            for n in own {
                let used = used.get_mut(*n as usize);
                *used.ok_or(FlatFault::UnknownNode { triangle })? = true;
            }
            let shape = self.triangle(triangle);
            let corners = (0..3).all(|c| shape.at(Triangle::node(c)).is_some());
            if !corners || shape.points().is_none() {
                return Err(FlatFault::NotPositive { triangle });
            }
        }
        if let Some(node) = used.iter().position(|u| !u) {
            return Err(FlatFault::Alone { node });
        }
        let there = |&(t, k): &(u32, u8)| (t as usize) < self.triangles.len() && k < 3;
        match self.sides.iter().find(|(_, s)| !s.iter().all(there)) {
            Some((name, _)) => Err(FlatFault::BadSide { name: name.clone() }),
            None => Ok(()),
        }
    }

    /// [`FlatMesh::check`], and that no node lies beyond the axis of a round
    /// body.
    pub fn check_round(&self) -> Result<(), FlatFault> {
        self.check()?;
        let slack = self.slack();
        match self.nodes.iter().position(|p| p[0] < -slack) {
            Some(node) => Err(FlatFault::OverAxis { node }),
            None => Ok(()),
        }
    }

    /// A length that is rounding only.
    fn slack(&self) -> f64 {
        1e-9 * self.size()
    }

    /// The nodes on the axis of a round body.
    pub fn on_axis(&self) -> Vec<bool> {
        let slack = self.slack();
        self.nodes.iter().map(|p| p[0] <= slack).collect()
    }

    /// The larger of its width and its height.
    pub fn size(&self) -> f64 {
        let of = |k: usize| {
            let along = self.nodes.iter().map(|p| p[k]);
            let low = along.clone().fold(f64::INFINITY, f64::min);
            along.fold(f64::NEG_INFINITY, f64::max) - low
        };
        of(0).max(of(1))
    }

    /// Triangle `t` with the places of its nodes.
    pub fn triangle(&self, t: usize) -> Triangle {
        Triangle::new(self.triangles[t].map(|n| self.nodes[n as usize]))
    }

    /// How many bodies it has: one more than the highest number.
    pub fn body_count(&self) -> usize {
        self.bodies.iter().max().map_or(0, |b| *b as usize + 1)
    }

    /// The nodes of a side: its two ends and its middle.
    pub fn side_nodes(&self, (t, side): (u32, u8)) -> [u32; 3] {
        SIDE_NODES[side as usize].map(|k| self.triangles[t as usize][k])
    }

    /// The nodes of a named line, each once.
    pub fn line_nodes(&self, name: &str) -> Option<Vec<u32>> {
        let own = self.sides.get(name)?.iter();
        let all: BTreeSet<u32> = own.flat_map(|s| self.side_nodes(*s)).collect();
        Some(all.into_iter().collect())
    }

    /// For each node the number of the connected piece it is in, and how many
    /// pieces there are.
    pub fn pieces(&self) -> (Vec<u32>, usize) {
        let mut parent: Vec<u32> = (0..self.nodes.len() as u32).collect();
        fn root(parent: &mut [u32], mut n: u32) -> u32 {
            while parent[n as usize] != n {
                parent[n as usize] = parent[parent[n as usize] as usize];
                n = parent[n as usize];
            }
            n
        }
        for own in &self.triangles {
            let first = root(&mut parent, own[0]);
            for n in &own[1..] {
                let other = root(&mut parent, *n);
                parent[other as usize] = first;
            }
        }
        let mut number: BTreeMap<u32, u32> = BTreeMap::new();
        let mut piece = Vec::with_capacity(self.nodes.len());
        for n in 0..self.nodes.len() as u32 {
            let next = number.len() as u32;
            piece.push(*number.entry(root(&mut parent, n)).or_insert(next));
        }
        (piece, number.len())
    }

    /// Replaces every place by `f(place)`; with middle nodes in place this
    /// bends the sides.
    pub fn map_nodes(&mut self, f: impl Fn(P2) -> P2) {
        self.nodes.iter_mut().for_each(|p| *p = f(*p));
    }
}
