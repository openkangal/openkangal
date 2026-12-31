// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks laid out for a card: always [`LANES`] rows together, the numbers
//! that the lanes read at the same time side by side. Shorter rows are filled
//! up with zeros, so rows of nearly the same length are put together
//! ([`Order`]).
//!
//! A matrix that leaves a shift of everything alone is kept so that single
//! precision does too ([`Sliced::by_differences`]): `y = Σ a (x_j - x_i) + s
//! x_i`, with the sum `s` of the row made in double precision. The rounding
//! of the entries then acts on differences between neighbours, which are
//! small, and not on the whole shift of a thin part that bends. Design: `docs/design/card.md`, "Layout".

use kangal_linsolve::in_parallel;

/// Rows in a slice, and lanes in a work group.
pub const LANES: usize = 64;
/// Rows that change places only among each other.
const WINDOW: usize = 64 * LANES;

/// The places of the rows of a level.
#[derive(Clone, Debug)]
pub struct Order {
    /// The row in each place.
    pub row: Vec<u32>,
    /// The place of each row.
    pub place: Vec<u32>,
}

impl Order {
    /// Long rows first, within windows: what lies near in the mesh stays near.
    pub fn by_length(rows: usize, length: impl Fn(usize) -> usize) -> Order {
        let mut row: Vec<u32> = (0..rows as u32).collect();
        for window in row.chunks_mut(WINDOW) {
            window.sort_by_key(|&r| std::cmp::Reverse(length(r as usize)));
        }
        Order::of(row)
    }

    /// Every row where it is.
    pub fn as_it_is(rows: usize) -> Order {
        Order::of((0..rows as u32).collect())
    }

    fn of(row: Vec<u32>) -> Order {
        let mut place = vec![0; row.len()];
        for (at, &r) in row.iter().enumerate() {
            place[r as usize] = at as u32;
        }
        Order { row, place }
    }
}

/// A matrix of blocks `high` x `wide` in slices.
#[derive(Clone, Debug, Default)]
pub struct Sliced {
    pub high: usize,
    pub wide: usize,
    pub rows: usize,
    /// Where each slice starts, in blocks; one more than there are slices.
    pub start: Vec<usize>,
    /// The column of each block.
    pub index: Vec<u32>,
    /// `high * wide` runs of [`LANES`] numbers for each step of a slice.
    pub values: Vec<f32>,
    /// The sum of each row, a block after the other; empty: the entries act
    /// on the numbers themselves.
    pub sums: Vec<f32>,
}

impl Sliced {
    /// Takes the blocks from `write(row, out)`, which calls `out(column,
    /// numbers by rows)` at most `length(row)` times.
    pub fn new(
        [high, wide]: [usize; 2],
        rows: &Order,
        columns: &Order,
        length: impl Fn(usize) -> usize,
        write: impl Fn(usize, &mut dyn FnMut(usize, &[f64])) + Sync,
    ) -> Sliced {
        let mut start = vec![0];
        for slice in rows.row.chunks(LANES) {
            let longest = slice.iter().map(|&r| length(r as usize)).max().unwrap_or(0);
            start.push(start[start.len() - 1] + longest * LANES);
        }
        let blocks = start[start.len() - 1];
        let size = high * wide;
        let mut index = vec![0u32; blocks];
        let mut values = vec![0.0f32; blocks * size];
        // Some slices for each piece of work.
        const TOGETHER: usize = 32;
        let mut pieces = Vec::new();
        let (mut i, mut v) = (&mut index[..], &mut values[..]);
        for (k, slices) in rows.row.chunks(TOGETHER * LANES).enumerate() {
            let first = k * TOGETHER;
            let last = (first + TOGETHER).min(start.len() - 1);
            let count = start[last] - start[first];
            let (own_i, rest_i) = std::mem::take(&mut i).split_at_mut(count);
            let (own_v, rest_v) = std::mem::take(&mut v).split_at_mut(count * size);
            (i, v) = (rest_i, rest_v);
            pieces.push((first, slices, own_i, own_v));
        }
        in_parallel(pieces, |(first, list, index, values)| {
            for (at, &row) in list.iter().enumerate() {
                let (slice, lane) = (first + at / LANES, at % LANES);
                let from = start[slice] - start[first];
                let mut step = 0;
                write(row as usize, &mut |column, block| {
                    let base = from + step * LANES;
                    index[base + lane] = columns.place[column];
                    for (e, b) in block.iter().enumerate() {
                        values[base * size + e * LANES + lane] = *b as f32;
                    }
                    step += 1;
                });
            }
        });
        Sliced {
            high,
            wide,
            rows: rows.row.len(),
            start,
            index,
            values,
            sums: Vec::new(),
        }
    }

    /// Takes the sums of the rows, `sum(row)` by rows of the block, for a
    /// square matrix: from now on its entries act on differences.
    pub fn by_differences(mut self, rows: &Order, sum: impl Fn(usize, &mut [f64])) -> Sliced {
        let size = self.high * self.wide;
        let mut one = vec![0.0; size];
        self.sums.reserve(size * self.rows);
        for &row in &rows.row {
            one.fill(0.0);
            sum(row as usize, &mut one);
            self.sums.extend(one.iter().map(|v| *v as f32));
        }
        self
    }

    /// Bytes on the card.
    pub fn bytes(&self) -> usize {
        4 * (self.start.len() + self.index.len() + self.values.len() + self.sums.len())
    }

    /// `y = a self x + b y`, on the processor.
    pub fn times(&self, a: f32, x: &[f32], b: f32, y: &mut [f32]) {
        let (high, wide) = (self.high, self.wide);
        let slices = 16;
        let pieces: Vec<_> = y.chunks_mut(slices * LANES * high).enumerate().collect();
        let differences = !self.sums.is_empty();
        let run = |(k, y): (usize, &mut [f32])| {
            for (s, y) in y.chunks_mut(LANES * high).enumerate() {
                let own = self.start[k * slices + s]..self.start[k * slices + s + 1];
                let first = (k * slices + s) * LANES;
                let mut sums = [[0.0f32; LANES]; 6];
                let mut own_x = [[0.0f32; LANES]; 6];
                if differences {
                    for lane in 0..(self.rows - first).min(LANES) {
                        for c in 0..wide {
                            own_x[c][lane] = x[(first + lane) * wide + c];
                        }
                    }
                    for (lane, sum) in (first..self.rows).take(LANES).enumerate() {
                        let block = &self.sums[sum * high * wide..];
                        for r in 0..high {
                            for c in 0..wide {
                                sums[r][lane] += block[r * wide + c] * own_x[c][lane];
                            }
                        }
                    }
                }
                for base in own.step_by(LANES) {
                    let index = &self.index[base..base + LANES];
                    let values = &self.values[base * high * wide..];
                    for (r, sum) in sums[..high].iter_mut().enumerate() {
                        for c in 0..wide {
                            let from = (r * wide + c) * LANES;
                            let values = &values[from..from + LANES];
                            for lane in 0..LANES {
                                let there = x[index[lane] as usize * wide + c];
                                sum[lane] += values[lane] * (there - own_x[c][lane]);
                            }
                        }
                    }
                }
                for (lane, y) in y.chunks_mut(high).enumerate() {
                    for (r, y) in y.iter_mut().enumerate() {
                        *y = a * sums[r][lane] + if b == 0.0 { 0.0 } else { b * *y };
                    }
                }
            }
        };
        // Threads cost more than a small product.
        match self.values.len() < 400_000 {
            true => pieces.into_iter().for_each(run),
            false => in_parallel(pieces, run),
        }
    }
}
