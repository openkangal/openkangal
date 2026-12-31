// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which nodes share an element, and the stiffness matrix put together on
//! that structure (never as a list of triplets, which would need several
//! times the memory of the matrix). Design: `docs/design/simulation-core.md`.

use crate::directions::Laws;
use crate::elements::{solids, Points};
use crate::slide::{turn_matrix, Axes};
use crate::{element, FeError};
use kangal_field::Mesh;
use kangal_linsolve::{BlockCsr, SolveError};
use std::collections::BTreeMap;

/// Asks `stopped` at every 512th of the elements `e`.
pub(crate) fn poll(e: usize, stopped: &dyn Fn() -> bool) -> Result<(), FeError> {
    if e % 512 == 0 && stopped() {
        return Err(FeError::Solve(SolveError::Stopped));
    }
    Ok(())
}

/// For each node the nodes of its elements, rising, itself among them.
pub(crate) struct Graph {
    pub indptr: Vec<usize>,
    pub indices: Vec<u32>,
}

impl Graph {
    /// The graph of the elements of all blocks.
    pub fn of(mesh: &Mesh) -> Result<Graph, FeError> {
        let block = solids(mesh)?;
        let n = mesh.nodes.len();
        // The elements of each node.
        let mut start = vec![0usize; n + 1];
        for c in block.nodes() {
            start[c as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut elements = vec![0u32; block.node_count()];
        for (e, _, conn) in block.all() {
            for &c in conn {
                elements[fill[c as usize]] = e as u32;
                fill[c as usize] += 1;
            }
        }
        let mut out = Graph {
            indptr: vec![0],
            indices: Vec::new(),
        };
        let mut row: Vec<u32> = Vec::new();
        for i in 0..n {
            row.clear();
            row.push(i as u32);
            for &e in &elements[start[i]..start[i + 1]] {
                row.extend_from_slice(block.element(e as usize));
            }
            row.sort_unstable();
            row.dedup();
            out.indices.extend_from_slice(&row);
            out.indptr.push(out.indices.len());
        }
        Ok(out)
    }

    /// Where the pair `(r, c)` of nodes of one element is stored.
    pub fn position(&self, r: u32, c: u32) -> usize {
        let row = self.indptr[r as usize]..self.indptr[r as usize + 1];
        let k = self.indices[row.clone()].binary_search(&c);
        row.start + k.expect("the graph holds every pair of an element")
    }
}

/// The stiffness matrix, each node in its own `axes` where it has some.
pub(crate) fn stiffness(
    mesh: &Mesh,
    laws: &Laws,
    axes: &BTreeMap<u32, Axes>,
    graph: &Graph,
    stopped: &dyn Fn() -> bool,
) -> Result<BlockCsr, FeError> {
    let points = Points::of(mesh);
    let mut k = BlockCsr::zero(graph.indptr.clone(), graph.indices.clone());
    for (e, ty, conn) in mesh.elements() {
        poll(e, stopped)?;
        let mut ke =
            element::stiffness_in(ty, &mesh.nodes, conn, &laws.stiffness(e), points.alone(e))
                .ok_or(FeError::BadElement(e))?;
        laws.add_inside(e, &mut ke);
        if !axes.is_empty() {
            turn_matrix(&mut ke, conn, axes);
        }
        let width = 3 * conn.len();
        for (a, &r) in conn.iter().enumerate() {
            for (b, &c) in conn.iter().enumerate() {
                let sum = &mut k.vals[graph.position(r, c)];
                for (i, s) in sum.iter_mut().enumerate() {
                    *s += ke[(3 * a + i / 3) * width + 3 * b + i % 3];
                }
            }
        }
    }
    Ok(k)
}
