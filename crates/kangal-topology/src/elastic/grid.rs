// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nodes of a grid of cubes and the order of their displacements.
//!
//! Displacements lie by layers of nodes: for layer `k` first all `x`, then
//! all `y`, then all `z`, each row by row. So a row of one direction is one
//! piece of memory, and a layer of nodes too.

use kangal_voxel::threads;

/// Cubes along x, y and z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lattice {
    pub cubes: [usize; 3],
}

/// Layers of cubes handed to a thread at once.
const SLAB: usize = 4;

impl Lattice {
    pub fn nodes(&self) -> [usize; 3] {
        self.cubes.map(|n| n + 1)
    }

    pub fn node_count(&self) -> usize {
        self.nodes().iter().product()
    }

    /// The number of displacements.
    pub fn size(&self) -> usize {
        3 * self.node_count()
    }

    pub fn cube_count(&self) -> usize {
        self.cubes.iter().product()
    }

    /// Nodes in a layer.
    pub fn layer(&self) -> usize {
        self.nodes()[0] * self.nodes()[1]
    }

    /// Where the row `(j, k)` of direction `c` begins.
    pub fn row(&self, j: usize, k: usize, c: usize) -> usize {
        self.layer() * (3 * k + c) + j * self.nodes()[0]
    }

    /// The displacement `c` of node `at`.
    pub fn place(&self, at: [usize; 3], c: usize) -> usize {
        self.row(at[1], at[2], c) + at[0]
    }

    /// The same for the node's number, x first, then y, then z.
    pub fn place_of(&self, node: usize, c: usize) -> usize {
        let layer = self.layer();
        layer * (3 * (node / layer) + c) + node % layer
    }

    /// The node at corner `a` of cube `at`.
    pub fn corner(at: [usize; 3], a: usize) -> [usize; 3] {
        [at[0] + (a & 1), at[1] + (a >> 1 & 1), at[2] + (a >> 2)]
    }

    /// Runs `f(layers of cubes, out)` for slabs of layers, where `out` begins
    /// at the first layer of nodes of the slab and holds `per_layer` values
    /// for every layer of nodes. Neighbours share a layer, so the even slabs
    /// come first, then the odd ones.
    pub fn slabs<T: Send>(
        &self,
        out: &mut [T],
        per_layer: usize,
        f: impl Fn(std::ops::Range<usize>, &mut [T]) + Sync,
    ) {
        let layers = self.cubes[2];
        for odd in 0..2 {
            let from = odd * SLAB * per_layer;
            if from >= out.len() {
                return;
            }
            threads::pieces(&mut out[from..], 2 * SLAB * per_layer, |n, piece| {
                let first = (2 * n + odd) * SLAB;
                if first < layers {
                    f(first..(first + SLAB).min(layers), piece);
                }
            });
        }
    }
}
