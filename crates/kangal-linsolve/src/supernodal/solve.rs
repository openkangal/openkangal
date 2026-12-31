// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solutions with a factor, for several right sides at once. The unknowns
//! are stored one after the other, each with its value for every side, so
//! the unknowns of a branch are one piece of memory. Design:
//! `docs/design/simulation-core.md`.

use super::Tree;
use crate::dense::PANEL;
use crate::number::Number;
use crate::parallel::{self, Threads};
use faer::linalg::triangular_solve::{
    solve_lower_triangular_in_place, solve_upper_triangular_in_place,
};
use faer::prelude::{Reborrow, ReborrowMut};
use faer::{Accum, MatMut, MatRef, Par};
use std::ops::Range;

/// Values of a factor from which on threads are worth their start.
const LARGE: usize = 1_000_000;

struct Solver<'a, T> {
    tree: &'a Tree,
    values: &'a [T],
    sides: usize,
    threads: Threads,
}

/// Solves in place; `x` in the order of elimination.
pub(crate) fn solve<T: Number>(tree: &Tree, values: &[T], x: &mut [T], sides: usize) {
    let one = Solver {
        tree,
        values,
        sides,
        threads: Threads::One,
    };
    let all = Solver {
        threads: Threads::All,
        ..one
    };
    let many = values.len() * sides >= LARGE;
    let threads = if many { Threads::All } else { Threads::One };

    // What each branch takes off the unknowns above it: its last supernode
    // has all their rows.
    let mut taken: Vec<Vec<T>> = (tree.branches.iter())
        .map(|b| vec![T::default(); tree.rows(b.end - 1).len() * sides])
        .collect();
    let pieces = split(tree, x, sides).into_iter().zip(&mut taken).collect();
    parallel::each(
        threads,
        pieces,
        |((b, own), above): ((&Range<usize>, _), _)| {
            one.forward(b.clone(), own, above);
        },
    );
    for (b, taken) in tree.branches.iter().zip(&taken) {
        for (r, t) in tree.rows(b.end - 1).iter().zip(taken.chunks_exact(sides)) {
            add(&mut x[r * sides..][..sides], t);
        }
    }
    all.top_forward(x);
    // The border takes no part.
    x[tree.inner * sides..].fill(T::default());
    all.top_backward(x);
    for (b, above) in tree.branches.iter().zip(&mut taken) {
        gather(x, tree.rows(b.end - 1), sides, above);
    }
    let pieces = split(tree, x, sides).into_iter().zip(&taken).collect();
    parallel::each(
        threads,
        pieces,
        |((b, own), above): ((&Range<usize>, _), _)| {
            one.backward(b.clone(), own, above);
        },
    );
}

/// The unknowns of each branch.
fn split<'t, 'x, T>(
    tree: &'t Tree,
    x: &'x mut [T],
    sides: usize,
) -> Vec<(&'t Range<usize>, &'x mut [T])> {
    let mut out = Vec::with_capacity(tree.branches.len());
    let (mut rest, mut passed) = (x, 0);
    for b in &tree.branches {
        let (first, last) = (tree.begin[b.start] * sides, tree.begin[b.end] * sides);
        let (_, after) = rest.split_at_mut(first - passed);
        let (own, after) = after.split_at_mut(last - first);
        out.push((b, own));
        (rest, passed) = (after, last);
    }
    out
}

fn add<T: Number>(to: &mut [T], what: &[T]) {
    to.iter_mut().zip(what).for_each(|(a, b)| *a += *b);
}

fn gather<T: Number>(x: &[T], rows: &[usize], sides: usize, out: &mut [T]) {
    for (r, out) in rows.iter().zip(out.chunks_exact_mut(sides)) {
        out.copy_from_slice(&x[r * sides..][..sides]);
    }
}

impl<T: Number> Solver<'_, T> {
    fn block(&self, s: usize) -> MatRef<'_, T> {
        let tree = self.tree;
        let own = &self.values[tree.at[s]..tree.at[s + 1]];
        MatRef::from_column_major_slice(own, tree.height(s), tree.columns(s).len())
    }

    /// Eliminates the supernodes of a branch. `x` are its unknowns, `above`
    /// collects what it adds to the rows of its last supernode.
    fn forward(&self, branch: Range<usize>, x: &mut [T], above: &mut [T]) {
        let (tree, sides) = (self.tree, self.sides);
        let (first, end) = (tree.begin[branch.start], tree.begin[branch.end]);
        let outside = tree.rows(branch.end - 1);
        let mut work = Vec::new();
        for s in branch {
            let (columns, rows) = (tree.columns(s), tree.rows(s));
            let own = (columns.start - first) * sides..(columns.end - first) * sides;
            work.clear();
            work.extend_from_slice(&x[own.clone()]);
            work.resize(tree.height(s) * sides, T::default());
            self.eliminate(s, &mut work);
            let (solved, more) = work.split_at(own.len());
            x[own].copy_from_slice(solved);
            let mut at = 0;
            for (&r, more) in rows.iter().zip(more.chunks_exact(sides)) {
                if r < end {
                    add(&mut x[(r - first) * sides..][..sides], more);
                } else {
                    while outside[at] != r {
                        at += 1;
                    }
                    add(&mut above[at * sides..][..sides], more);
                }
            }
        }
    }

    /// The other way round: `above` are the unknowns of the rows of the last
    /// supernode.
    fn backward(&self, branch: Range<usize>, x: &mut [T], above: &[T]) {
        let (tree, sides) = (self.tree, self.sides);
        let (first, end) = (tree.begin[branch.start], tree.begin[branch.end]);
        let outside = tree.rows(branch.end - 1);
        let mut work = Vec::new();
        for s in branch.rev() {
            let columns = tree.columns(s);
            let own = (columns.start - first) * sides..(columns.end - first) * sides;
            work.clear();
            work.extend_from_slice(&x[own.clone()]);
            let mut at = 0;
            for &r in tree.rows(s) {
                if r < end {
                    work.extend_from_slice(&x[(r - first) * sides..][..sides]);
                } else {
                    while outside[at] != r {
                        at += 1;
                    }
                    work.extend_from_slice(&above[at * sides..][..sides]);
                }
            }
            self.substitute(s, &mut work);
            x[own.clone()].copy_from_slice(&work[..own.len()]);
        }
    }

    fn top_forward(&self, x: &mut [T]) {
        let (tree, sides) = (self.tree, self.sides);
        let mut work = Vec::new();
        for &s in tree.top.iter().filter(|s| tree.width(**s) > 0) {
            let columns = tree.columns(s);
            let own = columns.start * sides..columns.end * sides;
            work.clear();
            work.extend_from_slice(&x[own.clone()]);
            work.resize(tree.height(s) * sides, T::default());
            self.eliminate(s, &mut work);
            let (solved, more) = work.split_at(own.len());
            x[own].copy_from_slice(solved);
            for (r, more) in tree.rows(s).iter().zip(more.chunks_exact(sides)) {
                add(&mut x[r * sides..][..sides], more);
            }
        }
    }

    fn top_backward(&self, x: &mut [T]) {
        let (tree, sides) = (self.tree, self.sides);
        let mut work = Vec::new();
        for &s in tree.top.iter().rev().filter(|s| tree.width(**s) > 0) {
            let columns = tree.columns(s);
            let own = columns.start * sides..columns.end * sides;
            work.resize(tree.height(s) * sides, T::default());
            work[..own.len()].copy_from_slice(&x[own.clone()]);
            gather(
                x,
                tree.rows(s),
                sides,
                &mut work[own.len()..tree.height(s) * sides],
            );
            self.substitute(s, &mut work[..tree.height(s) * sides]);
            x[own.clone()].copy_from_slice(&work[..own.len()]);
        }
    }

    /// Solves for the own rows of supernode `s` at the top of `work` and
    /// takes them off the others.
    fn eliminate(&self, s: usize, work: &mut [T]) {
        let (block, width) = (self.block(s), self.tree.width(s));
        for p in (0..width).step_by(PANEL) {
            let w = (width - p).min(PANEL);
            let (top, below) = work[p * self.sides..].split_at_mut(w * self.sides);
            let left = below.len() / self.sides;
            let mut top = MatMut::from_row_major_slice_mut(top, w, self.sides);
            solve_lower_triangular_in_place(block.submatrix(p, p, w, w), top.rb_mut(), Par::Seq);
            if left > 0 {
                parallel::product(
                    self.threads,
                    MatMut::from_row_major_slice_mut(below, left, self.sides),
                    Accum::Add,
                    block.submatrix(p + w, p, left, w),
                    top.rb(),
                    -T::ONE,
                );
            }
        }
    }

    /// The same with the transposed factor, from the others to the own ones.
    fn substitute(&self, s: usize, work: &mut [T]) {
        let (block, width) = (self.block(s), self.tree.width(s));
        for p in (0..width).step_by(PANEL).rev() {
            let w = (width - p).min(PANEL);
            let (top, below) = work[p * self.sides..].split_at_mut(w * self.sides);
            let left = below.len() / self.sides;
            let mut top = MatMut::from_row_major_slice_mut(top, w, self.sides);
            if left > 0 {
                parallel::product(
                    self.threads,
                    top.rb_mut(),
                    Accum::Add,
                    block.submatrix(p + w, p, left, w).transpose(),
                    MatRef::from_row_major_slice(&*below, left, self.sides),
                    -T::ONE,
                );
            }
            solve_upper_triangular_in_place(
                block.submatrix(p, p, w, w).transpose(),
                top.rb_mut(),
                Par::Seq,
            );
        }
    }
}
