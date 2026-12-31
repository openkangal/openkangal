// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices of complex numbers, row by row.

use crate::Complex;

/// Solves `a x = b`; `None` when the matrix has no inverse.
pub(crate) fn solve(mut a: Vec<Complex>, mut b: Vec<Complex>) -> Option<Vec<Complex>> {
    let n = b.len();
    for k in 0..n {
        let size = |r: &usize| a[r * n + k].amplitude();
        let pivot = (k..n).max_by(|x, y| size(x).total_cmp(&size(y)))?;
        if size(&pivot) == 0.0 {
            return None;
        }
        if pivot != k {
            (k..n).for_each(|c| a.swap(k * n + c, pivot * n + c));
            b.swap(k, pivot);
        }
        let (above, below) = a.split_at_mut((k + 1) * n);
        let own = &above[k * n..];
        for (r, row) in below.chunks_exact_mut(n).enumerate() {
            let part = row[k] / own[k];
            if part == Complex::ZERO {
                continue;
            }
            for (x, y) in row[k + 1..].iter_mut().zip(&own[k + 1..]) {
                *x = *x - part * *y;
            }
            b[k + 1 + r] = b[k + 1 + r] - part * b[k];
        }
    }
    for k in (0..n).rev() {
        let mut x = b[k];
        for c in k + 1..n {
            x = x - a[k * n + c] * b[c];
        }
        b[k] = x / a[k * n + k];
    }
    Some(b)
}

/// How many directions a matrix equal to its own conjugate transpose has in
/// which it is negative: the signs of the pivots (Sylvester's law of inertia).
pub(super) fn negatives(mut a: Vec<Complex>, n: usize) -> usize {
    let mut out = 0;
    for k in 0..n {
        let mut pivot = a[k * n + k].re;
        if pivot == 0.0 {
            // Exactly on a frequency: count it as passed.
            pivot = -f64::MIN_POSITIVE.sqrt();
        }
        out += usize::from(pivot < 0.0);
        for r in k + 1..n {
            let part = a[r * n + k] * (1.0 / pivot);
            for c in k + 1..n {
                a[r * n + c] = a[r * n + c] - part * a[k * n + c];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_system_is_solved_and_its_signs_counted() {
        let c = Complex::new;
        // The first pivot is zero: rows change places.
        let a = vec![c(0.0, 0.0), c(2.0, 1.0), c(1.0, -1.0), c(3.0, 0.0)];
        let x = [c(1.0, 2.0), c(-1.0, 0.5)];
        let b = vec![a[0] * x[0] + a[1] * x[1], a[2] * x[0] + a[3] * x[1]];
        let got = solve(a, b).unwrap();
        for (g, w) in got.iter().zip(x) {
            assert!((*g - w).amplitude() < 1e-14);
        }
        assert_eq!(solve(vec![Complex::ZERO; 4], vec![Complex::ONE; 2]), None);
        // Eigenvalues 1 and 3, less 2.
        let h = |less: f64| {
            vec![
                c(2.0 - less, 0.0),
                c(0.0, 1.0),
                c(0.0, -1.0),
                c(2.0 - less, 0.0),
            ]
        };
        assert_eq!([0.5, 2.5, 3.5].map(|l| negatives(h(l), 2)), [0, 1, 2]);
    }
}
