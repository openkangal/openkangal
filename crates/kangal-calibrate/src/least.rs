// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear least squares for a handful of unknowns.

/// The `x` that brings `rows x` closest to `values`; `None` when the rows do
/// not determine it. By turning the columns square to each other, twice.
pub fn squares(rows: &[Vec<f64>], values: &[f64]) -> Option<Vec<f64>> {
    let unknowns = rows.first()?.len();
    if rows.len() < unknowns || unknowns == 0 {
        return None;
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let mut q: Vec<Vec<f64>> = Vec::with_capacity(unknowns);
    let mut r = vec![vec![0.0; unknowns]; unknowns];
    for j in 0..unknowns {
        let mut column: Vec<f64> = rows.iter().map(|row| row[j]).collect();
        let size = dot(&column, &column).sqrt();
        for _ in 0..2 {
            for (i, other) in q.iter().enumerate() {
                let part = dot(other, &column);
                r[i][j] += part;
                (column.iter_mut().zip(other)).for_each(|(c, o)| *c -= part * o);
            }
        }
        r[j][j] = dot(&column, &column).sqrt();
        if !(r[j][j] > 1e-9 * size) {
            return None;
        }
        column.iter_mut().for_each(|c| *c /= r[j][j]);
        q.push(column);
    }
    let mut x = vec![0.0; unknowns];
    for j in (0..unknowns).rev() {
        let known: f64 = (j + 1..unknowns).map(|k| r[j][k] * x[k]).sum();
        x[j] = (dot(&q[j], values) - known) / r[j][j];
    }
    Some(x)
}

/// The sum of the squares left.
pub fn left(rows: &[Vec<f64>], values: &[f64], x: &[f64]) -> f64 {
    let at = |row: &[f64]| row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
    (rows.iter().zip(values))
        .map(|(row, v)| (at(row) - v).powi(2))
        .sum()
}

/// The same with no unknown below zero: every choice of those that are not
/// zero is tried, so the answer is the best one. For up to ten unknowns.
pub fn not_negative(rows: &[Vec<f64>], values: &[f64]) -> Option<Vec<f64>> {
    let unknowns = rows.first()?.len();
    assert!(unknowns <= 10, "every choice is tried");
    let mut best: Option<(f64, Vec<f64>)> = None;
    for choice in 1u32..1 << unknowns {
        let used: Vec<usize> = (0..unknowns).filter(|k| choice >> k & 1 == 1).collect();
        let own: Vec<Vec<f64>> = rows
            .iter()
            .map(|row| used.iter().map(|k| row[*k]).collect())
            .collect();
        let Some(x) = squares(&own, values) else {
            continue;
        };
        if x.iter().any(|v| *v < 0.0) {
            continue;
        }
        let off = left(&own, values, &x);
        if best.as_ref().is_none_or(|b| off < b.0) {
            let mut whole = vec![0.0; unknowns];
            used.iter().zip(&x).for_each(|(k, v)| whole[*k] = *v);
            best = Some((off, whole));
        }
    }
    best.map(|b| b.1)
}
