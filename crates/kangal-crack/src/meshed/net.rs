// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh of tetrahedra that can be changed: edges are divided, which divides
//! everything around them, and nodes moved. The skin keeps the faces of the
//! part it lies on, and its edges their curve.

use crate::error::CrackError;
use glam::DVec3;
use kangal_field::{edge_node, ElementType, Mesh, TET_EDGES, TET_FACES};
use std::collections::{BTreeMap, BTreeSet};

/// The three nodes of a triangle, sorted.
pub(super) type Triangle = [u32; 3];

/// Both ends of an edge, the lower one first.
pub(super) type Edge = (u32, u32);

pub(super) fn edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}

pub(super) fn triangle(mut t: [u32; 3]) -> Triangle {
    t.sort_unstable();
    t
}

pub(super) struct Net {
    pub(super) nodes: Vec<DVec3>,
    pub(super) tets: Vec<[u32; 4]>,
    /// The tetrahedra around each node.
    pub(super) at: Vec<Vec<u32>>,
    /// The triangles of the skin with the numbers of the sets they are in.
    pub(super) skin: BTreeMap<Triangle, Vec<u16>>,
    /// Those of them around each node.
    pub(super) skin_at: Vec<Vec<Triangle>>,
    /// The middles of the edges that are curved.
    pub(super) middles: BTreeMap<Edge, DVec3>,
    /// The names of the sets.
    pub(super) names: Vec<String>,
}

/// 1 for an even tetrahedron, 0 for a flat one, below that for one that is
/// turned inside out: its volume over the mean square of its edges.
pub(super) fn quality([a, b, c, d]: [DVec3; 4]) -> f64 {
    let volume = (b - a).dot((c - a).cross(d - a)) / 6.0;
    let edges = [b - a, c - a, d - a, c - b, d - b, d - c];
    let square = edges.iter().map(|e| e.length_squared()).sum::<f64>() / 6.0;
    6.0 * 2f64.sqrt() * volume / square.powf(1.5)
}

/// The curve through `a`, `middle` and `b`.
fn on_curve(a: DVec3, middle: DVec3, b: DVec3, t: f64) -> DVec3 {
    let u = 1.0 - t;
    a * (u * (1.0 - 2.0 * t)) + middle * (4.0 * t * u) + b * (t * (2.0 * t - 1.0))
}

impl Net {
    pub(super) fn of(mesh: &Mesh) -> Result<Net, CrackError> {
        const OTHER: &str = "the mesh for a crack is one block of tetrahedra";
        let [block] = mesh.blocks.as_slice() else {
            return Err(CrackError::Mesh(OTHER.into()));
        };
        if !block.ty.is_tet() {
            return Err(CrackError::Mesh(OTHER.into()));
        }
        let names: Vec<String> = mesh.side_sets.keys().cloned().collect();
        let mut of: BTreeMap<(usize, usize), Vec<u16>> = BTreeMap::new();
        for (i, sides) in mesh.side_sets.values().enumerate() {
            for &(element, side) in sides {
                let own = of.entry((element as usize, side as usize)).or_default();
                own.push(i as u16);
            }
        }
        // The middles are left out: they come again with the new elements.
        let mut number: BTreeMap<u32, u32> = BTreeMap::new();
        let mut net = Net {
            nodes: Vec::new(),
            tets: Vec::new(),
            at: Vec::new(),
            skin: BTreeMap::new(),
            skin_at: Vec::new(),
            middles: BTreeMap::new(),
            names,
        };
        for e in 0..block.len() {
            let conn = block.element(e);
            let own: [u32; 4] = std::array::from_fn(|i| {
                *number.entry(conn[i]).or_insert_with(|| {
                    net.add(DVec3::from(mesh.nodes[conn[i] as usize]));
                    net.nodes.len() as u32 - 1
                })
            });
            for n in own {
                net.at[n as usize].push(e as u32);
            }
            net.tets.push(own);
            if block.ty != ElementType::Tet10 {
                continue;
            }
            for (a, b) in TET_EDGES {
                let middle = DVec3::from(mesh.nodes[conn[edge_node(a, b)] as usize]);
                let [p, q] = [a, b].map(|i| net.nodes[own[i] as usize]);
                if middle.distance(0.5 * (p + q)) > 1e-9 * p.distance(q) {
                    net.middles.insert(edge(own[a], own[b]), middle);
                }
            }
        }
        for (e, side) in mesh.boundary_faces(0) {
            let t = triangle(TET_FACES[side].map(|i| net.tets[e][i]));
            net.put_skin(t, of.remove(&(e, side)).unwrap_or_default());
        }
        Ok(net)
    }

    fn add(&mut self, p: DVec3) {
        self.nodes.push(p);
        self.at.push(Vec::new());
        self.skin_at.push(Vec::new());
    }

    fn put_skin(&mut self, t: Triangle, sets: Vec<u16>) {
        for n in t {
            self.skin_at[n as usize].push(t);
        }
        self.skin.insert(t, sets);
    }

    fn take_skin(&mut self, t: Triangle) -> Vec<u16> {
        for n in t {
            self.skin_at[n as usize].retain(|o| *o != t);
        }
        self.skin.remove(&t).unwrap_or_default()
    }

    pub(super) fn node(&self, n: u32) -> DVec3 {
        self.nodes[n as usize]
    }

    pub(super) fn corners(&self, tet: u32) -> [DVec3; 4] {
        self.tets[tet as usize].map(|n| self.node(n))
    }

    pub(super) fn quality(&self, tet: u32) -> f64 {
        quality(self.corners(tet))
    }

    /// Of the worst tetrahedron around `n`.
    pub(super) fn worst_at(&self, n: u32) -> f64 {
        let all = self.at[n as usize].iter().map(|t| self.quality(*t));
        all.fold(f64::INFINITY, f64::min)
    }

    /// The tetrahedra around an edge.
    pub(super) fn around(&self, (a, b): Edge) -> Vec<u32> {
        let own = self.at[a as usize].iter().copied();
        own.filter(|t| self.tets[*t as usize].contains(&b))
            .collect()
    }

    pub(super) fn neighbours(&self, n: u32) -> BTreeSet<u32> {
        let own = self.at[n as usize].iter();
        let all = own.flat_map(|t| self.tets[*t as usize]);
        all.filter(|o| *o != n).collect()
    }

    /// The length of the shortest edge at `n`.
    pub(super) fn shortest_at(&self, n: u32) -> f64 {
        let p = self.node(n);
        let all = self.neighbours(n).into_iter();
        all.map(|o| p.distance(self.node(o)))
            .fold(f64::INFINITY, f64::min)
    }

    /// The point at `t` of an edge, on its curve if it has one.
    pub(super) fn on_edge(&self, (a, b): Edge, t: f64) -> DVec3 {
        let [p, q] = [a, b].map(|n| self.node(n));
        match self.middles.get(&edge(a, b)) {
            Some(m) => on_curve(p, *m, q, t),
            None => p.lerp(q, t),
        }
    }

    /// Divides an edge (its lower node first) at `t` of its way; the number
    /// of the new node.
    pub(super) fn split(&mut self, (a, b): Edge, t: f64) -> u32 {
        let m = self.nodes.len() as u32;
        let at = self.on_edge((a, b), t);
        if let Some(middle) = self.middles.remove(&(a, b)) {
            let [p, q] = [a, b].map(|n| self.node(n));
            let halves = [0.5 * t, 0.5 * (1.0 + t)].map(|t| on_curve(p, middle, q, t));
            self.middles.insert(edge(a, m), halves[0]);
            self.middles.insert(edge(b, m), halves[1]);
        }
        let around = self.around((a, b));
        self.add(at);
        for old in around {
            let own = self.tets[old as usize];
            let new = self.tets.len() as u32;
            // The old one keeps a, the new one b.
            self.tets[old as usize] = own.map(|n| if n == b { m } else { n });
            self.tets.push(own.map(|n| if n == a { m } else { n }));
            self.at[b as usize].retain(|t| *t != old);
            for n in own.into_iter().filter(|n| *n != a) {
                self.at[n as usize].push(new);
            }
            self.at[m as usize].extend([old, new]);
        }
        let with = |t: &&Triangle| t.contains(&b);
        let cut: Vec<Triangle> = self.skin_at[a as usize]
            .iter()
            .filter(with)
            .copied()
            .collect();
        for t in cut {
            let sets = self.take_skin(t);
            for end in [a, b] {
                let half = triangle(t.map(|n| if n == end { m } else { n }));
                self.put_skin(half, sets.clone());
            }
        }
        m
    }

    /// The square of the longest edge of a tetrahedron, and the edge; ties
    /// are broken by the numbers, so that two tetrahedra never disagree.
    pub(super) fn longest(&self, tet: u32) -> (f64, Edge) {
        let own = self.tets[tet as usize];
        let all = TET_EDGES.iter().map(|&(a, b)| {
            let e = edge(own[a], own[b]);
            (self.node(e.0).distance_squared(self.node(e.1)), e)
        });
        let more = |a: &(f64, Edge), b: &(f64, Edge)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        all.max_by(more).expect("a tetrahedron has edges")
    }

    /// What is left of `way` when node `n` stays on the skin and its edges;
    /// with `plane` in the plane square to that direction as well.
    pub(super) fn free(&self, n: u32, way: DVec3, plane: Option<DVec3>) -> DVec3 {
        let mut held: Vec<DVec3> = Vec::from_iter(plane);
        let mut left = plane.map_or(way, |p| way.reject_from_normalized(p));
        for t in &self.skin_at[n as usize] {
            let [a, b, c] = t.map(|n| self.node(n));
            let mut square = (b - a).cross(c - a).normalize_or_zero();
            for h in &held {
                square = square.reject_from_normalized(*h);
            }
            if square.length() > 1e-6 {
                let square = square.normalize();
                held.push(square);
                left = left.reject_from_normalized(square);
            }
        }
        left
    }

    /// Moves `n` to `p` unless that spoils an element around it. The curves of
    /// its edges become straight, so a node of a curved face stays.
    pub(super) fn move_to(&mut self, n: u32, p: DVec3, least: f64) -> bool {
        if self.is_on_curve(n) {
            return false;
        }
        let old = self.node(n);
        let was = self.worst_at(n);
        self.nodes[n as usize] = p;
        if self.worst_at(n) < least.min(was) {
            self.nodes[n as usize] = old;
            return false;
        }
        true
    }

    /// Does a curved edge end at `n`?
    pub(super) fn is_on_curve(&self, n: u32) -> bool {
        if self.middles.is_empty() || self.skin_at[n as usize].is_empty() {
            return false;
        }
        let own = self.neighbours(n).into_iter();
        own.map(|o| edge(n, o))
            .any(|e| self.middles.contains_key(&e))
    }
}
