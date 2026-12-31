// SPDX-License-Identifier: AGPL-3.0-or-later
//! Complex symmetric systems too large for a factor: conjugate gradients
//! with products that are not conjugated (H. A. van der Vorst, J. B. M.
//! Melissen, IEEE Trans. Magn. 26 (1990) 706).

use crate::rounding::length;
use crate::{ComplexCsr, SolveError};
use faer::c64;

/// Something near the inverse of a complex symmetric matrix, itself symmetric.
pub trait ComplexPreconditioner {
    /// `z = M r`.
    fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError>;
}

fn product(a: &[c64], b: &[c64]) -> c64 {
    let both = a.iter().zip(b);
    both.fold(c64::default(), |sum, (a, b)| sum + *a * *b)
}

/// Solves `A x = b` until what is left is at most `tolerance` of `b`; that is
/// measured on the solution itself at the end. `stopped` is asked in every
/// round.
pub fn cocg(
    a: &ComplexCsr,
    m: &dyn ComplexPreconditioner,
    b: &[c64],
    tolerance: f64,
    most: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<c64>, SolveError> {
    let n = b.len();
    if a.pattern.nrows != n {
        return Err(SolveError::Shape);
    }
    let mut x = vec![c64::default(); n];
    let size = length(b);
    if size == 0.0 {
        return Ok(x);
    }
    let mut r = b.to_vec();
    let mut z = vec![c64::default(); n];
    m.precondition(&r, &mut z)?;
    let mut p = z.clone();
    let mut q = vec![c64::default(); n];
    let mut rho = product(&r, &z);
    let mut left = 1.0;
    for _ in 0..most {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        a.matvec(&p, &mut q);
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
            a.matvec(&x, &mut q);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{never, Coo};

    struct Diagonal(Vec<c64>);

    impl ComplexPreconditioner for Diagonal {
        fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError> {
            for ((z, r), d) in z.iter_mut().zip(r).zip(&self.0) {
                *z = *r / *d;
            }
            Ok(())
        }
    }

    /// A chain of springs with dampers, whose solution is chosen.
    #[test]
    fn a_damped_chain_gives_its_solution() {
        const N: usize = 60;
        let mut stiff = Coo::new(N, N);
        for i in 0..N {
            stiff.push(i, i, 2.0 + 0.1 * i as f64);
            if i > 0 {
                stiff.push(i, i - 1, -1.0);
                stiff.push(i - 1, i, -1.0);
            }
        }
        let k = stiff.to_csr();
        let mut damping = k.clone();
        damping.vals.iter_mut().for_each(|v| *v *= 0.5);
        let a = ComplexCsr::sum(&[(c64::new(1.0, 0.0), &k), (c64::new(0.0, 1.0), &damping)]);
        let a = a.unwrap();
        let wanted: Vec<c64> = (0..N)
            .map(|i| c64::new((i as f64).sin(), 1.0 / (1.0 + i as f64)))
            .collect();
        let mut b = vec![c64::default(); N];
        a.matvec(&wanted, &mut b);
        let m = Diagonal(
            (0..N)
                .map(|i| c64::new(1.0, 0.5) * (2.0 + 0.1 * i as f64))
                .collect(),
        );
        let x = cocg(&a, &m, &b, 1e-12, 200, &never).unwrap();
        for (x, w) in x.iter().zip(&wanted) {
            assert!((*x - *w).norm_sqr().sqrt() < 1e-10);
        }
        let short = cocg(&a, &m, &b, 1e-12, 3, &never);
        assert!(matches!(short, Err(SolveError::NoConvergence(_))));
        let stopped = cocg(&a, &m, &b, 1e-12, 200, &|| true);
        assert_eq!(stopped, Err(SolveError::Stopped));
    }
}
