// SPDX-License-Identifier: AGPL-3.0-or-later
//! Iterations for large systems.

use super::{add, dot, Matrix, Multigrid, ROW};
use crate::parallel;
use glam::DVec3;
use std::ops::{AddAssign, Div, Mul, Sub};

/// When an iteration ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Goal {
    /// The remainder over that at the start.
    pub part: f64,
    pub rounds: usize,
}

/// Solutions are kept orthogonal over this many rounds.
const KEPT: usize = 12;

/// A number or a vector with one equation for each cell.
pub(crate) trait Unknown:
    Copy + Default + AddAssign + Sub<Output = Self> + Mul<f64, Output = Self> + Div<f64, Output = Self>
{
}

impl Unknown for f64 {}
impl Unknown for DVec3 {}

/// Rows that are swept one after the other. What stands in other rows counts as it
/// was before the sweep, so that the threads need not wait for each other.
const TOGETHER: usize = 8192;

/// One sweep of Gauss-Seidel forwards and one backwards.
pub(crate) fn sweep<T: Unknown + Send + Sync>(m: &Matrix, b: &[T], x: &mut [T]) {
    let before = if x.len() > TOGETHER {
        x.to_vec()
    } else {
        Vec::new()
    };
    let p = &m.pattern;
    parallel::pieces(x, TOGETHER, 2 * ROW, |first, x| {
        let count = x.len();
        if !p.columns.is_empty() {
            return columns(m, b, &before, first, x);
        }
        let mut relax = |i: usize| {
            let mut sum = T::default();
            for k in p.row(first + i) {
                let col = p.cols[k] as usize;
                let there = match col.checked_sub(first).and_then(|c| x.get(c)) {
                    Some(v) => *v,
                    None => before[col],
                };
                sum += there * m.values[k];
            }
            let d = m.diag(first + i);
            if d != 0.0 {
                x[i] += (b[first + i] - sum) / d;
            }
        };
        (0..count).for_each(&mut relax);
        (0..count).rev().for_each(relax);
    });
}

/// The same for the rows of a piece from `first` on, where some belong to columns of flat
/// cells: each column is solved at once.
fn columns<T: Unknown>(m: &Matrix, b: &[T], before: &[T], first: usize, x: &mut [T]) {
    let all = &m.pattern.columns;
    let end = first + x.len();
    let from = all.partition_point(|c| c[1] as usize <= first);
    let own = all[from..].iter().take_while(|c| (c[0] as usize) < end);
    // What of them lies in this piece, and the rows before.
    let own: Vec<[usize; 2]> = own
        .map(|c| [(c[0] as usize).max(first), (c[1] as usize).min(end)])
        .collect();
    let alone = own.first().map_or(end, |c| c[0]);
    let mut room = Vec::new();
    let mut run = |rows: [usize; 2], x: &mut [T]| column(m, b, before, first, rows, &mut room, x);
    (first..alone).for_each(|i| run([i, i + 1], x));
    own.iter().for_each(|c| run(*c, x));
    own.iter().rev().for_each(|c| run(*c, x));
    (first..alone).rev().for_each(|i| run([i, i + 1], x));
}

/// Solves the rows from `from` to `to`, each bound to the one before and the one after, for
/// what stands in all others now.
fn column<T: Unknown>(
    m: &Matrix,
    b: &[T],
    before: &[T],
    first: usize,
    [from, to]: [usize; 2],
    room: &mut Vec<(f64, T)>,
    x: &mut [T],
) {
    let p = &m.pattern;
    room.clear();
    for i in from..to {
        let (mut left, mut low, mut high) = (b[i], 0.0, 0.0);
        for k in p.row(i) {
            let col = p.cols[k] as usize;
            if col == i {
                continue;
            }
            if col + 1 == i && col >= from {
                low = m.values[k];
            } else if col == i + 1 && col < to {
                high = m.values[k];
            } else {
                let there = match col.checked_sub(first).and_then(|c| x.get(c)) {
                    Some(v) => *v,
                    None => before[col],
                };
                left = left - there * m.values[k];
            }
        }
        let (above, known) = room.last().copied().unwrap_or((0.0, T::default()));
        let d = m.diag(i) - low * above;
        // A row that says nothing leaves its value as it is.
        room.push(match d == 0.0 {
            true => (0.0, x[i - first]),
            false => (high / d, (left - known * low) / d),
        });
    }
    let mut after = T::default();
    for i in (from..to).rev() {
        let (above, known) = room[i - from];
        after = known - after * above;
        x[i - first] = after;
    }
}

/// Generalised conjugate residuals, each round one multigrid cycle. Takes
/// matrices that are not symmetric and a cycle that is not the same every
/// time. Starts from `x`; gives the remainder over that at the start.
pub(crate) fn gcr(grid: &Multigrid, b: &[f64], x: &mut [f64], goal: Goal) -> f64 {
    let m = grid.matrix();
    let n = b.len();
    let mut left = vec![0.0; n];
    m.residual(b, x, &mut left);
    let first = dot(&left, &left).sqrt();
    if first == 0.0 {
        return 0.0;
    }
    // Steps taken, what the matrix makes of them, and its square.
    let mut kept: Vec<(Vec<f64>, Vec<f64>, f64)> = Vec::new();
    let mut size = first;
    for round in 0..goal.rounds {
        let mut step = vec![0.0; n];
        grid.cycle(&left, &mut step);
        let mut made = vec![0.0; n];
        m.times(&step, &mut made);
        for (s, q, square) in &kept {
            let f = dot(&made, q) / square;
            add(&mut step, -f, s);
            add(&mut made, -f, q);
        }
        let square = dot(&made, &made);
        if square <= 1e-300 {
            break;
        }
        let f = dot(&left, &made) / square;
        add(x, f, &step);
        add(&mut left, -f, &made);
        size = dot(&left, &left).sqrt();
        if size <= goal.part * first {
            break;
        }
        if kept.len() == KEPT {
            kept.clear();
        }
        if round + 1 < goal.rounds {
            kept.push((step, made, square));
        }
    }
    size / first
}
