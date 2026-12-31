// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear equations with a full matrix, by elimination with exchange of
//! rows. Networks are small; most rows are scaled very differently, so each
//! is first divided by its largest entry.

/// Solves `a` · x = `b` (`a` row by row); both are used up. `None` when
/// the equations do not say x.
pub(super) fn solve(a: &mut [f64], b: &mut [f64]) -> Option<()> {
    let n = b.len();
    debug_assert_eq!(a.len(), n * n);
    for (row, right) in a.chunks_exact_mut(n).zip(b.iter_mut()) {
        let most = row.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if !(most.is_finite() && most > 0.0) {
            return None;
        }
        row.iter_mut().for_each(|v| *v /= most);
        *right /= most;
    }
    for k in 0..n {
        let size = |i: &usize| a[i * n + k].abs();
        let best = (k..n).max_by(|i, j| size(i).total_cmp(&size(j)))?;
        if !(a[best * n + k].abs() > 1e-14) {
            return None;
        }
        if best != k {
            let (upper, lower) = a.split_at_mut(best * n);
            upper[k * n..(k + 1) * n].swap_with_slice(&mut lower[..n]);
            b.swap(k, best);
        }
        let (upper, lower) = a.split_at_mut((k + 1) * n);
        let pivot = &upper[k * n..];
        for (i, row) in lower.chunks_exact_mut(n).enumerate() {
            let factor = row[k] / pivot[k];
            if factor == 0.0 {
                continue;
            }
            for (v, p) in row[k + 1..].iter_mut().zip(&pivot[k + 1..n]) {
                *v -= factor * p;
            }
            b[k + 1 + i] -= factor * b[k];
        }
    }
    for k in (0..n).rev() {
        let row = &a[k * n..(k + 1) * n];
        let known: f64 = row[k + 1..]
            .iter()
            .zip(&b[k + 1..])
            .map(|(v, x)| v * x)
            .sum();
        b[k] = (b[k] - known) / row[k];
    }
    b.iter().all(|v| v.is_finite()).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_solves_badly_scaled_equations() {
        let a = [0.0, 2e6, 1e6, 1.0, 1.0, 0.0, 3e-6, 0.0, 1e-6];
        let x = [1.0, -2.0, 4.0];
        let mut b: Vec<f64> = (a.chunks(3))
            .map(|r| r.iter().zip(&x).map(|(a, x)| a * x).sum())
            .collect();
        solve(&mut a.clone(), &mut b).unwrap();
        for (found, x) in b.iter().zip(x) {
            assert!((found - x).abs() < 1e-9);
        }
        assert!(solve(&mut [1.0, 1.0, 2.0, 2.0], &mut [1.0, 2.0]).is_none());
    }
}
