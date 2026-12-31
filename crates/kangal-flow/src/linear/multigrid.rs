// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multigrid by joining cells: each level holds groups of up to four cells of
//! the level below, joined where they are bound most strongly. The levels are
//! run through with a short iteration on each (Notay's K-cycle), which makes
//! the number of rounds nearly independent of the number of cells.

use super::dense::Dense;
use super::solver::{gcr, sweep, Goal};
use super::{Matrix, Pattern};
use std::sync::Arc;

/// Below this many unknowns the system is solved directly.
const COARSEST: usize = 80;

pub(crate) struct Multigrid {
    fine: Matrix,
    next: Next,
}

enum Next {
    Coarse(Box<Step>),
    Direct(Dense),
}

/// The way from a level to the coarser one.
struct Step {
    /// The group of each cell.
    group: Vec<u32>,
    /// The entry of the coarse matrix each fine entry adds to.
    entry: Vec<u32>,
    level: Multigrid,
}

impl Multigrid {
    pub fn new(fine: Matrix) -> Multigrid {
        let next = match (fine.pattern.rows() > COARSEST).then(|| join(&fine)) {
            Some(Some((group, entry, coarse))) => Next::Coarse(Box::new(Step {
                group,
                entry,
                level: Multigrid::new(coarse),
            })),
            // Too few unknowns, or nothing binds them to each other.
            _ if fine.pattern.rows() <= 4 * COARSEST => Next::Direct(Dense::new(&fine)),
            _ => Next::Direct(Dense::default()),
        };
        Multigrid { fine, next }
    }

    pub fn matrix(&self) -> &Matrix {
        &self.fine
    }

    /// New values for the same pattern; the groups stay.
    pub fn refill(&mut self, values: &[f64]) {
        self.fine.values.copy_from_slice(values);
        self.refill_below();
    }

    fn refill_below(&mut self) {
        match &mut self.next {
            Next::Coarse(step) => {
                sum_entries(&step.entry, &self.fine.values, &mut step.level.fine.values);
                step.level.refill_below();
            }
            Next::Direct(d) => {
                if self.fine.pattern.rows() <= 4 * COARSEST {
                    *d = Dense::new(&self.fine);
                }
            }
        }
    }

    /// An approximate solution of `A x = b`.
    pub fn cycle(&self, b: &[f64], x: &mut [f64]) {
        x.fill(0.0);
        let step = match &self.next {
            Next::Coarse(step) => step,
            Next::Direct(d) if self.fine.pattern.rows() <= 4 * COARSEST => return d.solve(b, x),
            Next::Direct(_) => return (0..4).for_each(|_| sweep(&self.fine, b, x)),
        };
        sweep(&self.fine, b, x);
        let mut left = vec![0.0; b.len()];
        self.fine.residual(b, x, &mut left);
        let mut coarse = vec![0.0; step.level.fine.pattern.rows()];
        for (g, v) in step.group.iter().zip(&left) {
            coarse[*g as usize] += v;
        }
        let mut move_ = vec![0.0; coarse.len()];
        match step.level.next {
            Next::Direct(_) => step.level.cycle(&coarse, &mut move_),
            Next::Coarse(_) => {
                let goal = Goal {
                    part: 0.25,
                    rounds: 2,
                };
                gcr(&step.level, &coarse, &mut move_, goal);
            }
        }
        for (x, g) in x.iter_mut().zip(&step.group) {
            *x += move_[*g as usize];
        }
        sweep(&self.fine, b, x);
    }
}

fn sum_entries(entry: &[u32], fine: &[f64], coarse: &mut [f64]) {
    coarse.fill(0.0);
    for (e, v) in entry.iter().zip(fine) {
        coarse[*e as usize] += v;
    }
}

/// Joins cells to pairs, and pairs to pairs of pairs. `None` when that leaves
/// nearly as many.
fn join(fine: &Matrix) -> Option<(Vec<u32>, Vec<u32>, Matrix)> {
    let (one, entry_one, half) = pair_up(fine);
    let (two, entry_two, quarter) = pair_up(&half);
    if quarter.pattern.rows() * 10 > fine.pattern.rows() * 8 {
        return None;
    }
    let through = |a: Vec<u32>, b: &[u32]| a.into_iter().map(|i| b[i as usize]).collect();
    Some((through(one, &two), through(entry_one, &entry_two), quarter))
}

fn pair_up(m: &Matrix) -> (Vec<u32>, Vec<u32>, Matrix) {
    const NONE: u32 = u32::MAX;
    let p = &m.pattern;
    let n = p.rows();
    let mut group = vec![NONE; n];
    let mut groups = 0;
    for i in 0..n {
        if group[i] != NONE {
            continue;
        }
        let neighbours = || p.row(i).filter(|&k| p.cols[k] as usize != i);
        let strongest = neighbours().map(|k| -m.values[k]).fold(0.0, f64::max);
        let mate = neighbours()
            .filter(|&k| group[p.cols[k] as usize] == NONE)
            .filter(|&k| -m.values[k] > 0.25 * strongest)
            .max_by(|&a, &b| m.values[b].total_cmp(&m.values[a]).then(b.cmp(&a)));
        group[i] = groups;
        if let Some(k) = mate {
            group[p.cols[k] as usize] = groups;
        }
        groups += 1;
    }
    let pairs = (0..n).flat_map(|i| p.row(i).map(move |k| (i, k)));
    let coarse_pairs = pairs
        .clone()
        .map(|(i, k)| (group[i], group[p.cols[k] as usize]));
    let pattern: Arc<Pattern> = Pattern::new(groups as usize, coarse_pairs);
    let entry: Vec<u32> = pattern.pairs.iter().map(|p| p[0]).collect();
    let mut coarse = Matrix::zero(&pattern);
    sum_entries(&entry, &m.values, &mut coarse.values);
    (group, entry, coarse)
}
