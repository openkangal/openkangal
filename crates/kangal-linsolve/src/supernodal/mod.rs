// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sparse Cholesky factor supernode by supernode: columns with the same
//! structure, stored as one dense block. `faer` gives the structure and the
//! dense kernels; the loops are ours because they have to be stoppable, run
//! the independent parts of the matrix at the same time, and end before the
//! last rows where a border is asked for. Design:
//! `docs/design/simulation-core.md`.
//!
//! * `lower.rs`: the matrix in the order of elimination.
//! * `factor.rs`: the numbers of the factor.
//! * `solve.rs`: solutions with it.
//! * `general.rs`: both for numbers without symmetry.

mod factor;
mod general;
mod lower;
mod solve;

pub(crate) use factor::{factor, remainder};
pub(crate) use general::General;
pub(crate) use lower::{Entries, Lower};
pub(crate) use solve::solve;

use crate::dense::PANEL;
use faer::sparse::linalg::cholesky::supernodal::SymbolicSupernodalCholesky;
use std::ops::Range;

const NONE: usize = usize::MAX;
/// A branch takes at most this part of the whole work, so that processors of
/// any number find enough of them.
const BRANCH: usize = 48;
/// Below this work (multiplications) there are no branches.
const LITTLE: usize = 20_000_000;

/// The structure of a factor. Supernodes and their columns are numbered in
/// the order of elimination.
pub(crate) struct Tree {
    /// The columns to eliminate; those after them are the border.
    pub inner: usize,
    /// The first column of each supernode, and the number of all columns.
    begin: Vec<usize>,
    row_ptr: Vec<usize>,
    rows: Vec<usize>,
    /// Where the block of each supernode begins in the values: one column
    /// after the other, its own rows and then those of `rows`.
    at: Vec<usize>,
    /// The supernode of each column.
    owner: Vec<usize>,
    /// Supernodes next to each other that need no other ones: these can be
    /// done at the same time.
    branches: Vec<Range<usize>>,
    /// The others, in order, after all branches.
    top: Vec<usize>,
}

impl Tree {
    pub fn new(symbolic: &SymbolicSupernodalCholesky<usize>, inner: usize) -> Tree {
        let count = symbolic.n_supernodes();
        let mut begin = symbolic.supernode_begin().to_vec();
        begin.push(symbolic.nrows());
        let mut owner = vec![0; symbolic.nrows()];
        let (mut row_ptr, mut rows) = (vec![0], Vec::new());
        for s in 0..count {
            owner[begin[s]..begin[s + 1]].fill(s);
            rows.extend_from_slice(symbolic.supernode(s).pattern());
            row_ptr.push(rows.len());
        }
        let mut out = Tree {
            inner,
            begin,
            row_ptr,
            rows,
            at: symbolic.col_ptr_for_val().to_vec(),
            owner,
            branches: Vec::new(),
            top: Vec::new(),
        };
        out.divide();
        out
    }

    /// The number of values.
    pub fn values(&self) -> usize {
        self.at[self.count()]
    }

    /// The number of values up to the last supernode with columns to
    /// eliminate: all that solutions need.
    pub fn values_inside(&self) -> usize {
        let border = self.begin.partition_point(|&b| b < self.inner);
        self.at[border.min(self.count())]
    }

    fn count(&self) -> usize {
        self.begin.len() - 1
    }

    fn columns(&self, s: usize) -> Range<usize> {
        self.begin[s]..self.begin[s + 1]
    }

    /// The rows of a supernode below its own.
    fn rows(&self, s: usize) -> &[usize] {
        &self.rows[self.row_ptr[s]..self.row_ptr[s + 1]]
    }

    /// The columns of a supernode that are eliminated.
    fn width(&self, s: usize) -> usize {
        self.begin[s + 1]
            .min(self.inner)
            .saturating_sub(self.begin[s])
    }

    /// The rows of a supernode with its own.
    fn height(&self, s: usize) -> usize {
        self.columns(s).len() + self.rows(s).len()
    }

    /// About the multiplications that make the whole factor.
    pub fn work_of_all(&self) -> usize {
        (0..self.count()).map(|s| self.work(s)).sum()
    }

    /// The multiplications that make the whole factor, counted column by
    /// column: what its time follows.
    pub fn multiplications(&self) -> f64 {
        (0..self.count())
            .map(|s| crate::made::work(self.width(s), self.height(s)))
            .sum()
    }

    /// About the multiplications that make supernode `s`.
    fn work(&self, s: usize) -> usize {
        self.columns(s).len() * self.height(s) * self.height(s)
    }

    /// Finds the branches.
    fn divide(&mut self) {
        let count = self.count();
        let mut work: Vec<usize> = (0..count).map(|s| self.work(s)).collect();
        let whole = work.iter().sum::<usize>();
        let limit = if whole < LITTLE { 0 } else { whole / BRANCH };
        // Of everything below a supernode with it: the first and how many.
        let mut first: Vec<usize> = (0..count).collect();
        let mut below = vec![1usize; count];
        let mut parent = vec![NONE; count];
        for s in 0..count {
            if let Some(&r) = self.rows(s).first() {
                let p = self.owner[r];
                parent[s] = p;
                work[p] += work[s];
                first[p] = first[p].min(first[s]);
                below[p] += below[s];
            }
        }
        let fits = |s: usize| {
            work[s] <= limit && self.begin[s + 1] <= self.inner && below[s] == s + 1 - first[s]
        };
        // The highest that fit: nothing above them does.
        let mut within = vec![false; count];
        let mut branches: Vec<Range<usize>> = Vec::new();
        for s in (0..count).rev() {
            let above = parent[s] != NONE && within[parent[s]];
            within[s] = above || fits(s);
            if within[s] && !above {
                branches.push(first[s]..s + 1);
            }
        }
        branches.reverse();
        let mut next = 0;
        for b in &branches {
            self.top.extend(next..b.start);
            next = b.end;
        }
        self.top.extend(next..count);
        self.branches = branches;
    }
}
