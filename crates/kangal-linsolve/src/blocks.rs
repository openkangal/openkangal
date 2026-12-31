// SPDX-License-Identifier: AGPL-3.0-or-later
//! A square sparse matrix of 3 x 3 blocks, one for each pair of nodes that
//! share an element: a third of the memory of single entries with their
//! indices, and quicker to multiply with. Design:
//! `docs/design/simulation-core.md`.

use crate::parallel::{self, Threads};
use crate::pcg::Operator;
use crate::Csr;

/// Blocks multiplied on one thread at a time.
const WORK: usize = 300_000;

/// A 3 x 3 block, row-major.
pub type Block = [f64; 9];

/// `b x`.
pub(crate) fn times(b: &Block, x: &[f64]) -> [f64; 3] {
    [0, 3, 6].map(|r| b[r] * x[0] + b[r + 1] * x[1] + b[r + 2] * x[2])
}

/// `bᵀ x`.
pub(crate) fn times_transposed(b: &Block, x: &[f64]) -> [f64; 3] {
    [0, 1, 2].map(|c| b[c] * x[0] + b[c + 3] * x[1] + b[c + 6] * x[2])
}

/// Compressed rows of blocks; the columns of a row rise.
#[derive(Clone, Debug)]
pub struct BlockCsr {
    pub indptr: Vec<usize>,
    pub indices: Vec<u32>,
    pub vals: Vec<Block>,
}

impl BlockCsr {
    /// A zero matrix of the given structure. The columns of each row rise
    /// and include the diagonal.
    pub fn zero(indptr: Vec<usize>, indices: Vec<u32>) -> BlockCsr {
        let vals = vec![[0.0; 9]; indices.len()];
        BlockCsr {
            indptr,
            indices,
            vals,
        }
    }

    /// The number of block rows.
    pub fn rows(&self) -> usize {
        self.indptr.len() - 1
    }

    /// Where block `(r, c)` is stored.
    pub fn position(&self, r: usize, c: usize) -> Option<usize> {
        let row = self.indptr[r]..self.indptr[r + 1];
        let k = self.indices[row.clone()].binary_search(&(c as u32)).ok()?;
        Some(row.start + k)
    }

    /// Replaces the equations of the `held` unknowns by `x = 0`, on both
    /// sides, so the matrix stays symmetric.
    pub fn hold(&mut self, held: &[bool]) {
        for r in 0..self.rows() {
            for k in self.indptr[r]..self.indptr[r + 1] {
                let c = self.indices[k] as usize;
                for (e, v) in self.vals[k].iter_mut().enumerate() {
                    let (i, j) = (3 * r + e / 3, 3 * c + e % 3);
                    if held[i] || held[j] {
                        *v = f64::from(u8::from(i == j));
                    }
                }
            }
        }
    }

    /// The lower triangle of the unknowns with an `index` (rising, from 0;
    /// `None` leaves the unknown out).
    pub fn lower(&self, index: &[Option<u32>]) -> Csr {
        let mut out = Csr {
            nrows: 0,
            ncols: 0,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for (row, of_row) in index.iter().enumerate() {
            let Some(at) = *of_row else {
                continue;
            };
            let (r, i) = (row / 3, row % 3);
            for k in self.indptr[r]..self.indptr[r + 1] {
                for j in 0..3 {
                    match index[3 * self.indices[k] as usize + j] {
                        Some(c) if c <= at => {
                            out.indices.push(c);
                            out.vals.push(self.vals[k][3 * i + j]);
                        }
                        _ => {}
                    }
                }
            }
            out.indptr.push(out.indices.len());
            out.nrows += 1;
        }
        out.ncols = out.nrows;
        out
    }
}

impl Operator for BlockCsr {
    fn size(&self) -> usize {
        3 * self.rows()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        // As many rows as are worth the start of a thread.
        let in_row = self.vals.len().div_ceil(self.rows().max(1));
        let rows = (WORK / in_row.max(1)).max(1);
        let pieces = y.chunks_mut(3 * rows).enumerate().collect();
        parallel::each(Threads::All, pieces, |(piece, y): (usize, &mut [f64])| {
            self.apply_rows(piece * rows, x, y);
        });
    }
}

impl BlockCsr {
    /// The rows from `first` on that fill `y`.
    fn apply_rows(&self, first: usize, x: &[f64], y: &mut [f64]) {
        for (r, out) in (first..).zip(y.chunks_exact_mut(3)) {
            let mut s = [0.0; 3];
            for k in self.indptr[r]..self.indptr[r + 1] {
                let v = times(&self.vals[k], &x[3 * self.indices[k] as usize..]);
                for i in 0..3 {
                    s[i] += v[i];
                }
            }
            out.copy_from_slice(&s);
        }
    }
}
