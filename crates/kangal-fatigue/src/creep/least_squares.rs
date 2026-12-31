// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small linear least squares, for curves through test results.

/// The `x` that brings `rows * x` closest to `values`; `None` when the rows
/// do not determine it. By turning columns square to each other, twice.
pub(super) fn fit<const N: usize>(rows: &[[f64; N]], values: &[f64]) -> Option<[f64; N]> {
    if rows.len() < N {
        return None;
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let mut q: Vec<Vec<f64>> = Vec::with_capacity(N);
    let mut r = [[0.0; N]; N];
    for j in 0..N {
        let mut column: Vec<f64> = rows.iter().map(|row| row[j]).collect();
        let size = dot(&column, &column).sqrt();
        for _ in 0..2 {
            for (i, other) in q.iter().enumerate() {
                let part = dot(other, &column);
                r[i][j] += part;
                for (c, o) in column.iter_mut().zip(other) {
                    *c -= part * o;
                }
            }
        }
        r[j][j] = dot(&column, &column).sqrt();
        // The column is made of the ones before it.
        if r[j][j].is_nan() || r[j][j] <= 1e-10 * size {
            return None;
        }
        column.iter_mut().for_each(|c| *c /= r[j][j]);
        q.push(column);
    }
    let mut x = [0.0; N];
    for j in (0..N).rev() {
        let known: f64 = (j + 1..N).map(|k| r[j][k] * x[k]).sum();
        x[j] = (dot(&q[j], values) - known) / r[j][j];
    }
    Some(x)
}
