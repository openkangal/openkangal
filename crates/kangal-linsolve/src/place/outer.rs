// SPDX-License-Identifier: AGPL-3.0-or-later
//! The double precision around an approximate solver: conjugate gradients
//! whose preconditioner is a whole solution in single precision. Each round
//! takes what is still wrong, computed here, has it solved roughly, and steps
//! along the result as far as the energy falls. So the rough solver decides
//! only how quickly the end is reached, never how exact it is; and where it
//! errs along a few soft directions, as single precision does on thin parts,
//! the directions of the rounds before make up for it.

use super::{Aim, Declined, Prepared};
use crate::{dot, IterResult, Operator};

/// What the rough solution should leave over. Less costs rounds that single
/// precision cannot use; more costs products in double precision.
const PART: f64 = 1e-4;
/// Rounds here, at most.
const ROUNDS: usize = 40;
/// So many rounds together must leave less than [`GAIN`].
const WINDOW: usize = 4;
const GAIN: f64 = 0.05;
/// Directions kept orthogonal.
const KEPT: usize = 6;
/// As in `pcg_with`: the largest true remainder of a solution.
const LOST: f64 = 1e-5;

/// One earlier step: its direction, what the matrix makes of it, its energy.
type Step = (Vec<f64>, Vec<f64>, f64);

/// Solves `A x = b` until the remainder and its energy have fallen by `tol`,
/// which is when [`crate::pcg_with`] ends too.
pub fn outer(
    a: &dyn Operator,
    near: &dyn Prepared,
    b: &[f64],
    tol: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<IterResult, Declined> {
    let n = a.size();
    if b.len() != n {
        return Err(Declined::Matrix);
    }
    let mut x = vec![0.0; n];
    let b2 = dot(b, b);
    if b2 == 0.0 {
        return Ok(IterResult {
            x,
            iterations: 0,
            relative_residual: 0.0,
        });
    }
    if !b2.is_finite() {
        return Err(Declined::Matrix);
    }
    let mut r = b.to_vec();
    let (mut z, mut q) = (vec![0.0; n], vec![0.0; n]);
    let mut kept: Vec<Step> = Vec::new();
    let mut lefts = vec![1.0];
    let (mut rounds, mut energy) = (0, None);
    for round in 0..ROUNDS {
        if stopped() {
            return Err(Declined::Stopped);
        }
        let size = (dot(&r, &r) / b2).sqrt();
        let left: f64 = *lefts.last().expect("starts with one");
        // Near the end no more than what is missing.
        let part = (0.3 * tol / left.max(size)).clamp(PART, 0.1);
        // Only a remainder that is small enough can end it.
        let enough = match (size <= tol, energy) {
            (true, Some(first)) => tol * tol * first,
            _ => 0.0,
        };
        let done = near.near(&r, &mut z, Aim { part, enough }, stopped)?;
        rounds += done.rounds;
        let first = *energy.get_or_insert(done.energy);
        let left = size.max((done.energy.max(0.0) / first).sqrt());
        if done.rounds == 0 || left <= tol {
            a.apply(&x, &mut q);
            let error: f64 = b.iter().zip(&q).map(|(b, y)| (b - y) * (b - y)).sum();
            let relative_residual = (error / b2).sqrt();
            if relative_residual <= tol.max(LOST) {
                return Ok(IterResult {
                    x,
                    iterations: rounds,
                    relative_residual,
                });
            }
            return Err(Declined::Slow);
        }
        lefts.push(left);
        // NaN counts as no gain.
        let gained = |then: f64| left < GAIN * then;
        if round >= WINDOW && !gained(lefts[lefts.len() - 1 - WINDOW]) {
            return Err(Declined::Slow);
        }
        for (p, ap, pap) in &kept {
            let f = dot(&z, ap) / pap;
            z.iter_mut().zip(p).for_each(|(z, p)| *z -= f * p);
        }
        a.apply(&z, &mut q);
        let pap = dot(&z, &q);
        if !(pap > 0.0 && pap.is_finite()) {
            return Err(Declined::Matrix);
        }
        let step = dot(&r, &z) / pap;
        for i in 0..n {
            x[i] += step * z[i];
            r[i] -= step * q[i];
        }
        let (mut p, mut ap) = match kept.len() {
            KEPT => {
                let (p, ap, _) = kept.remove(0);
                (p, ap)
            }
            _ => (vec![0.0; n], vec![0.0; n]),
        };
        std::mem::swap(&mut p, &mut z);
        std::mem::swap(&mut ap, &mut q);
        kept.push((p, ap, pap));
    }
    Err(Declined::Slow)
}
