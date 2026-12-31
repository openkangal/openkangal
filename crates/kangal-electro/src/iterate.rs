// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conjugate gradients for a symmetric complex matrix that is only known by
//! its product (H. A. van der Vorst, J. B. M. Melissen, IEEE Trans. Magn. 26
//! (1990) 706): that of the elements with what the space beyond the room adds.

use kangal_linsolve::{c64, ComplexPreconditioner, SolveError};

const ITERATIONS: usize = 5000;

fn product(a: &[c64], b: &[c64]) -> c64 {
    let both = a.iter().zip(b);
    both.fold(c64::default(), |sum, (a, b)| sum + *a * *b)
}

fn length(v: &[c64]) -> f64 {
    v.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

/// `x` with `apply(x) = b`, but for `tolerance` of the length of `b`,
/// measured on `x` itself at the end.
pub(crate) fn cocg_of(
    apply: &dyn Fn(&[c64], &mut [c64]),
    m: &dyn ComplexPreconditioner,
    b: &[c64],
    tolerance: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<c64>, SolveError> {
    let n = b.len();
    let (mut x, size) = (vec![c64::default(); n], length(b));
    if size == 0.0 {
        return Ok(x);
    }
    let (mut r, mut z, mut q) = (b.to_vec(), x.clone(), x.clone());
    m.precondition(&r, &mut z)?;
    let mut p = z.clone();
    let mut rho = product(&r, &z);
    let mut left = 1.0;
    for _ in 0..ITERATIONS {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        apply(&p, &mut q);
        let step = rho / product(&p, &q);
        // The products can vanish though the vectors do not.
        if !(step.re.is_finite() && step.im.is_finite()) {
            return Err(SolveError::NoConvergence(left));
        }
        for i in 0..n {
            x[i] += step * p[i];
            r[i] -= step * q[i];
        }
        left = length(&r) / size;
        if left <= tolerance {
            // The residual that was carried along can drift.
            apply(&x, &mut q);
            q.iter_mut().zip(b).for_each(|(q, b)| *q = *b - *q);
            left = length(&q) / size;
            return match left <= 10.0 * tolerance {
                true => Ok(x),
                false => Err(SolveError::NoConvergence(left)),
            };
        }
        m.precondition(&r, &mut z)?;
        let next = product(&r, &z);
        let keep = next / rho;
        rho = next;
        p.iter_mut().zip(&z).for_each(|(p, z)| *p = *z + keep * *p);
    }
    Err(SolveError::NoConvergence(left))
}
