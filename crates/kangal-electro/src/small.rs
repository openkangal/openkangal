// SPDX-License-Identifier: AGPL-3.0-or-later
//! Full systems of a few equations: the voltages and currents of conductors.

use kangal_linsolve::c64;

/// Solves `a x = b` with the largest pivot of each column; `None` when an
/// equation says nothing new. `a` is by rows.
pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let size = a.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for k in 0..n {
        let best = (k..n).max_by(|i, j| a[*i][k].abs().total_cmp(&a[*j][k].abs()))?;
        // Also ends here for NaN.
        if !(a[best][k].abs() > 1e-12 * size) {
            return None;
        }
        a.swap(k, best);
        b.swap(k, best);
        for i in k + 1..n {
            let f = a[i][k] / a[k][k];
            if f != 0.0 {
                let (above, below) = a.split_at_mut(i);
                for (x, y) in below[0][k..].iter_mut().zip(&above[k][k..]) {
                    *x -= f * y;
                }
                b[i] -= f * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - sum) / a[k][k];
    }
    Some(b)
}

/// A few complex equations, as twice as many real ones.
pub(crate) fn solve_complex(a: &[Vec<c64>], b: &[c64]) -> Option<Vec<c64>> {
    let n = b.len();
    let mut rows = Vec::with_capacity(2 * n);
    for r in a {
        rows.push(
            r.iter()
                .map(|v| v.re)
                .chain(r.iter().map(|v| -v.im))
                .collect(),
        );
    }
    for r in a {
        rows.push(
            r.iter()
                .map(|v| v.im)
                .chain(r.iter().map(|v| v.re))
                .collect(),
        );
    }
    let side = b.iter().map(|v| v.re).chain(b.iter().map(|v| v.im));
    let x = solve(rows, side.collect())?;
    Some((0..n).map(|i| c64::new(x[i], x[n + i])).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_may_stand_in_any_order() {
        let a = vec![
            vec![0.0, 2.0, 1.0],
            vec![4.0, 1.0, 0.0],
            vec![1.0, 0.0, 3.0],
        ];
        let x = solve(a, vec![7.0, 6.0, 10.0]).unwrap();
        for (x, y) in x.iter().zip([1.0, 2.0, 3.0]) {
            assert!((x - y).abs() < 1e-14);
        }
        assert!(solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
        assert_eq!(solve(Vec::new(), Vec::new()), Some(Vec::new()));
    }

    #[test]
    fn a_few_complex_equations_are_solved() {
        let c = c64::new;
        let a = vec![
            vec![c(1.0, 2.0), c(0.0, -1.0)],
            vec![c(0.0, -1.0), c(3.0, 0.5)],
        ];
        let x = [c(0.5, -1.0), c(2.0, 1.0)];
        let b: Vec<c64> = a.iter().map(|r| r[0] * x[0] + r[1] * x[1]).collect();
        let found = solve_complex(&a, &b).unwrap();
        for (f, x) in found.iter().zip(&x) {
            assert!((*f - *x).norm_sqr().sqrt() < 1e-14);
        }
    }
}
