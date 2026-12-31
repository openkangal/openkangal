// SPDX-License-Identifier: AGPL-3.0-or-later
//! Least squares whose unknowns are not below zero (Lawson and Hanson 1974).

use crate::dense::{dot, least_one, times};
use crate::largest;

/// The `x >= 0` with the least squares of `rows x - b`; none: the unknowns
/// that count cannot be told apart.
pub fn nonneg(rows: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = rows.first()?.len();
    let column = |c: usize| rows.iter().map(|r| r[c]).collect::<Vec<f64>>();
    let columns: Vec<Vec<f64>> = (0..n).map(column).collect();
    let pull = |x: &[f64]| {
        let left: Vec<f64> = b.iter().zip(times(rows, x)).map(|(b, v)| b - v).collect();
        columns.iter().map(|c| dot(c, &left)).collect::<Vec<f64>>()
    };
    let mut x = vec![0.0; n];
    let mut counts = vec![false; n];
    let mut own = pull(&x);
    let least = 1e-12 * largest(own.iter().copied());
    for _ in 0..20 * n {
        let free = (0..n).filter(|i| !counts[*i] && own[*i] > least);
        let Some(next) = free.max_by(|i, j| own[*i].total_cmp(&own[*j])) else {
            break;
        };
        counts[next] = true;
        loop {
            let taken: Vec<usize> = (0..n).filter(|i| counts[*i]).collect();
            let part: Vec<Vec<f64>> = (rows.iter())
                .map(|r| taken.iter().map(|i| r[*i]).collect())
                .collect();
            let mut full = vec![0.0; n];
            for (i, v) in taken.iter().zip(least_one(&part, b)?) {
                full[*i] = v;
            }
            let bad: Vec<usize> = (taken.iter().copied())
                .filter(|i| full[*i] <= 0.0)
                .collect();
            if bad.is_empty() {
                x = full;
                break;
            }
            // As far towards it as none falls below zero.
            let way = bad.iter().map(|i| x[*i] / (x[*i] - full[*i]));
            let way = way.fold(1.0, f64::min);
            for i in &taken {
                x[*i] += way * (full[*i] - x[*i]);
            }
            let tiny = 1e-15 * largest(x.iter().copied());
            for i in taken {
                if x[i] <= tiny {
                    (x[i], counts[i]) = (0.0, false);
                }
            }
            if !counts.contains(&true) {
                break;
            }
        }
        own = pull(&x);
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_would_be_negative_is_zero() {
        // The free answer is (2, -1); with the second at 0 the first is 1.5.
        let rows = vec![vec![1.0, 0.0], vec![0.0, 1.0], vec![1.0, 1.0]];
        let x = nonneg(&rows, &[2.0, -1.0, 1.0]).unwrap();
        assert!((x[0] - 1.5).abs() < 1e-14 && x[1] == 0.0);
        let x = nonneg(&rows, &[2.0, 1.0, 3.0]).unwrap();
        assert!((x[0] - 2.0).abs() < 1e-14 && (x[1] - 1.0).abs() < 1e-14);
    }
}
