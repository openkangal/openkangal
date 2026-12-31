// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a factor, left-looking: a supernode collects the updates of
//! the finished ones below it in the elimination tree, then is factorised as
//! a dense matrix. The branches of the tree are done at the same time, what
//! is above them one after the other with parallel products. Design:
//! `docs/design/simulation-core.md`.

use super::{Lower, Tree, NONE, PANEL};
use crate::dense::{factor_columns, Poll};
use crate::number::Number;
use crate::parallel::{self, Threads, PIECE};
use crate::SolveError;
use faer::linalg::matmul::matmul;
use faer::{Accum, MatMut, MatRef, Par};
use std::ops::Range;

/// The columns of a supernode are shared out in at most about this many
/// pieces.
const SHARES: usize = 32;
/// A pivot this small beside the largest number of the matrix is nothing: of
/// the order of the square root of the machine precision, so that what comes
/// out is still good to half of the digits and can be refined.
const NOTHING: f64 = 1e-9;

/// The finished supernodes whose next row lies in a supernode, as a list for
/// each of them from `head` along `next`, and how many rows of every finished
/// one are used. All by the number less `first`.
struct Waiting {
    first: usize,
    head: Vec<usize>,
    next: Vec<usize>,
    used: Vec<usize>,
}

impl Waiting {
    fn new(supernodes: Range<usize>) -> Waiting {
        let count = supernodes.len();
        Waiting {
            first: supernodes.start,
            head: vec![NONE; count],
            next: vec![NONE; count],
            used: vec![0; count],
        }
    }

    /// Puts `d`, of which `used` rows are done, where its next row waits. In
    /// a branch what lies above it is left for later.
    fn put(&mut self, tree: &Tree, d: usize, used: usize) {
        self.used[d - self.first] = used;
        if let Some(&r) = tree.rows(d).get(used) {
            let s = tree.owner[r] - self.first;
            if s < self.head.len() {
                self.next[d - self.first] = self.head[s];
                self.head[s] = d;
            }
        }
    }
}

/// Rows `which` of a finished supernode lie in the one at work.
struct Source<'a, T> {
    /// Its rows below its own, and its values there.
    rows: &'a [usize],
    values: MatRef<'a, T>,
    which: Range<usize>,
}

/// Makes supernodes one at a time.
struct Maker<'a, T> {
    tree: &'a Tree,
    a: &'a Lower<T>,
    /// Pivots below this count as nothing.
    least: f64,
    /// Where a row lies in the block at work.
    local: Vec<usize>,
    /// Products of one supernode, kept to spare the allocation.
    update: Vec<T>,
    threads: Threads,
    poll: Poll<'a>,
}

impl<'a, T: Number> Maker<'a, T> {
    fn new(
        tree: &'a Tree,
        a: &'a Lower<T>,
        least: f64,
        threads: Threads,
        stopped: &'a dyn Fn() -> bool,
    ) -> Maker<'a, T> {
        Maker {
            tree,
            a,
            least,
            local: vec![0; tree.owner.len()],
            update: Vec::new(),
            threads,
            poll: Poll::new(stopped),
        }
    }

    /// Makes supernode `s`. `values` are those of supernode `waiting.first`
    /// and all after it, at least up to `s`.
    fn make(
        &mut self,
        s: usize,
        values: &mut [T],
        waiting: &mut Waiting,
    ) -> Result<(), SolveError> {
        let tree = self.tree;
        let base = tree.at[waiting.first];
        let columns = tree.columns(s);
        let (first, ncols) = (columns.start, columns.len());
        let nrows = tree.height(s);
        for (i, place) in self.local[columns.clone()].iter_mut().enumerate() {
            *place = i;
        }
        for (i, &r) in tree.rows(s).iter().enumerate() {
            self.local[r] = ncols + i;
        }
        let (finished, rest) = values.split_at_mut(tree.at[s] - base);
        let block = &mut rest[..nrows * ncols];
        for j in columns.clone() {
            for k in self.a.ptr[j]..self.a.ptr[j + 1] {
                block[(j - first) * nrows + self.local[self.a.rows[k]]] += self.a.vals[k];
            }
        }
        let mut sources = Vec::new();
        let mut d = waiting.head[s - waiting.first];
        while d != NONE {
            let following = waiting.next[d - waiting.first];
            let from = waiting.used[d - waiting.first];
            let rows = tree.rows(d);
            let to = from + rows[from..].partition_point(|&r| r < columns.end);
            let own = tree.columns(d).len();
            let block = &finished[tree.at[d] - base..tree.at[d + 1] - base];
            let block = MatRef::from_column_major_slice(block, own + rows.len(), own);
            sources.push(Source {
                rows,
                values: block.submatrix(own, 0, rows.len(), tree.width(d)),
                which: from..to,
            });
            waiting.put(tree, d, to);
            d = following;
        }
        self.collect(&sources, block, nrows, first)?;
        let width = tree.width(s);
        factor_columns(
            self.threads,
            block,
            nrows,
            width,
            self.least,
            &mut self.poll,
        )?;
        if width < ncols {
            self.border(block, nrows, width)?;
        }
        if width > 0 {
            waiting.put(tree, s, 0);
        }
        Ok(())
    }

    /// Takes the products of all `sources` off `block`, whose first column
    /// is `first`; each thread some of the columns, so none waits for
    /// another one.
    fn collect(
        &mut self,
        sources: &[Source<T>],
        block: &mut [T],
        nrows: usize,
        first: usize,
    ) -> Result<(), SolveError> {
        let of = |s: &Source<T>| s.which.len() * (s.rows.len() - s.which.start) * s.values.ncols();
        let work: usize = sources.iter().map(of).sum();
        let ncols = block.len() / nrows;
        let local = &self.local;
        if self.threads == Threads::One || work < 2 * PIECE {
            self.poll.spend(work)?;
            let never = || false;
            for (i, columns) in block.chunks_mut(PANEL * nrows).enumerate() {
                let from = first + i * PANEL;
                take(
                    sources,
                    columns,
                    nrows,
                    from,
                    local,
                    &mut self.update,
                    &never,
                )?;
            }
            return Ok(());
        }
        let wide = (ncols / (work / PIECE).min(SHARES))
            .max(1)
            .next_multiple_of(16)
            .min(PANEL);
        let pieces = block.chunks_mut(wide * nrows).enumerate().collect();
        parallel::map_stoppable(
            pieces,
            // The first columns have the most rows below them.
            |(i, _)| ncols - i,
            self.poll.stopped,
            |(i, columns), stopped| {
                let mut update = Vec::new();
                take(
                    sources,
                    columns,
                    nrows,
                    first + i * wide,
                    local,
                    &mut update,
                    stopped,
                )
            },
        )?;
        Ok(())
    }

    /// Takes the products of the first `width` columns of a block off its
    /// other ones, which belong to the border.
    fn border(&mut self, block: &mut [T], nrows: usize, width: usize) -> Result<(), SolveError> {
        let (left, right) = block.split_at_mut(width * nrows);
        let done = MatRef::from_column_major_slice(&*left, nrows, width);
        for (i, panel) in right.chunks_mut(PANEL * nrows).enumerate() {
            let (p, w) = (width + i * PANEL, panel.len() / nrows);
            self.poll.spend((nrows - p) * w * width)?;
            parallel::product(
                self.threads,
                MatMut::from_column_major_slice_mut(panel, nrows, w).subrows_mut(p, nrows - p),
                Accum::Add,
                done.subrows(p, nrows - p),
                done.subrows(p, w).transpose(),
                -T::ONE,
            );
        }
        Ok(())
    }
}

/// Takes the products of `sources` off some columns of a block, the first of
/// them `first`. `local`: where a row lies in the block.
fn take<T: Number>(
    sources: &[Source<T>],
    columns: &mut [T],
    nrows: usize,
    first: usize,
    local: &[usize],
    update: &mut Vec<T>,
    stopped: &dyn Fn() -> bool,
) -> Result<(), SolveError> {
    let end = first + columns.len() / nrows;
    let mut poll = Poll::new(stopped);
    for source in sources {
        let rows = source.rows;
        let mine = &rows[source.which.clone()];
        let from = source.which.start + mine.partition_point(|&r| r < first);
        let to = source.which.start + mine.partition_point(|&r| r < end);
        if from == to {
            continue;
        }
        let (w, h) = (to - from, rows.len() - from);
        poll.spend(h * w * source.values.ncols())?;
        if update.len() < h * w {
            update.resize(h * w, T::default());
        }
        matmul(
            MatMut::from_column_major_slice_mut(&mut update[..h * w], h, w),
            Accum::Replace,
            source.values.subrows(from, h),
            source.values.subrows(from, w).transpose(),
            T::ONE,
            Par::Seq,
        );
        for q in 0..w {
            let column = &mut columns[(rows[from + q] - first) * nrows..][..nrows];
            let update = &update[q * h..(q + 1) * h];
            for (r, u) in rows[from + q..].iter().zip(&update[q..]) {
                column[local[*r]] -= *u;
            }
        }
    }
    Ok(())
}

/// Fills `values` (all zero before) with the factor of `a`. The columns of
/// the border get what is left of them.
pub(crate) fn factor<T: Number>(
    tree: &Tree,
    a: &Lower<T>,
    values: &mut [T],
    stopped: &dyn Fn() -> bool,
) -> Result<(), SolveError> {
    let largest = a.vals.iter().map(|v| v.magnitude()).fold(0.0, f64::max);
    let least = NOTHING * largest;
    let mut pieces = Vec::with_capacity(tree.branches.len());
    let (mut rest, mut passed) = (&mut *values, 0);
    for b in &tree.branches {
        let (_, after) = rest.split_at_mut(tree.at[b.start] - passed);
        let (own, after) = after.split_at_mut(tree.at[b.end] - tree.at[b.start]);
        pieces.push((b, own));
        (rest, passed) = (after, tree.at[b.end]);
    }
    let work = |b: &Range<usize>| b.clone().map(|s| tree.work(s)).sum();
    let used = parallel::map_stoppable(
        pieces,
        |(b, _)| work(b),
        stopped,
        |(b, own), stopped| {
            let mut maker = Maker::new(tree, a, least, Threads::One, stopped);
            let mut waiting = Waiting::new((*b).clone());
            for s in (*b).clone() {
                maker.make(s, own, &mut waiting)?;
            }
            Ok(waiting.used)
        },
    )?;
    let mut waiting = Waiting::new(0..tree.count());
    for (b, used) in tree.branches.iter().zip(used) {
        for (d, used) in b.clone().zip(used) {
            waiting.put(tree, d, used);
        }
    }
    let mut maker = Maker::new(tree, a, least, Threads::All, stopped);
    for &s in &tree.top {
        maker.make(s, values, &mut waiting)?;
    }
    Ok(())
}

/// What is left of the border: a full symmetric matrix.
pub(crate) fn remainder(tree: &Tree, values: &[f64]) -> Vec<f64> {
    let count = tree.owner.len() - tree.inner;
    let mut out = vec![0.0; count * count];
    for j in tree.inner..tree.owner.len() {
        let s = tree.owner[j];
        let (columns, height) = (tree.columns(s), tree.height(s));
        let column = &values[tree.at[s] + (j - columns.start) * height..][..height];
        let rows = columns.clone().chain(tree.rows(s).iter().copied());
        for (r, v) in rows.zip(column).filter(|e| e.0 >= j) {
            let (r, c) = (r - tree.inner, j - tree.inner);
            out[r * count + c] = *v;
            out[c * count + r] = *v;
        }
    }
    out
}
