// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which cubes hang together.

use crate::Dense;

/// Cubes joined over their faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    /// The part of every cube, counted from 1; 0: not in any.
    pub of: Vec<u32>,
    /// The number of cubes in part `n + 1`.
    pub sizes: Vec<usize>,
}

impl Parts {
    /// The part with the most cubes (the first of equals), counted from 1.
    pub fn largest(&self) -> Option<u32> {
        let most = self.sizes.iter().max()?;
        let at = self.sizes.iter().position(|s| s == most)?;
        Some(at as u32 + 1)
    }
}

/// The six neighbours of the cube at `index` that lie in the grid.
fn neighbours(dims: [usize; 3], index: usize) -> impl Iterator<Item = usize> {
    let [nx, ny, nz] = dims;
    let (i, j, k) = (index % nx, index / nx % ny, index / (nx * ny));
    let layer = nx * ny;
    [
        (i > 0).then(|| index - 1),
        (i + 1 < nx).then(|| index + 1),
        (j > 0).then(|| index - nx),
        (j + 1 < ny).then(|| index + nx),
        (k > 0).then(|| index - layer),
        (k + 1 < nz).then(|| index + layer),
    ]
    .into_iter()
    .flatten()
}

/// The parts of the cubes for which `solid` says so.
pub fn parts<T: Copy + Send + Sync>(grid: &Dense<T>, solid: impl Fn(T) -> bool) -> Parts {
    let values = grid.values();
    let mut of = vec![0u32; values.len()];
    let mut sizes = Vec::new();
    let mut stack = Vec::new();
    for start in 0..values.len() {
        if of[start] != 0 || !solid(values[start]) {
            continue;
        }
        let name = sizes.len() as u32 + 1;
        let mut size = 0;
        of[start] = name;
        stack.push(start);
        while let Some(at) = stack.pop() {
            size += 1;
            for n in neighbours(grid.frame().dims, at) {
                if of[n] == 0 && solid(values[n]) {
                    of[n] = name;
                    stack.push(n);
                }
            }
        }
        sizes.push(size);
    }
    Parts { of, sizes }
}
