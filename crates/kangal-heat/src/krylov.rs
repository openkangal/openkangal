// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations without symmetry, solved by the stabilised method of two-sided
//! conjugate gradients (van der Vorst 1992) with a preconditioner that knows
//! the largest part of the matrix.

use kangal_linsolve::{Preconditioner, SolveError};

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Solves `A x = b` until the remainder is `tol` of `b`; `times` puts
/// `A x` into its second argument.
pub(crate) fn solve(
    times: impl Fn(&[f64], &mut [f64]),
    near: &impl Preconditioner,
    b: &[f64],
    tol: f64,
    most: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, SolveError> {
    let n = b.len();
    let size = dot(b, b).sqrt();
    let mut x = vec![0.0; n];
    if size == 0.0 {
        return Ok(x);
    }
    let mut r = b.to_vec();
    let mut shadow = r.clone();
    let (mut p, mut v) = (vec![0.0; n], vec![0.0; n]);
    let (mut before, mut alpha, mut omega) = (1.0, 1.0, 1.0);
    let (mut y, mut z, mut t) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut left = 1.0;
    for _ in 0..most {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        let mut now = dot(&shadow, &r);
        if now.abs() < 1e-30 * size * size || omega == 0.0 {
            // The two sides have lost each other: begin again from here.
            shadow.copy_from_slice(&r);
            p.fill(0.0);
            v.fill(0.0);
            (before, alpha, omega) = (1.0, 1.0, 1.0);
            now = dot(&r, &r);
        }
        let beta = now / before * (alpha / omega);
        for i in 0..n {
            p[i] = r[i] + beta * (p[i] - omega * v[i]);
        }
        near.precondition(&p, &mut y);
        times(&y, &mut v);
        alpha = now / dot(&shadow, &v);
        for i in 0..n {
            x[i] += alpha * y[i];
            r[i] -= alpha * v[i];
        }
        left = dot(&r, &r).sqrt() / size;
        if left > tol {
            near.precondition(&r, &mut z);
            times(&z, &mut t);
            omega = dot(&t, &r) / dot(&t, &t);
            for i in 0..n {
                x[i] += omega * z[i];
                r[i] -= omega * t[i];
            }
            left = dot(&r, &r).sqrt() / size;
        }
        if left <= tol {
            return Ok(x);
        }
        if !left.is_finite() {
            break;
        }
        before = now;
    }
    Err(SolveError::NoConvergence(left))
}
