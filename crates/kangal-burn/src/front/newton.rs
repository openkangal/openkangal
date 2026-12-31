// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solves the equations of a flat flame: steps in time that grow as long as they
//! succeed, until the last ones are so long that nothing changes any more. Each
//! step is solved by Newton's method for all places at once.

use super::equations::{Equations, Local};
use crate::solve::solve;
use crate::BurnError;

/// The first step in time, s, and the one that counts as for ever.
const FIRST: f64 = 1e-6;
const EVER: f64 = 1e3;
/// This part of a quantity counts as no change.
const STANDS: f64 = 1e-3;
const MOST_STEPS: usize = 400;
const ROUNDS: usize = 12;

type State = Vec<Vec<f64>>;

pub(super) fn settle(of: &Equations, at: &[f64], state: &mut State) -> Result<(), BurnError> {
    let mut step = FIRST;
    for _ in 0..MOST_STEPS {
        match advance(of, at, state, step) {
            Some((next, rounds)) => {
                let still = stands(of, at, state, &next, step);
                *state = next;
                if step >= EVER || still {
                    return Ok(());
                }
                step *= if rounds < 6 { 3.0 } else { 1.5 };
                step = step.min(EVER);
            }
            None => step *= 0.2,
        }
        if step < 1e-12 {
            break;
        }
    }
    Err(BurnError::NotSettled)
}

/// Does nothing change any more? A few flames find no solution for steps without an end
/// though they stand: then what changes while gas passes through all places tells.
fn stands(of: &Equations, at: &[f64], old: &State, new: &State, step: f64) -> bool {
    let passes = (at[at.len() - 1] - at[0]) / of.speed(&new[0]).abs().max(1e-6);
    (0..of.count()).all(|q| {
        let most = |v: &dyn Fn(usize) -> f64| (0..new.len()).map(v).fold(0.0, kangal_field::larger);
        let change = most(&|i| (new[i][q] - old[i][q]).abs());
        change * passes / step < STANDS * most(&|i| new[i][q].abs()) + of.small(q)
    })
}

/// The state after `step` s, and the rounds it took; `None`: no solution was found.
fn advance(of: &Equations, at: &[f64], old: &State, step: f64) -> Option<(State, usize)> {
    let mut now = old.clone();
    for round in 1..=ROUNDS {
        let change = turn(of, at, old, &now, step)?;
        let mut most = 0.0f64;
        for (s, c) in now.iter().zip(&change) {
            for (q, d) in c.iter().enumerate() {
                let own = d.abs() / (of.small(q) + 1e-6 * s[q].abs());
                most = kangal_field::larger(most, own);
            }
        }
        // Not further than a flame can change without being another one.
        let mut part: f64 = 1.0;
        for (s, c) in now.iter().zip(&change) {
            part = part.min(300.0 / c[0].abs().max(1e-30));
            let m = of.stream();
            part = part.min(0.5 * (s[m].abs() + 1e-3) / c[m].abs().max(1e-30));
        }
        for (s, c) in now.iter_mut().zip(&change) {
            for (v, d) in s.iter_mut().zip(c) {
                *v += part * d;
            }
        }
        if !most.is_finite() || !now.iter().all(|s| (100.0..=5500.0).contains(&s[0])) {
            return None;
        }
        if part == 1.0 && most < 1.0 {
            return Some((now, round));
        }
    }
    None
}

/// Newton's change of all quantities at all places.
fn turn(of: &Equations, at: &[f64], old: &State, now: &State, step: f64) -> Option<State> {
    let (n, k) = (at.len(), of.count());
    let left = |state: &State, all: &[Local], i: usize| -> Vec<f64> {
        let mut out = of.left(at, state, all, i);
        for (q, v) in out.iter_mut().enumerate() {
            if !of.is_fixed(i, q, n) {
                // In the units of the quantity.
                *v = *v * step - (state[i][q] - old[i][q]);
            }
        }
        out
    };
    let mut all = of.locals(now);
    let first: Vec<Vec<f64>> = (0..n).map(|i| left(now, &all, i)).collect();
    // By the change of quantity q at place j: what is left at j - 1, j and j + 1.
    let mut blocks = vec![[vec![0.0; k * k], vec![0.0; k * k], vec![0.0; k * k]]; n];
    let mut beside = now.clone();
    for j in 0..n {
        for q in 0..k {
            let by = 1e-6 * now[j][q].abs() + 0.01 * of.small(q);
            beside[j][q] = now[j][q] + by;
            let near = of.beside(&beside[j], &all[j]);
            let own = std::mem::replace(&mut all[j], near);
            for i in j.saturating_sub(1)..(j + 2).min(n) {
                let there = left(&beside, &all, i);
                for e in 0..k {
                    // Block 0 of place i belongs to i - 1, 1 to i, 2 to i + 1.
                    blocks[i][j + 1 - i][e * k + q] = (there[e] - first[i][e]) / by;
                }
            }
            beside[j][q] = now[j][q];
            all[j] = own;
        }
    }
    eliminate(blocks, first, k)
}

/// Solves the equations place by place: each knows only its neighbours.
fn eliminate(mut blocks: Vec<[Vec<f64>; 3]>, mut left: Vec<Vec<f64>>, k: usize) -> Option<State> {
    let n = blocks.len();
    // After its turn a place is known by the next one: x_i = right_i - next_i x_(i+1).
    for i in 0..n {
        if i > 0 {
            let (done, rest) = blocks.split_at_mut(i);
            let (before, own) = (&done[i - 1][2], &mut rest[0]);
            for e in 0..k {
                for f in 0..k {
                    let part = own[0][e * k + f];
                    if part == 0.0 {
                        continue;
                    }
                    for q in 0..k {
                        own[1][e * k + q] -= part * before[f * k + q];
                    }
                    let known = left[i - 1][f];
                    left[i][e] -= part * known;
                }
            }
        }
        let solved = with_many(&blocks[i][1], &blocks[i][2], &left[i], k)?;
        (blocks[i][2], left[i]) = solved;
    }
    let mut out = left;
    for i in (0..n - 1).rev() {
        for e in 0..k {
            let known: f64 = (0..k)
                .map(|q| blocks[i][2][e * k + q] * out[i + 1][q])
                .sum();
            out[i][e] -= known;
        }
    }
    // What is left has to be taken away.
    for s in &mut out {
        for v in s.iter_mut() {
            *v = -*v;
        }
    }
    Some(out)
}

/// `own` applied backwards to the columns of `next` and to `right`.
fn with_many(own: &[f64], next: &[f64], right: &[f64], k: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut out = vec![0.0; k * k];
    for q in 0..k {
        let rows = |e: usize| -> Vec<f64> {
            let row = own[e * k..(e + 1) * k].iter().copied();
            row.chain([next[e * k + q]]).collect()
        };
        for (e, v) in solve((0..k).map(rows).collect())?.into_iter().enumerate() {
            out[e * k + q] = v;
        }
    }
    let rows = |e: usize| -> Vec<f64> {
        let row = own[e * k..(e + 1) * k].iter().copied();
        row.chain([right[e]]).collect()
    };
    Some((out, solve((0..k).map(rows).collect())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2 x_i - x_(i-1) - x_(i+1) = 1 with nothing beside the ends.
    #[test]
    fn places_know_only_their_neighbours() {
        let n = 9;
        let blocks = (0..n)
            .map(|i| {
                let beside = |there: bool| vec![if there { -1.0 } else { 0.0 }];
                [beside(i > 0), vec![2.0], beside(i + 1 < n)]
            })
            .collect();
        // `eliminate` takes away what is left: minus one is left here.
        let found = eliminate(blocks, vec![vec![-1.0]; n], 1).unwrap();
        for (i, x) in found.iter().enumerate() {
            let known = 0.5 * (i + 1) as f64 * (n - i) as f64;
            assert!((x[0] - known).abs() < 1e-9, "{i}: {x:?}");
        }
    }
}
