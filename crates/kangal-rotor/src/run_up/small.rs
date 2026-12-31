// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small full system of equations, solved in its place: it comes in every
//! step, so nothing is made anew for it.

/// Solves `a x = b` with rows exchanged for the largest pivot; `a` is stored
/// row by row and lost, `b` becomes `x`. False: it has no single solution.
pub(super) fn solve(a: &mut [f64], b: &mut [f64]) -> bool {
    let n = b.len();
    for k in 0..n {
        let size = |r: &usize| a[r * n + k].abs();
        let Some(p) = (k..n).max_by(|x, y| size(x).total_cmp(&size(y))) else {
            return false;
        };
        let pivot = a[p * n + k];
        if pivot == 0.0 || !pivot.is_finite() {
            return false;
        }
        if p != k {
            for c in k..n {
                a.swap(p * n + c, k * n + c);
            }
            b.swap(p, k);
        }
        for r in k + 1..n {
            let part = a[r * n + k] / pivot;
            if part != 0.0 {
                for c in k + 1..n {
                    a[r * n + c] -= part * a[k * n + c];
                }
                b[r] -= part * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let after: f64 = (k + 1..n).map(|c| a[k * n + c] * b[c]).sum();
        b[k] = (b[k] - after) / a[k * n + k];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::solve;

    #[test]
    fn rows_change_places_where_they_must() {
        let mut a = [0.0, 2.0, 1.0, 1.0, 1.0, 1.0, 4.0, 0.0, -2.0];
        let mut b = [7.0, 6.0, -2.0];
        assert!(solve(&mut a, &mut b));
        for (got, want) in b.iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-12, "{b:?}");
        }
        assert!(!solve(&mut [1.0, 1.0, 1.0, 1.0], &mut [1.0, 2.0]));
    }
}
