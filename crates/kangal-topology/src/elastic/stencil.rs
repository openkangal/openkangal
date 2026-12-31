// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a coarse grid: for every node 27 blocks of 3 × 3, one
//! for each node around it.

use super::grid::Lattice;
use super::stiffness::Matrix24;
use kangal_linsolve::{Coo, Csr};
use kangal_voxel::threads;

/// Numbers for a node.
const OWN: usize = 243;

pub(crate) struct Stencil {
    pub lattice: Lattice,
    /// For each row of nodes the 243 numbers one after the other, each for
    /// the whole row.
    values: Vec<f32>,
}

/// The place of the coupling from corner `a` to corner `b`.
fn block(a: usize, b: usize) -> usize {
    (0..3).fold(0, |n, axis| {
        let step = 1 + (b >> axis & 1) - (a >> axis & 1);
        n + step * 3usize.pow(axis as u32)
    })
}

impl Stencil {
    /// Puts the cubes together; `matrix` gives the stiffness of one, or
    /// `None` where it is empty.
    pub fn assemble(
        lattice: Lattice,
        matrix: impl Fn([usize; 3]) -> Option<Matrix24> + Sync,
    ) -> Stencil {
        let mut values = vec![0f32; OWN * lattice.node_count()];
        let nodes = lattice.nodes();
        let [nx, ny, _] = lattice.cubes;
        lattice.slabs(&mut values, OWN * lattice.layer(), |layers, out| {
            let base = layers.start;
            for k in layers {
                for (j, i) in (0..ny).flat_map(|j| (0..nx).map(move |i| (j, i))) {
                    let Some(m) = matrix([i, j, k]) else {
                        continue;
                    };
                    for a in 0..8 {
                        let [x, y, z] = Lattice::corner([i, j, k - base], a);
                        let row = OWN * nodes[0] * (y + nodes[1] * z) + x;
                        for b in 0..8 {
                            let at = row + 9 * block(a, b) * nodes[0];
                            for c in 0..3 {
                                for d in 0..3 {
                                    out[at + (3 * c + d) * nodes[0]] +=
                                        m[3 * a + c][3 * b + d] as f32;
                                }
                            }
                        }
                    }
                }
            }
        });
        Stencil { lattice, values }
    }

    /// `y = K x`.
    pub fn apply(&self, x: &[f32], y: &mut [f32]) {
        let [nx, ny, nz] = self.lattice.nodes();
        threads::pieces(y, 3 * nx * ny, |k, layer| {
            layer.fill(0.0);
            for j in 0..ny {
                let own = &self.values[OWN * nx * (j + ny * k)..][..OWN * nx];
                for n in 0..27 {
                    let (dx, dy, dz) = (n % 3, n / 3 % 3, n / 9);
                    let (jj, kk) = (j + dy, k + dz);
                    if jj == 0 || kk == 0 || jj > ny || kk > nz {
                        continue;
                    }
                    for (c, d) in (0..9).map(|m| (m / 3, m % 3)) {
                        let v = &own[(9 * n + 3 * c + d) * nx..][..nx];
                        let to = &mut layer[nx * (c * ny + j)..][..nx];
                        let from = &x[self.lattice.row(jj - 1, kk - 1, d)..][..nx];
                        match dx {
                            0 => product(&mut to[1..], &v[1..], &from[..nx - 1]),
                            1 => product(to, v, from),
                            _ => product(&mut to[..nx - 1], &v[..nx - 1], &from[1..]),
                        }
                    }
                }
            }
        });
    }

    pub fn diagonal(&self) -> Vec<f32> {
        let [nx, ny, nz] = self.lattice.nodes();
        let mut out = vec![0f32; self.lattice.size()];
        for k in 0..nz {
            for j in 0..ny {
                let own = &self.values[OWN * nx * (j + ny * k)..][..OWN * nx];
                for c in 0..3 {
                    let at = self.lattice.row(j, k, c);
                    out[at..at + nx].copy_from_slice(&own[(9 * 13 + 4 * c) * nx..][..nx]);
                }
            }
        }
        out
    }
}

fn product(to: &mut [f32], v: &[f32], from: &[f32]) {
    for ((o, v), x) in to.iter_mut().zip(v).zip(from) {
        *o += v * x;
    }
}

/// The stiffness of a small grid as a sparse matrix; displacements nothing
/// resists get a 1 on the diagonal.
pub(crate) fn sparse(lattice: Lattice, matrix: impl Fn([usize; 3]) -> Option<Matrix24>) -> Csr {
    let n = lattice.size();
    let mut coo = Coo::new(n, n);
    let mut own = vec![0.0; n];
    let [nx, ny, nz] = lattice.cubes;
    for e in 0..lattice.cube_count() {
        let at = [e % nx, e / nx % ny, e / (nx * ny)];
        debug_assert!(at[2] < nz);
        let Some(m) = matrix(at) else {
            continue;
        };
        let place = |r: usize| lattice.place(Lattice::corner(at, r / 3), r % 3);
        for (r, row) in m.iter().enumerate() {
            own[place(r)] += row[r];
            for (c, v) in row.iter().enumerate() {
                if *v != 0.0 {
                    coo.push(place(r), place(c), *v);
                }
            }
        }
    }
    for (r, d) in own.iter().enumerate() {
        if *d == 0.0 {
            coo.push(r, r, 1.0);
        }
    }
    coo.to_csr()
}
