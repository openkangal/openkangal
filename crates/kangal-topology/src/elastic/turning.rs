// SPDX-License-Identifier: AGPL-3.0-or-later
//! The eigenvalues of a small symmetric matrix, by the turns of Jacobi (1846):
//! each turn makes one entry beside the diagonal zero.

/// A square matrix, row by row.
pub(super) type Small = Vec<Vec<f64>>;

/// The eigenvalues of the symmetric `a`, the largest first, each with its unit
/// vector.
pub(super) fn eigen(mut a: Small) -> Vec<(f64, Vec<f64>)> {
    let n = a.len();
    let mut turns: Small = (0..n)
        .map(|r| (0..n).map(|c| f64::from(u8::from(r == c))).collect())
        .collect();
    for _ in 0..60 {
        let beside: f64 = (0..n)
            .flat_map(|r| (0..r).map(move |c| (r, c)))
            .map(|(r, c)| a[r][c] * a[r][c])
            .sum();
        let along: f64 = (0..n).map(|r| a[r][r] * a[r][r]).sum();
        // What is not a number ends too.
        if !(beside > 1e-30 * along) {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q] == 0.0 {
                    continue;
                }
                let half = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
                let t = half.signum() / (half.abs() + half.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for row in a.iter_mut().chain(&mut turns) {
                    let (x, y) = (row[p], row[q]);
                    row[p] = c * x - s * y;
                    row[q] = s * x + c * y;
                }
                let (upper, lower) = a.split_at_mut(q);
                for (x, y) in upper[p].iter_mut().zip(&mut lower[0]) {
                    (*x, *y) = (c * *x - s * *y, s * *x + c * *y);
                }
            }
        }
    }
    let mut out: Vec<(f64, Vec<f64>)> = (0..n)
        .map(|k| (a[k][k], turns.iter().map(|row| row[k]).collect()))
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_of_three_springs() {
        // 2 − √2, 2 and 2 + √2.
        let a = vec![
            vec![2.0, -1.0, 0.0],
            vec![-1.0, 2.0, -1.0],
            vec![0.0, -1.0, 2.0],
        ];
        let own = eigen(a.clone());
        let root = 2f64.sqrt();
        for ((value, v), want) in own.iter().zip([2.0 + root, 2.0, 2.0 - root]) {
            assert!((value - want).abs() < 1e-12, "{value} for {want}");
            for (row, x) in a.iter().zip(v) {
                let product: f64 = row.iter().zip(v).map(|(a, x)| a * x).sum();
                assert!((product - value * x).abs() < 1e-12);
            }
        }
    }
}
