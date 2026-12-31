// SPDX-License-Identifier: AGPL-3.0-or-later
//! Least squares with a few unknowns, to read a curvature from the
//! displacements of many nodes.

/// The `c` for which `sum c_i row_i` comes closest to the values. `None`
/// when the rows do not determine it.
pub fn least_squares<const N: usize>(rows: &[([f64; N], f64)]) -> Option<[f64; N]> {
    let mut a = [[0.0; N]; N];
    let mut b = [0.0; N];
    for (row, value) in rows {
        for i in 0..N {
            for j in 0..N {
                a[i][j] += row[i] * row[j];
            }
            b[i] += row[i] * value;
        }
    }
    // Scaled to a unit diagonal, then Gaussian elimination with pivoting.
    let scale: [f64; N] = std::array::from_fn(|i| a[i][i].sqrt());
    if !scale.iter().all(|s| *s > 0.0 && s.is_finite()) {
        return None;
    }
    for i in 0..N {
        for j in 0..N {
            a[i][j] /= scale[i] * scale[j];
        }
        b[i] /= scale[i];
    }
    for k in 0..N {
        let p = (k..N).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[p][k].abs() < 1e-12 {
            return None;
        }
        a.swap(k, p);
        b.swap(k, p);
        let (pivot, pivot_b) = (a[k], b[k]);
        for i in k + 1..N {
            let f = a[i][k] / pivot[k];
            for (x, y) in a[i].iter_mut().zip(pivot) {
                *x -= f * y;
            }
            b[i] -= f * pivot_b;
        }
    }
    let mut c = [0.0; N];
    for k in (0..N).rev() {
        let known: f64 = (k + 1..N).map(|j| a[k][j] * c[j]).sum();
        c[k] = (b[k] - known) / a[k][k];
    }
    Some(std::array::from_fn(|i| c[i] / scale[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parabola_is_recovered_and_too_few_points_are_refused() {
        let row = |x: f64| ([1.0, x, x * x], 2.0 - 3e-3 * x + 5e-6 * x * x);
        let rows: Vec<_> = (0..20).map(|i| row(i as f64)).collect();
        let c = least_squares(&rows).unwrap();
        for (got, want) in c.into_iter().zip([2.0, -3e-3, 5e-6]) {
            assert!((got - want).abs() < 1e-9 * want.abs() + 1e-15, "{c:?}");
        }
        assert_eq!(least_squares(&rows[..2]), None);
        assert_eq!(least_squares::<3>(&[]), None);
    }
}
