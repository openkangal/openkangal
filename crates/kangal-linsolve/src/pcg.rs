// SPDX-License-Identifier: AGPL-3.0-or-later
//! Preconditioned conjugate gradients. Design:
//! `docs/design/simulation-core.md`.

use crate::{dot, never, Csr, SolveError};

/// A symmetric matrix as what it does to a vector.
pub trait Operator {
    /// The number of unknowns.
    fn size(&self) -> usize;
    /// `y = A x`.
    fn apply(&self, x: &[f64], y: &mut [f64]);
}

impl Operator for Csr {
    fn size(&self) -> usize {
        self.nrows
    }
    fn apply(&self, x: &[f64], y: &mut [f64]) {
        self.matvec(x, y);
    }
}

/// A symmetric positive definite stand-in for the inverse of a matrix.
pub trait Preconditioner {
    /// `z = B r`, near `A⁻¹ r`.
    fn precondition(&self, r: &[f64], z: &mut [f64]);
}

/// The inverse of the main diagonal.
struct Diagonal(Vec<f64>);

impl Preconditioner for Diagonal {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        for ((z, r), d) in z.iter_mut().zip(r).zip(&self.0) {
            *z = r / d;
        }
    }
}

/// Result of an iterative solve.
#[derive(Debug)]
pub struct IterResult {
    pub x: Vec<f64>,
    pub iterations: usize,
    /// Final `|b - A x| / |b|`, computed anew from `x`.
    pub relative_residual: f64,
}

/// The largest true residual a converged solution may have. Rounding keeps
/// it above the tolerance on badly conditioned (slender) parts; far above
/// it the recursion has lost the solution.
const LOST: f64 = 1e-5;

/// Conjugate gradients with a Jacobi (diagonal) preconditioner, starting at 0.
pub fn pcg(a: &Csr, b: &[f64], tol: f64, max_iter: usize) -> Result<IterResult, SolveError> {
    pcg_until(a, b, tol, max_iter, &never)
}

/// [`pcg`] that asks `stopped` in every iteration.
pub fn pcg_until(
    a: &Csr,
    b: &[f64],
    tol: f64,
    max_iter: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<IterResult, SolveError> {
    if a.ncols != a.nrows {
        return Err(SolveError::Shape);
    }
    let diagonal = a.diagonal();
    if diagonal.iter().any(|d| !(*d > 0.0 && d.is_finite())) {
        return Err(SolveError::BadDiagonal);
    }
    pcg_with(a, &Diagonal(diagonal), b, tol, max_iter, stopped)
}

/// Conjugate gradients with the preconditioner `m`, starting at 0. Converged
/// when both the residual and the residual in the norm of `m` (for a good
/// preconditioner, the error in energy) have fallen by `tol`; anything else
/// is an error. Asks `stopped` in every iteration.
pub fn pcg_with(
    a: &impl Operator,
    m: &impl Preconditioner,
    b: &[f64],
    tol: f64,
    max_iter: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<IterResult, SolveError> {
    let n = a.size();
    if b.len() != n {
        return Err(SolveError::Shape);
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
    // Against an infinite size every remainder would be nothing.
    if !b2.is_finite() {
        return Err(SolveError::NoConvergence(f64::INFINITY));
    }
    let mut r = b.to_vec();
    let mut z = vec![0.0; n];
    m.precondition(&r, &mut z);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let rz0 = rz;
    let mut ap = vec![0.0; n];
    let mut left = 1.0;
    for iterations in 1..=max_iter {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        a.apply(&p, &mut ap);
        let pap = dot(&p, &ap);
        // NaN ends here too.
        if !(pap > 0.0 && rz > 0.0 && pap.is_finite() && rz.is_finite()) {
            return Err(SolveError::NotPositiveDefinite);
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        m.precondition(&r, &mut z);
        let new = dot(&r, &z);
        let residual = (dot(&r, &r) / b2).sqrt();
        left = residual.max((new.max(0.0) / rz0).sqrt());
        if left <= tol {
            a.apply(&x, &mut ap);
            let error: f64 = b.iter().zip(&ap).map(|(b, y)| (b - y) * (b - y)).sum();
            let relative_residual = (error / b2).sqrt();
            if relative_residual <= tol.max(LOST) {
                return Ok(IterResult {
                    x,
                    iterations,
                    relative_residual,
                });
            }
            return Err(SolveError::NoConvergence(relative_residual));
        }
        let beta = new / rz;
        rz = new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    Err(SolveError::NoConvergence(left))
}
