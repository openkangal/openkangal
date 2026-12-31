// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sparse matrices of small blocks of any shape, and the products that make a
//! coarser system. Design: `docs/design/card.md`.

use kangal_linsolve::in_parallel;
use std::ops::Range;

/// A block, by rows.
pub type Block<const R: usize, const C: usize> = [[f64; C]; R];

/// Compressed rows of blocks; the columns of a row rise.
#[derive(Clone, Debug)]
pub struct Sparse<const R: usize, const C: usize> {
    pub columns: usize,
    pub start: Vec<usize>,
    pub index: Vec<u32>,
    pub values: Vec<Block<R, C>>,
}

/// A square matrix that is read by rows, stored or not.
pub trait Rows<const N: usize>: Sync {
    fn rows(&self) -> usize;
    fn row(&self, i: usize) -> impl Iterator<Item = (usize, Block<N, N>)>;
    /// Blocks in row `i`.
    fn length(&self, i: usize) -> usize;
}

impl<const N: usize> Rows<N> for Sparse<N, N> {
    fn rows(&self) -> usize {
        self.start.len() - 1
    }
    fn row(&self, i: usize) -> impl Iterator<Item = (usize, Block<N, N>)> {
        self.entries(i).map(|(c, b)| (c, *b))
    }
    fn length(&self, i: usize) -> usize {
        self.start[i + 1] - self.start[i]
    }
}

pub fn add<const R: usize, const C: usize>(to: &mut Block<R, C>, b: &Block<R, C>, factor: f64) {
    for (to, b) in to.iter_mut().zip(b) {
        for (to, b) in to.iter_mut().zip(b) {
            *to += factor * b;
        }
    }
}

/// `to += a b`
#[inline]
pub fn add_product<const R: usize, const K: usize, const C: usize>(
    to: &mut Block<R, C>,
    a: &Block<R, K>,
    b: &Block<K, C>,
) {
    for (to, a) in to.iter_mut().zip(a) {
        for (a, b) in a.iter().zip(b) {
            for (to, b) in to.iter_mut().zip(b) {
                *to += a * b;
            }
        }
    }
}

pub fn product<const R: usize, const K: usize, const C: usize>(
    a: &Block<R, K>,
    b: &Block<K, C>,
) -> Block<R, C> {
    let mut out = [[0.0; C]; R];
    add_product(&mut out, a, b);
    out
}

pub fn transposed<const R: usize, const C: usize>(b: &Block<R, C>) -> Block<C, R> {
    std::array::from_fn(|r| std::array::from_fn(|c| b[c][r]))
}

/// Rows made on one thread at a time.
const PIECE: usize = 1024;
const EMPTY: u32 = u32::MAX;

/// Collects the blocks of one row by their columns.
struct Row<const R: usize, const C: usize> {
    slot: Vec<u32>,
    blocks: Vec<(u32, Block<R, C>)>,
}

impl<const R: usize, const C: usize> Row<R, C> {
    fn at(&mut self, column: usize) -> &mut Block<R, C> {
        if self.slot[column] == EMPTY {
            self.slot[column] = self.blocks.len() as u32;
            self.blocks.push((column as u32, [[0.0; C]; R]));
        }
        &mut self.blocks[self.slot[column] as usize].1
    }
}

type Part<const R: usize, const C: usize> = (Vec<usize>, Vec<u32>, Vec<Block<R, C>>);

impl<const R: usize, const C: usize> Sparse<R, C> {
    pub fn rows(&self) -> usize {
        self.start.len() - 1
    }

    pub fn entries(&self, i: usize) -> impl Iterator<Item = (usize, &Block<R, C>)> {
        let own = self.start[i]..self.start[i + 1];
        (self.index[own.clone()].iter())
            .map(|c| *c as usize)
            .zip(&self.values[own])
    }

    /// A matrix whose rows `fill` collects, on several threads.
    fn by_rows(
        rows: usize,
        columns: usize,
        fill: impl Fn(usize, &mut Row<R, C>) + Sync,
    ) -> Sparse<R, C> {
        let pieces = rows.div_ceil(PIECE);
        let mut parts: Vec<Part<R, C>> = vec![Default::default(); pieces];
        let make = |(range, part): (Range<usize>, &mut [Part<R, C>])| {
            let mut row = Row {
                slot: vec![EMPTY; columns],
                blocks: Vec::new(),
            };
            for (k, part) in range.zip(part) {
                for i in k * PIECE..((k + 1) * PIECE).min(rows) {
                    fill(i, &mut row);
                    row.blocks.sort_unstable_by_key(|b| b.0);
                    for (c, b) in row.blocks.drain(..) {
                        row.slot[c as usize] = EMPTY;
                        part.1.push(c);
                        part.2.push(b);
                    }
                    part.0.push(part.1.len());
                }
            }
        };
        // Few pieces, since each has a table of all columns.
        let share = pieces.div_ceil(32).max(1);
        let shares = parts.chunks_mut(share).enumerate();
        let work = shares.map(|(k, p)| (k * share..k * share + p.len(), p));
        in_parallel(work.collect(), make);
        let mut out = Sparse {
            columns,
            start: vec![0],
            index: Vec::new(),
            values: Vec::new(),
        };
        for (ends, index, values) in parts {
            let before = out.index.len();
            out.start.extend(ends.iter().map(|e| before + e));
            out.index.extend(index);
            out.values.extend(values);
        }
        out
    }

    pub fn transpose(&self) -> Sparse<C, R> {
        let mut start = vec![0usize; self.columns + 1];
        for &c in &self.index {
            start[c as usize + 1] += 1;
        }
        for c in 0..self.columns {
            start[c + 1] += start[c];
        }
        let mut fill = start.clone();
        let mut index = vec![0u32; self.index.len()];
        let mut values = vec![[[0.0; R]; C]; self.index.len()];
        for i in 0..self.rows() {
            for (c, b) in self.entries(i) {
                index[fill[c]] = i as u32;
                values[fill[c]] = transposed(b);
                fill[c] += 1;
            }
        }
        Sparse {
            columns: self.rows(),
            start,
            index,
            values,
        }
    }

    /// `self - factor d a self`, with a block `d` for each row.
    pub fn smoothed(&self, a: &impl Rows<R>, d: &[Block<R, R>], factor: f64) -> Sparse<R, C> {
        Sparse::by_rows(self.rows(), self.columns, |i, row| {
            for (c, b) in self.entries(i) {
                add(row.at(c), b, 1.0);
            }
            for (k, b) in a.row(i) {
                let mut left = product(&d[i], &b);
                left.iter_mut().flatten().for_each(|v| *v *= -factor);
                for (c, b) in self.entries(k) {
                    add_product(row.at(c), &left, b);
                }
            }
        })
    }

    /// `selfᵀ a self`; `down` is `selfᵀ`.
    pub fn around(&self, down: &Sparse<C, R>, a: &impl Rows<R>) -> Sparse<C, C> {
        Sparse::by_rows(self.columns, self.columns, |i, row| {
            for (k, left) in down.entries(i) {
                for (j, b) in a.row(k) {
                    let left = product(left, &b);
                    for (c, b) in self.entries(j) {
                        add_product(row.at(c), &left, b);
                    }
                }
            }
        })
    }
}
