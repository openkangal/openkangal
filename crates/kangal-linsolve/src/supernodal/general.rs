// SPDX-License-Identifier: AGPL-3.0-or-later
//! A factor `L U` of a matrix whose structure is symmetric and whose numbers
//! are not: of friction, of forces that follow, of turning parts. It stands
//! on the tree of the symmetric factor and keeps two blocks for each
//! supernode. Rows are exchanged inside the square on the diagonal alone, so
//! the structure stays; a pivot of nearly nothing is replaced, and solutions
//! are refined (`quadratic/shifted.rs`). Design:
//! `docs/design/simulation-core.md`, "Without symmetry".

use super::{Entries, Tree, NONE};
use crate::dense::Poll;
use crate::parallel::{self, Threads};
use crate::{DenseLu, SolveError};
use faer::{c64, Accum, MatMut, MatRef};

/// A pivot this small beside the largest number of the matrix is replaced.
const NOTHING: f64 = 1e-8;
/// Columns solved in one piece.
const COLUMNS: usize = 64;

/// The numbers of the factor.
pub(crate) struct General {
    /// By supernodes, as the values of the symmetric factor: below their
    /// squares `L`, and what stands right of them, `U`, turned round.
    low: Vec<c64>,
    up: Vec<c64>,
    squares: Vec<DenseLu>,
}

/// Puts the numbers of `a`, row and column `i` moved to `place[i]`, into the
/// blocks.
fn spread(tree: &Tree, a: Entries<c64>, place: &[usize], low: &mut [c64], up: &mut [c64]) {
    let m = a.pattern;
    for r in 0..m.nrows {
        for k in m.indptr[r]..m.indptr[r + 1] {
            let (p, q) = (place[r], place[m.indices[k] as usize]);
            let s = tree.owner[p.min(q)];
            let columns = tree.columns(s);
            let row = |r: usize| match r < columns.end {
                true => r - columns.start,
                false => columns.len() + tree.rows(s).partition_point(|&x| x < r),
            };
            let height = tree.height(s);
            // The square belongs to `low` as a whole.
            if q < columns.end {
                low[tree.at[s] + (q - columns.start) * height + row(p)] += a.values[k];
            } else {
                up[tree.at[s] + (p - columns.start) * height + row(q)] += a.values[k];
            }
        }
    }
}

/// The rows of `block` (by columns, `height` of them) from `first` on, turned
/// round: by columns, `width` numbers each.
fn turned(block: &[c64], height: usize, first: usize) -> Vec<c64> {
    let mut out = Vec::with_capacity(block.len() / height * (height - first));
    for r in first..height {
        out.extend(block.iter().skip(r).step_by(height));
    }
    out
}

/// And back.
fn turn_back(from: &[c64], block: &mut [c64], height: usize, first: usize) {
    let width = block.len() / height;
    for (r, row) in (first..height).zip(from.chunks_exact(width)) {
        for (to, v) in block.iter_mut().skip(r).step_by(height).zip(row) {
            *to = *v;
        }
    }
}

impl General {
    pub fn factor(
        tree: &Tree,
        a: Entries<c64>,
        place: &[usize],
        stopped: &dyn Fn() -> bool,
    ) -> Result<General, SolveError> {
        let bytes = tree.values().saturating_mul(2 * std::mem::size_of::<c64>());
        if bytes > kangal_limits::memory() {
            return Err(SolveError::TooLarge(bytes));
        }
        let count = tree.count();
        let mut low = vec![c64::default(); tree.values()];
        let mut up = low.clone();
        spread(tree, a, place, &mut low, &mut up);
        let largest = a.values.iter().map(|v| v.norm()).fold(0.0, f64::max);
        let least = NOTHING * largest;
        let mut squares = Vec::with_capacity(count);
        // The finished supernodes whose next row lies in each one, as a list
        // from `head` along `next`, and how many rows of them are used.
        let mut head = vec![NONE; count];
        let mut next = vec![NONE; count];
        let mut used = vec![0; count];
        let mut local = vec![0; tree.owner.len()];
        let mut update = Vec::new();
        let mut poll = Poll::new(stopped);
        for s in 0..count {
            let columns = tree.columns(s);
            let (width, height) = (columns.len(), tree.height(s));
            for (i, r) in columns
                .clone()
                .chain(tree.rows(s).iter().copied())
                .enumerate()
            {
                local[r] = i;
            }
            let (done_low, own_low) = low.split_at_mut(tree.at[s]);
            let (done_up, own_up) = up.split_at_mut(tree.at[s]);
            let own_low = &mut own_low[..width * height];
            let own_up = &mut own_up[..width * height];
            let mut d = head[s];
            while d != NONE {
                let following = next[d];
                let rows = tree.rows(d);
                let from = used[d];
                let to = from + rows[from..].partition_point(|&r| r < columns.end);
                let own = tree.columns(d).len();
                let block = tree.at[d]..tree.at[d + 1];
                let h = tree.height(d);
                let l = MatRef::from_column_major_slice(&done_low[block.clone()], h, own);
                let u = MatRef::from_column_major_slice(&done_up[block], h, own);
                let (w, high) = (to - from, rows.len() - from);
                poll.spend(2 * w * high * own)?;
                for (a, b, block, first) in [
                    (l, u, &mut *own_low, 0),
                    // The square is done with `low`.
                    (u, l, &mut *own_up, w),
                ] {
                    if first == high {
                        continue;
                    }
                    let high = high - first;
                    update.clear();
                    update.resize(high * w, c64::default());
                    parallel::product(
                        Threads::All,
                        MatMut::from_column_major_slice_mut(&mut update, high, w),
                        Accum::Replace,
                        a.submatrix(own + from + first, 0, high, own),
                        b.submatrix(own + from, 0, w, own).transpose(),
                        c64::ONE,
                    );
                    for (q, column) in update.chunks_exact(high).enumerate() {
                        let to = &mut block[(rows[from + q] - columns.start) * height..][..height];
                        for (r, v) in rows[from + first..].iter().zip(column) {
                            to[local[*r]] -= *v;
                        }
                    }
                }
                used[d] = to;
                if let Some(&r) = rows.get(to) {
                    let above = tree.owner[r];
                    (next[d], head[above]) = (head[above], d);
                }
                d = following;
            }
            let square = (own_low.chunks_exact(height))
                .flat_map(|column| column[..width].iter().copied())
                .collect();
            let square = DenseLu::factor_above(square, width, least, stopped)?;
            if height > width {
                poll.spend(width * width * (height - width))?;
                let mut left = turned(own_low, height, width);
                let mut right = turned(own_up, height, width);
                let pieces = left.chunks_mut(COLUMNS * width).collect();
                parallel::each(Threads::All, pieces, |x: &mut [c64]| {
                    square.solve_upper_transposed(x);
                });
                let pieces = right.chunks_mut(COLUMNS * width).collect();
                parallel::each(Threads::All, pieces, |x: &mut [c64]| {
                    square.solve_lower(x);
                });
                turn_back(&left, own_low, height, width);
                turn_back(&right, own_up, height, width);
                let above = tree.owner[tree.rows(s)[0]];
                (next[s], head[above]) = (head[above], s);
            }
            squares.push(square);
        }
        Ok(General { low, up, squares })
    }

    /// Solves `A x = b` in place, or `Aᵀ x = b` when `across`; `x` in the
    /// order of elimination.
    pub fn solve(&self, tree: &Tree, x: &mut [c64], across: bool) {
        let (first, second) = match across {
            false => (&self.low, &self.up),
            true => (&self.up, &self.low),
        };
        for (s, square) in self.squares.iter().enumerate() {
            let columns = tree.columns(s);
            let own = &mut x[columns.clone()];
            match across {
                false => square.solve_lower(own),
                true => square.solve_upper_transposed(own),
            }
            for (j, below) in columns.clone().zip(self.below(tree, first, s)) {
                let by = x[j];
                for (r, v) in tree.rows(s).iter().zip(below) {
                    x[*r] -= *v * by;
                }
            }
        }
        for (s, square) in self.squares.iter().enumerate().rev() {
            let columns = tree.columns(s);
            for (j, below) in columns.clone().zip(self.below(tree, second, s)) {
                let mut sum = c64::default();
                for (r, v) in tree.rows(s).iter().zip(below) {
                    sum += *v * x[*r];
                }
                x[j] -= sum;
            }
            let own = &mut x[columns];
            match across {
                false => square.solve_upper(own),
                true => square.solve_lower_transposed(own),
            }
        }
    }

    /// The columns of a block below its square.
    fn below<'a>(
        &self,
        tree: &Tree,
        block: &'a [c64],
        s: usize,
    ) -> impl Iterator<Item = &'a [c64]> {
        let width = tree.columns(s).len();
        let own = &block[tree.at[s]..tree.at[s + 1]];
        own.chunks_exact(tree.height(s))
            .map(move |column| &column[width..])
    }
}
