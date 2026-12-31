// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eigenvalues of small symmetric matrices, by cyclic Jacobi rotations: slow
//! for large ones but exact to rounding whether or not values repeat.

/// The eigenvalues of `a`, in no particular order.
pub(crate) fn eigenvalues<const N: usize>(mut a: [[f64; N]; N]) -> [f64; N] {
    for _ in 0..30 {
        for p in 0..N {
            for q in p + 1..N {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (x, y) = (row[p], row[q]);
                    row[p] = c * x - s * y;
                    row[q] = s * x + c * y;
                }
                let (x, y) = (a[p], a[q]);
                for k in 0..N {
                    a[p][k] = c * x[k] - s * y[k];
                    a[q][k] = s * x[k] + c * y[k];
                }
            }
        }
    }
    std::array::from_fn(|i| a[i][i])
}
