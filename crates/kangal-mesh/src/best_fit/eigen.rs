// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eigenvalues of small symmetric matrices, by Jacobi's turns.

/// The eigenvalues of the symmetric `a`, the least first, and to each its unit
/// vector (`vectors[k]` goes with `values[k]`).
pub fn eigen<const N: usize>(mut a: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
    let mut v = [[0.0; N]; N];
    for (k, row) in v.iter_mut().enumerate() {
        row[k] = 1.0;
    }
    let scale = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    for _ in 0..60 {
        let mut off = 0.0_f64;
        for p in 0..N {
            for q in p + 1..N {
                off = off.max(a[p][q].abs());
            }
        }
        if off <= 1e-17 * scale {
            break;
        }
        for p in 0..N {
            for q in p + 1..N {
                if a[p][q].abs() <= 1e-18 * scale {
                    continue;
                }
                let half = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let sign = if half < 0.0 { -1.0 } else { 1.0 };
                let t = sign / (half.abs() + (half * half + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
                for k in 0..N {
                    (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]);
                }
                for k in 0..N {
                    (v[p][k], v[q][k]) = (c * v[p][k] - s * v[q][k], s * v[p][k] + c * v[q][k]);
                }
            }
        }
    }
    let mut order: [usize; N] = std::array::from_fn(|k| k);
    order.sort_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j]));
    (order.map(|k| a[k][k]), order.map(|k| v[k]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_in_order_and_the_vectors_belong_to_them() {
        // By hand: 1, 3 and 5.
        let a = [[2.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 5.0]];
        let (values, vectors) = eigen(a);
        for (v, want) in values.iter().zip([1.0, 3.0, 5.0]) {
            assert!((v - want).abs() < 1e-12, "{values:?}");
        }
        for (value, x) in values.iter().zip(vectors) {
            for (k, row) in a.iter().enumerate() {
                let ax: f64 = row.iter().zip(x).map(|(a, x)| a * x).sum();
                assert!((ax - value * x[k]).abs() < 1e-12);
            }
        }
    }
}
