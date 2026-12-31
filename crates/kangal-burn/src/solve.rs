// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small dense systems of equations.

/// Solves for the unknowns; the right side stands last in each row. `None`: the
/// equations do not fix them.
pub(crate) fn solve(mut rows: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = rows.len();
    for i in 0..n {
        let best = (i..n).max_by(|a, b| rows[*a][i].abs().total_cmp(&rows[*b][i].abs()))?;
        rows.swap(i, best);
        let row = rows[i].clone();
        if row[i] == 0.0 || !row[i].is_finite() {
            return None;
        }
        for below in rows.iter_mut().skip(i + 1) {
            let part = below[i] / row[i];
            if part != 0.0 {
                for (to, from) in below.iter_mut().zip(&row).skip(i) {
                    *to -= part * from;
                }
            }
        }
    }
    let mut out = vec![0.0; n];
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| rows[i][j] * out[j]).sum();
        out[i] = (rows[i][n] - known) / rows[i][i];
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}

/// Is the determinant of these rows below 0?
pub(crate) fn is_turned(mut rows: Vec<Vec<f64>>) -> bool {
    let n = rows.len();
    let mut turned = false;
    for i in 0..n {
        let by_size = |a: &usize, b: &usize| rows[*a][i].abs().total_cmp(&rows[*b][i].abs());
        let best = (i..n).max_by(by_size).unwrap_or(i);
        rows.swap(i, best);
        let row = rows[i].clone();
        if row[i] == 0.0 {
            return false;
        }
        turned ^= (best != i) ^ (row[i] < 0.0);
        for below in rows.iter_mut().skip(i + 1) {
            let part = below[i] / row[i];
            if part != 0.0 {
                for (to, from) in below.iter_mut().zip(&row).skip(i) {
                    *to -= part * from;
                }
            }
        }
    }
    turned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_determinant_has_its_sign() {
        assert!(is_turned(vec![vec![0.0, 1.0], vec![1.0, 0.0]]));
        assert!(!is_turned(vec![vec![0.0, -1.0], vec![1.0, 0.0]]));
        assert!(!is_turned(vec![vec![1.0, 2.0], vec![3.0, 7.0]]));
        assert!(is_turned(vec![vec![1.0, 2.0], vec![3.0, 5.0]]));
    }

    #[test]
    fn rows_may_stand_in_any_order() {
        let found = solve(vec![
            vec![0.0, 2.0, 1.0, 7.0],
            vec![1.0, 1.0, 0.0, 3.0],
            vec![4.0, 0.0, -1.0, 1.0],
        ]);
        for (a, b) in found.unwrap().iter().zip([1.0, 2.0, 3.0]) {
            assert!((a - b).abs() < 1e-12);
        }
        assert_eq!(solve(vec![vec![1.0, 1.0, 1.0], vec![2.0, 2.0, 2.0]]), None);
    }
}
