// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which rigid motions the supports and springs leave free, piece by piece
//! of the mesh. Design: `docs/design/fe-conditions.md`.
//!
//! A direction `d` held at `p` resists the motion `(t, w)` of its piece by
//! `d · (t + w × p)`, a spring by its energy. The motions no term resists
//! are the null space of the sum of all of them.

use super::vector::{add, cross, norm, scale, sub, V3};
use super::{solids, ConditionError, Springs, Supports};
use kangal_field::Mesh;

/// A resistance below this part of the largest one is none.
const FREE: f64 = 1e-10;

/// The parts of a mesh that share no node.
pub(crate) struct Pieces {
    /// The piece of each node.
    pub of_node: Vec<usize>,
    pub count: usize,
}

/// Finds the pieces; refuses a node outside every element, which could never
/// be held.
pub(crate) fn pieces(mesh: &Mesh) -> Result<Pieces, ConditionError> {
    let block = solids(mesh)?;
    let mut parent: Vec<Option<usize>> = vec![None; mesh.nodes.len()];
    fn root(parent: &mut [Option<usize>], mut n: usize) -> usize {
        while let Some(p) = parent[n].filter(|p| *p != n) {
            parent[n] = parent[p];
            n = p;
        }
        n
    }
    for e in 0..block.len() {
        let conn = block.element(e);
        for &n in conn {
            parent[n as usize].get_or_insert(n as usize);
        }
        let first = root(&mut parent, conn[0] as usize);
        for &n in &conn[1..] {
            let other = root(&mut parent, n as usize);
            parent[other] = Some(first);
        }
    }
    let mut number = vec![usize::MAX; parent.len()];
    let mut of_node = Vec::with_capacity(parent.len());
    let mut count = 0;
    for n in 0..parent.len() {
        if parent[n].is_none() {
            return Err(ConditionError::LooseNode(n as u32));
        }
        let r = root(&mut parent, n);
        if number[r] == usize::MAX {
            number[r] = count;
            count += 1;
        }
        of_node.push(number[r]);
    }
    Ok(Pieces { of_node, count })
}

/// The number of independent rigid motions `supports` and `springs` leave to
/// the pieces of the mesh: 0 when all are held, 6 for one free piece.
pub fn free_motions(
    mesh: &Mesh,
    supports: &Supports,
    springs: &Springs,
) -> Result<usize, ConditionError> {
    springs.check_nodes(mesh.nodes.len())?;
    let pieces = pieces(mesh)?;
    // Motions are measured about the centre of each piece, turns at its
    // radius, so the size of the part does not matter.
    let mut centre = vec![([0.0; 3], 0.0); pieces.count];
    for (p, &k) in mesh.nodes.iter().zip(&pieces.of_node) {
        centre[k] = (add(centre[k].0, *p), centre[k].1 + 1.0);
    }
    let centre: Vec<V3> = centre.iter().map(|(p, n)| scale(*p, 1.0 / n)).collect();
    let mut radius = vec![0.0f64; pieces.count];
    for (p, &k) in mesh.nodes.iter().zip(&pieces.of_node) {
        radius[k] = radius[k].max(norm(sub(*p, centre[k])));
    }
    // The movement along `d` at `node` by each of the six motions of its
    // piece.
    let row = |node: u32, d: V3| -> [f64; 6] {
        let k = pieces.of_node[node as usize];
        let arm = scale(sub(mesh.nodes[node as usize], centre[k]), 1.0 / radius[k]);
        let m = cross(arm, d);
        [d[0], d[1], d[2], m[0], m[1], m[2]]
    };
    let n = 6 * pieces.count;
    let mut gram = vec![0.0; n * n];
    let mut put = |a: u32, b: u32, x: [f64; 6], y: [f64; 6], k: f64| {
        let (i0, j0) = (
            6 * pieces.of_node[a as usize],
            6 * pieces.of_node[b as usize],
        );
        for (i, x) in x.iter().enumerate() {
            for (j, y) in y.iter().enumerate() {
                gram[(i0 + i) * n + j0 + j] += k * x * y;
            }
        }
    };

    let held = supports.directions(mesh.nodes.len())?;
    let weight = 1.0 / held.len().max(1) as f64;
    for (&node, directions) in &held {
        for (d, _) in &directions.held {
            let r = row(node, *d);
            put(node, node, r, r, weight);
        }
    }
    let total: f64 = springs
        .terms
        .iter()
        .filter(|t| t.0 == t.1)
        .map(|t| t.2[0][0] + t.2[1][1] + t.2[2][2])
        .sum();
    if total > 0.0 {
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for (a, b, k) in &springs.terms {
            for (i, k) in k.iter().enumerate() {
                for (j, k) in k.iter().enumerate() {
                    put(*a, *b, row(*a, axes[i]), row(*b, axes[j]), k / total);
                }
            }
        }
    }
    Ok(n - rank(&mut gram, n))
}

/// The rank of a symmetric positive semidefinite matrix, by elimination with
/// the largest pivot first.
fn rank(a: &mut [f64], n: usize) -> usize {
    let mut left: Vec<usize> = (0..n).collect();
    let largest = (0..n).fold(0.0f64, |m, i| m.max(a[i * n + i]));
    while let Some(at) = (0..left.len()).max_by(|&i, &j| {
        let d = |k: usize| a[left[k] * n + left[k]];
        d(i).total_cmp(&d(j))
    }) {
        let p = left[at];
        let pivot = a[p * n + p];
        if !(pivot > FREE * largest) {
            break;
        }
        left.swap_remove(at);
        for &i in &left {
            let f = a[i * n + p] / pivot;
            for &j in &left {
                a[i * n + j] -= f * a[p * n + j];
            }
        }
    }
    n - left.len()
}
