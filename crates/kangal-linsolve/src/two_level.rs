// SPDX-License-Identifier: AGPL-3.0-or-later
//! A two-level preconditioner for elements with mid-side nodes: block
//! Gauss-Seidel sweeps over all nodes and an exact solution on the coarse
//! space the caller gives (for parabolic elements, the linear functions of
//! the corner nodes). One application is a forward sweep, the coarse
//! correction and a backward sweep, so it is symmetric.
//!
//! Why it converges on thin parts: `docs/design/simulation-core.md`,
//! "Iterative solution".

use crate::blocks::{times, times_transposed};
use crate::{Analysis, Block, BlockCsr, Cholesky, Csr, Preconditioner, SolveError};

/// How the unknowns of the coarse nodes give those of the fine ones: for
/// each fine node the coarse nodes it depends on, each with a block.
#[derive(Clone, Debug)]
pub struct Prolongation {
    coarse: usize,
    ptr: Vec<usize>,
    cols: Vec<u32>,
    blocks: Vec<Block>,
}

impl Prolongation {
    /// No fine nodes yet, `coarse` coarse ones.
    pub fn new(coarse: usize) -> Prolongation {
        Prolongation {
            coarse,
            ptr: vec![0],
            cols: Vec::new(),
            blocks: Vec::new(),
        }
    }

    /// Adds the next fine node.
    pub fn push(&mut self, row: impl IntoIterator<Item = (u32, Block)>) {
        for (c, b) in row {
            self.cols.push(c);
            self.blocks.push(b);
        }
        self.ptr.push(self.cols.len());
    }

    /// The number of coarse nodes.
    pub fn coarse(&self) -> usize {
        self.coarse
    }

    /// The number of fine nodes.
    pub fn rows(&self) -> usize {
        self.ptr.len() - 1
    }

    /// The coarse nodes that move fine node `i`.
    pub fn row(&self, i: usize) -> impl Iterator<Item = (usize, &Block)> {
        (self.ptr[i]..self.ptr[i + 1]).map(|k| (self.cols[k] as usize, &self.blocks[k]))
    }

    /// Numbers the coarse unknowns that move anything.
    fn unknowns(&self) -> Vec<Option<u32>> {
        let mut used = vec![false; 3 * self.coarse];
        for (c, b) in self.cols.iter().zip(&self.blocks) {
            for (e, v) in b.iter().enumerate() {
                used[3 * *c as usize + e % 3] |= *v != 0.0;
            }
        }
        let mut count = 0;
        used.into_iter()
            .map(|u| {
                u.then(|| {
                    count += 1;
                    count - 1
                })
            })
            .collect()
    }

    /// The lower triangle of `Pᵀ A P` over the coarse unknowns `index`.
    fn galerkin(
        &self,
        a: &BlockCsr,
        index: &[Option<u32>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Csr, SolveError> {
        // The fine nodes of each coarse one.
        let mut start = vec![0usize; self.coarse + 1];
        for &c in &self.cols {
            start[c as usize + 1] += 1;
        }
        for i in 0..self.coarse {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut fine = vec![(0u32, 0usize); self.cols.len()];
        for i in 0..self.ptr.len() - 1 {
            for k in self.ptr[i]..self.ptr[i + 1] {
                let c = self.cols[k] as usize;
                fine[fill[c]] = (i as u32, k);
                fill[c] += 1;
            }
        }
        let count = index.iter().flatten().count();
        let mut out = Csr {
            nrows: count,
            ncols: count,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        const EMPTY: u32 = u32::MAX;
        let mut slot = vec![EMPTY; self.coarse];
        let mut row: Vec<(usize, Block)> = Vec::new();
        for c in 0..self.coarse {
            if c % 256 == 0 && stopped() {
                return Err(SolveError::Stopped);
            }
            for &(i, k) in &fine[start[c]..start[c + 1]] {
                let i = i as usize;
                for at in a.indptr[i]..a.indptr[i + 1] {
                    let left = product_transposed(&self.blocks[k], &a.vals[at]);
                    for (d, right) in self.row(a.indices[at] as usize) {
                        if d > c {
                            continue;
                        }
                        if slot[d] == EMPTY {
                            slot[d] = row.len() as u32;
                            row.push((d, [0.0; 9]));
                        }
                        let sum = &mut row[slot[d] as usize].1;
                        for (s, v) in sum.iter_mut().zip(product(&left, right)) {
                            *s += v;
                        }
                    }
                }
            }
            for (d, _) in &row {
                slot[*d] = EMPTY;
            }
            row.sort_unstable_by_key(|r| r.0);
            for i in 0..3 {
                let Some(at) = index[3 * c + i] else {
                    continue;
                };
                for (d, b) in &row {
                    for j in 0..3 {
                        match index[3 * d + j] {
                            Some(to) if to <= at => {
                                out.indices.push(to);
                                out.vals.push(b[3 * i + j]);
                            }
                            _ => {}
                        }
                    }
                }
                out.indptr.push(out.indices.len());
            }
            row.clear();
        }
        Ok(out)
    }
}

/// `a b`.
fn product(a: &Block, b: &Block) -> Block {
    std::array::from_fn(|e| {
        let (i, j) = (e / 3, e % 3);
        a[3 * i] * b[j] + a[3 * i + 1] * b[3 + j] + a[3 * i + 2] * b[6 + j]
    })
}

/// `aᵀ b`.
fn product_transposed(a: &Block, b: &Block) -> Block {
    std::array::from_fn(|e| {
        let (i, j) = (e / 3, e % 3);
        a[i] * b[j] + a[3 + i] * b[3 + j] + a[6 + i] * b[6 + j]
    })
}

/// The inverse of a symmetric positive definite block.
fn inverse(b: &Block) -> Option<Block> {
    let c = |i: usize, j: usize, k: usize, l: usize| b[i] * b[j] - b[k] * b[l];
    let adjoint = [
        c(4, 8, 5, 7),
        c(2, 7, 1, 8),
        c(1, 5, 2, 4),
        c(5, 6, 3, 8),
        c(0, 8, 2, 6),
        c(2, 3, 0, 5),
        c(3, 7, 4, 6),
        c(1, 6, 0, 7),
        c(0, 4, 1, 3),
    ];
    let det = b[0] * adjoint[0] + b[1] * adjoint[3] + b[2] * adjoint[6];
    let good = b[0] > 0.0 && adjoint[8] > 0.0 && det > 0.0 && det.is_finite();
    good.then(|| adjoint.map(|v| v / det))
}

/// The preconditioner of one matrix. It does not hold the matrix: see
/// [`TwoLevel::of`].
pub struct TwoLevel {
    inverse: Vec<Block>,
    prolongation: Prolongation,
    index: Vec<Option<u32>>,
    coarse: Cholesky,
}

impl TwoLevel {
    /// Prepares the preconditioner of `a`: inverts the diagonal blocks and
    /// factorises the matrix of the coarse space, whose factor may take
    /// `memory` bytes.
    pub fn new(
        a: &BlockCsr,
        prolongation: Prolongation,
        memory: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<TwoLevel, SolveError> {
        if prolongation.ptr.len() != a.rows() + 1 {
            return Err(SolveError::Shape);
        }
        let diagonal = (0..a.rows()).map(|r| inverse(&a.vals[a.position(r, r)?]));
        let inverse: Option<Vec<Block>> = diagonal.collect();
        let inverse = inverse.ok_or(SolveError::BadDiagonal)?;
        let index = prolongation.unknowns();
        let matrix = prolongation.galerkin(a, &index, stopped)?;
        let analysis = Analysis::of(&matrix)?;
        if analysis.bytes() > memory {
            return Err(SolveError::TooLarge(analysis.bytes()));
        }
        Ok(TwoLevel {
            inverse,
            coarse: analysis.factor(&matrix, stopped)?,
            prolongation,
            index,
        })
    }

    /// The preconditioner with the matrix it was made of.
    pub fn of<'a>(&'a self, a: &'a BlockCsr) -> impl Preconditioner + 'a {
        Bound { a, levels: self }
    }
}

struct Bound<'a> {
    a: &'a BlockCsr,
    levels: &'a TwoLevel,
}

impl Bound<'_> {
    /// `r` less the blocks of row `i` in `range`, but for the diagonal,
    /// times `z`.
    fn rest(&self, i: usize, r: &[f64], z: &[f64], range: std::ops::Range<usize>) -> [f64; 3] {
        let mut t = [r[3 * i], r[3 * i + 1], r[3 * i + 2]];
        for k in range {
            let c = self.a.indices[k] as usize;
            if c != i {
                let v = times(&self.a.vals[k], &z[3 * c..]);
                for e in 0..3 {
                    t[e] -= v[e];
                }
            }
        }
        t
    }
}

impl Preconditioner for Bound<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        let (a, l) = (self.a, self.levels);
        let nodes = a.rows();
        // Where the blocks right of the diagonal start in each row.
        let after = |i: usize| {
            let row = a.indptr[i]..a.indptr[i + 1];
            row.start + a.indices[row].partition_point(|&c| c as usize <= i)
        };
        // Forward sweep from zero: only the blocks left of the diagonal count.
        for i in 0..nodes {
            let t = self.rest(i, r, z, a.indptr[i]..after(i));
            z[3 * i..3 * i + 3].copy_from_slice(&times(&l.inverse[i], &t));
        }
        // What the sweep left over are the blocks right of the diagonal.
        let mut sum = vec![0.0; 3 * l.prolongation.coarse];
        for i in 0..nodes {
            let mut t = [0.0; 3];
            for k in after(i)..a.indptr[i + 1] {
                let v = times(&a.vals[k], &z[3 * a.indices[k] as usize..]);
                for e in 0..3 {
                    t[e] -= v[e];
                }
            }
            for (c, b) in l.prolongation.row(i) {
                let v = times_transposed(b, &t);
                for e in 0..3 {
                    sum[3 * c + e] += v[e];
                }
            }
        }
        let numbered = |i: usize| l.index[i].map(|_| sum[i]);
        let b: Vec<f64> = (0..sum.len()).filter_map(numbered).collect();
        let x = l.coarse.solve(&b).expect("one value per coarse unknown");
        for (s, at) in sum.iter_mut().zip(&l.index) {
            *s = at.map_or(0.0, |at| x[at as usize]);
        }
        for i in 0..nodes {
            for (c, b) in l.prolongation.row(i) {
                let v = times(b, &sum[3 * c..]);
                for e in 0..3 {
                    z[3 * i + e] += v[e];
                }
            }
        }
        for i in (0..nodes).rev() {
            let t = self.rest(i, r, z, a.indptr[i]..a.indptr[i + 1]);
            z[3 * i..3 * i + 3].copy_from_slice(&times(&l.inverse[i], &t));
        }
    }
}
