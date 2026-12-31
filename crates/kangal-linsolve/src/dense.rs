// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cholesky for full matrices, in panels with parallel products: the blocks
//! of a sparse factor, and problems reduced to a few thousand unknowns.
//! Design: `docs/design/simulation-core.md`.

use crate::number::Number;
use crate::parallel::{self, Threads};
use crate::SolveError;
use faer::dyn_stack::MemBuffer;
use faer::linalg::cholesky::llt::factor::cholesky_in_place_scratch;
use faer::linalg::matmul::matmul;
use faer::linalg::triangular_solve::{
    solve_lower_triangular_in_place, solve_upper_triangular_in_place,
};
use faer::prelude::{Reborrow, ReborrowMut};
use faer::{Accum, MatMut, MatRef, Par};

/// Columns treated at once: large enough for the dense kernels, small enough
/// that one step on the widest supernode takes about a second.
pub(crate) const PANEL: usize = 128;
/// Multiplications between two questions to `stopped`.
const WORK: usize = 20_000_000;

/// Asks `stopped` once per [`WORK`].
pub(crate) struct Poll<'a> {
    pub stopped: &'a dyn Fn() -> bool,
    work: usize,
}

impl<'a> Poll<'a> {
    pub fn new(stopped: &'a dyn Fn() -> bool) -> Poll<'a> {
        Poll { stopped, work: 0 }
    }

    pub fn spend(&mut self, work: usize) -> Result<(), SolveError> {
        self.work = self.work.saturating_add(work);
        if self.work >= WORK {
            self.work = 0;
            if (self.stopped)() {
                return Err(SolveError::Stopped);
            }
        }
        Ok(())
    }
}

/// Factorises the top square of the first `ncols` columns of a block, stored
/// by columns of `nrows`, and solves the rows below with it. Pivots below
/// `least` count as nothing.
pub(crate) fn factor_columns<T: Number>(
    threads: Threads,
    block: &mut [T],
    nrows: usize,
    ncols: usize,
    least: f64,
    poll: &mut Poll,
) -> Result<(), SolveError> {
    let scratch = cholesky_in_place_scratch::<T>(PANEL, Par::Seq, Default::default());
    let mut buffer = MemBuffer::new(scratch);
    for p in (0..ncols).step_by(PANEL) {
        let w = (ncols - p).min(PANEL);
        poll.spend((nrows - p) * w * (p + w))?;
        let (left, right) = block.split_at_mut(p * nrows);
        let mut panel = MatMut::from_column_major_slice_mut(&mut right[..w * nrows], nrows, w)
            .subrows_mut(p, nrows - p);
        if p > 0 {
            let before = MatRef::from_column_major_slice(&*left, nrows, p).subrows(p, nrows - p);
            parallel::product(
                threads,
                panel.rb_mut(),
                Accum::Add,
                before,
                before.subrows(0, w).transpose(),
                -T::ONE,
            );
        }
        let (mut top, below) = panel.split_at_row_mut(w);
        T::factor_top(top.rb_mut(), least, &mut buffer)?;
        if below.nrows() > 0 {
            parallel::solve_lower(threads, top.rb(), below.transpose_mut());
        }
    }
    Ok(())
}

/// The factor of a full symmetric positive definite matrix.
pub struct DenseCholesky {
    size: usize,
    /// By columns; only the lower triangle counts.
    values: Vec<f64>,
}

impl DenseCholesky {
    /// Factorises the symmetric matrix `a` of `size` rows.
    pub fn factor(
        mut a: Vec<f64>,
        size: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<DenseCholesky, SolveError> {
        if a.len() != size * size {
            return Err(SolveError::Shape);
        }
        let mut poll = Poll::new(stopped);
        factor_columns(Threads::All, &mut a, size, size, 0.0, &mut poll)?;
        Ok(DenseCholesky { size, values: a })
    }

    fn lower(&self) -> MatRef<'_, f64> {
        MatRef::from_column_major_slice(&self.values, self.size, self.size)
    }

    /// Solves `A x = b` in place; `x` holds one right side after the other.
    pub fn solve(&self, x: &mut [f64]) {
        let sides = x.len() / self.size.max(1);
        let mut x = MatMut::from_column_major_slice_mut(x, self.size, sides);
        solve_lower_triangular_in_place(self.lower(), x.rb_mut(), Par::Seq);
        solve_upper_triangular_in_place(self.lower().transpose(), x, Par::Seq);
    }

    /// `A⁻¹`, a full symmetric matrix.
    pub fn inverse(self, stopped: &dyn Fn() -> bool) -> Result<Vec<f64>, SolveError> {
        let n = self.size;
        let l = self.lower();
        // The inverse of the factor, which is a lower triangle again.
        let mut half = vec![0.0; n * n];
        let pieces = half.chunks_mut(PANEL * n).enumerate().collect();
        // The first columns are the longest ones.
        let long = |(i, _): &(usize, &mut [f64])| usize::MAX - i;
        parallel::map_stoppable(pieces, long, stopped, |(i, columns), stopped| {
            if stopped() {
                return Err(SolveError::Stopped);
            }
            let (from, w) = (i * PANEL, columns.len() / n);
            (0..w).for_each(|c| columns[c * n + from + c] = 1.0);
            let columns = MatMut::from_column_major_slice_mut(columns, n, w);
            let left = n - from;
            let l = l.submatrix(from, from, left, left);
            solve_lower_triangular_in_place(l, columns.subrows_mut(from, left), Par::Seq);
            Ok(())
        })?;
        let mut out = self.values;
        out.fill(0.0);
        let half = MatRef::from_column_major_slice(&half, n, n);
        let pieces = out.chunks_mut(PANEL * n).enumerate().collect();
        parallel::map_stoppable(pieces, long, stopped, |(i, columns), stopped| {
            let (from, w) = (i * PANEL, columns.len() / n);
            let mut columns = MatMut::from_column_major_slice_mut(columns, n, w);
            for r in (from..n).step_by(PANEL) {
                if stopped() {
                    return Err(SolveError::Stopped);
                }
                let h = (n - r).min(PANEL);
                // Above row `r` the columns from `r` on are zero.
                matmul(
                    columns.rb_mut().subrows_mut(r, h),
                    Accum::Replace,
                    half.submatrix(r, r, n - r, h).transpose(),
                    half.submatrix(r, from, n - r, w),
                    1.0,
                    Par::Seq,
                );
            }
            Ok(())
        })?;
        for c in 0..n {
            for r in 0..c {
                out[c * n + r] = out[r * n + c];
            }
        }
        Ok(out)
    }
}

/// `y = A x` for a full symmetric matrix.
pub fn dense_product(a: &[f64], x: &[f64], y: &mut [f64]) {
    let n = x.len();
    parallel::product(
        Threads::All,
        MatMut::from_column_major_slice_mut(y, n, 1),
        Accum::Replace,
        // Symmetric, so rows are columns: each piece reads memory in a run.
        MatRef::from_row_major_slice(a, n, n),
        MatRef::from_column_major_slice(x, n, 1),
        1.0,
    );
}
