// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tetrahedra with straight edges and a node in the middle of each.

use crate::error::CoupledError;
use kangal_field::vec3::{cross, dot, norm, sub, V3};
use kangal_field::TET_EDGES;
use std::collections::BTreeMap;

/// Points of a rule exact for squares: at `A` towards one corner, `B` from the others.
const A: f64 = 0.585_410_196_624_968_5;
const B: f64 = 0.138_196_601_125_010_5;
pub(crate) const FOUR: [[f64; 4]; 4] = [[A, B, B, B], [B, A, B, B], [B, B, A, B], [B, B, B, A]];
pub(crate) const CORNERS: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// A triangle of the outside of a body: its corners, then the middles of the edges
/// between the first two, the last two, and the last and the first.
pub type Side = [u32; 6];

#[derive(Clone, Debug)]
pub struct Mesh {
    /// mm; the corners first, then the middles.
    pub nodes: Vec<V3>,
    pub tets: Vec<[u32; 10]>,
    /// The body each element belongs to.
    pub body: Vec<u32>,
    corners: usize,
    middles: BTreeMap<[u32; 2], u32>,
}

/// An element: its volume and the slopes of its four straight functions.
pub(crate) struct Element {
    pub volume: f64,
    pub slopes: [V3; 4],
}

impl Element {
    /// The slopes of its ten functions at a place.
    pub fn gradients(&self, l: &[f64; 4]) -> [V3; 10] {
        let mut out = [[0.0; 3]; 10];
        for a in 0..4 {
            out[a] = self.slopes[a].map(|g| (4.0 * l[a] - 1.0) * g);
        }
        for (k, (i, j)) in TET_EDGES.into_iter().enumerate() {
            let (gi, gj) = (self.slopes[i], self.slopes[j]);
            out[4 + k] = [0, 1, 2].map(|c| 4.0 * (l[i] * gj[c] + l[j] * gi[c]));
        }
        out
    }
}

/// The ten functions at a place.
#[cfg(test)]
fn functions(l: &[f64; 4]) -> [f64; 10] {
    let mut out = [0.0; 10];
    for a in 0..4 {
        out[a] = l[a] * (2.0 * l[a] - 1.0);
    }
    for (k, (i, j)) in TET_EDGES.into_iter().enumerate() {
        out[4 + k] = 4.0 * l[i] * l[j];
    }
    out
}

/// The integral of two of the ten functions over an element, as a part of its
/// volume.
pub(crate) fn mass(a: usize, b: usize) -> f64 {
    let ends = |k: usize| TET_EDGES[k - 4];
    let (a, b) = (a.min(b), a.max(b));
    let by = if b < 4 {
        if a == b {
            6.0
        } else {
            1.0
        }
    } else if a < 4 {
        let (i, j) = ends(b);
        if a == i || a == j {
            -4.0
        } else {
            -6.0
        }
    } else if a == b {
        32.0
    } else {
        let ((i, j), (k, l)) = (ends(a), ends(b));
        if i == k || i == l || j == k || j == l {
            16.0
        } else {
            8.0
        }
    };
    by / 420.0
}

impl Mesh {
    /// Of elements by their corners, positively oriented; bodies that touch share
    /// their nodes.
    pub fn new(corners: &[V3], tets: &[[u32; 4]], body: &[u32]) -> Result<Mesh, CoupledError> {
        let bad = |why: &str| Err(CoupledError::bad(format!("the mesh: {why}")));
        if tets.is_empty() || tets.len() != body.len() {
            return bad("every element needs a body");
        }
        if tets.iter().flatten().any(|v| *v as usize >= corners.len()) {
            return bad("an element has a node that is not there");
        }
        let mut out = Mesh {
            nodes: corners.to_vec(),
            tets: Vec::with_capacity(tets.len()),
            body: body.to_vec(),
            corners: corners.len(),
            middles: BTreeMap::new(),
        };
        for t in tets {
            let mut own = [0; 10];
            own[..4].copy_from_slice(t);
            for (k, (i, j)) in TET_EDGES.into_iter().enumerate() {
                own[4 + k] = out.middle(t[i], t[j]);
            }
            out.tets.push(own);
        }
        if (0..tets.len()).any(|t| !(out.element(t).volume > 0.0)) {
            return bad("an element has no volume");
        }
        Ok(out)
    }

    fn middle(&mut self, a: u32, b: u32) -> u32 {
        let next = self.nodes.len() as u32;
        let node = *self.middles.entry([a.min(b), a.max(b)]).or_insert(next);
        if node == next {
            let (p, q) = (self.nodes[a as usize], self.nodes[b as usize]);
            self.nodes.push([0, 1, 2].map(|k| 0.5 * (p[k] + q[k])));
        }
        node
    }

    /// How many of the nodes are corners.
    pub fn corners(&self) -> usize {
        self.corners
    }

    /// A triangle by its corners with the middles of its edges; `None` when it is
    /// no side of an element.
    pub fn side(&self, [a, b, c]: [u32; 3]) -> Option<Side> {
        let of = |a: u32, b: u32| self.middles.get(&[a.min(b), a.max(b)]).copied();
        Some([a, b, c, of(a, b)?, of(b, c)?, of(c, a)?])
    }

    pub(crate) fn element(&self, t: usize) -> Element {
        let own = self.tets[t];
        let p = [0, 1, 2, 3].map(|k| self.nodes[own[k] as usize]);
        let volume = dot(sub(p[1], p[0]), cross(sub(p[2], p[0]), sub(p[3], p[0]))) / 6.0;
        // The slope of a corner's function is square to the side across from it.
        let slopes = kangal_field::TET_FACES
            .map(|[i, j, k]| cross(sub(p[j], p[i]), sub(p[k], p[i])).map(|v| -v / (6.0 * volume)));
        Element { volume, slopes }
    }

    /// Square to a side, as long as its area; outwards when its corners go round
    /// anticlockwise seen from there.
    pub(crate) fn area(&self, s: &Side) -> V3 {
        let p = [0, 1, 2].map(|k| self.nodes[s[k] as usize]);
        cross(sub(p[1], p[0]), sub(p[2], p[0])).map(|v| 0.5 * v)
    }

    /// The diagonal of the box around all nodes.
    pub(crate) fn size(&self) -> f64 {
        let mut ends = [[f64::MAX; 3], [f64::MIN; 3]];
        for p in &self.nodes[..self.corners] {
            for k in 0..3 {
                ends[0][k] = ends[0][k].min(p[k]);
                ends[1][k] = ends[1][k].max(p[k]);
            }
        }
        norm(sub(ends[1], ends[0]))
    }

    /// Of each node the number of the piece it belongs to, of the elements for
    /// which `of` holds; `u32::MAX` beside them. Pieces share no node.
    pub(crate) fn pieces(&self, of: impl Fn(usize) -> bool) -> (Vec<u32>, usize) {
        let mut up: Vec<u32> = (0..self.nodes.len() as u32).collect();
        fn root(up: &mut [u32], mut n: u32) -> u32 {
            while up[n as usize] != n {
                up[n as usize] = up[up[n as usize] as usize];
                n = up[n as usize];
            }
            n
        }
        let mut is_in = vec![false; self.nodes.len()];
        for (_, own) in self.tets.iter().enumerate().filter(|(t, _)| of(*t)) {
            let first = root(&mut up, own[0]);
            for n in own {
                is_in[*n as usize] = true;
                let other = root(&mut up, *n);
                up[other as usize] = first;
            }
        }
        let mut number = BTreeMap::new();
        let out = (0..self.nodes.len() as u32).map(|n| {
            if !is_in[n as usize] {
                return u32::MAX;
            }
            let next = number.len() as u32;
            *number.entry(root(&mut up, n)).or_insert(next)
        });
        let out: Vec<u32> = out.collect();
        (out, number.len())
    }
}

/// A block of `n` cells along each axis, for tests: six elements each.
#[doc(hidden)]
pub fn block(size: V3, n: [usize; 3]) -> (Vec<V3>, Vec<[u32; 4]>) {
    let at = |i: usize, j: usize, k: usize| (i + (n[0] + 1) * (j + (n[1] + 1) * k)) as u32;
    let mut nodes = Vec::new();
    for k in 0..=n[2] {
        for j in 0..=n[1] {
            for i in 0..=n[0] {
                let part = |a: usize, n: usize| a as f64 / n as f64;
                nodes.push([
                    size[0] * part(i, n[0]),
                    size[1] * part(j, n[1]),
                    size[2] * part(k, n[2]),
                ]);
            }
        }
    }
    let mut tets = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                // Along the diagonal, one for each order of the axes.
                for (order, is_even) in [
                    ([0, 1, 2], true),
                    ([1, 2, 0], true),
                    ([2, 0, 1], true),
                    ([0, 2, 1], false),
                    ([2, 1, 0], false),
                    ([1, 0, 2], false),
                ] {
                    let mut here = [i, j, k];
                    let mut own = [at(i, j, k); 4];
                    for (step, axis) in order.into_iter().enumerate() {
                        here[axis] += 1;
                        own[step + 1] = at(here[0], here[1], here[2]);
                    }
                    if !is_even {
                        own.swap(2, 3);
                    }
                    tets.push(own);
                }
            }
        }
    }
    (nodes, tets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_has_its_volume_and_its_functions() {
        let (nodes, tets) = block([3.0, 2.0, 1.0], [2, 1, 1]);
        let mesh = Mesh::new(&nodes, &tets, &vec![0; tets.len()]).unwrap();
        let volume: f64 = (0..tets.len()).map(|t| mesh.element(t).volume).sum();
        assert!((volume - 6.0).abs() < 1e-12);
        let (pieces, count) = mesh.pieces(|_| true);
        assert!(count == 1 && pieces.iter().all(|p| *p == 0));
        // x² has the slope 2 x, inside too.
        let e = mesh.element(3);
        for l in FOUR {
            let (n, g) = (functions(&l), e.gradients(&l));
            assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            let of = |k: usize| mesh.nodes[mesh.tets[3][k] as usize][0];
            let x: f64 = (0..10).map(|k| n[k] * of(k)).sum();
            let slope: f64 = (0..10).map(|k| g[k][0] * of(k) * of(k)).sum();
            assert!((slope - 2.0 * x).abs() < 1e-12);
        }
    }

    /// Of the functions together it is the volume, of each its integral.
    #[test]
    fn the_masses_add_up() {
        let row = |a: usize| (0..10).map(|b| mass(a, b)).sum::<f64>();
        for a in 0..10 {
            let want = if a < 4 { -0.05 } else { 0.2 };
            assert!((row(a) - want).abs() < 1e-15, "{a}");
        }
    }
}
