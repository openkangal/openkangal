// SPDX-License-Identifier: AGPL-3.0-or-later
//! Full linear equations by elimination; those of a line are few.

/// Solves `a x = b`, `a` row by row. `None`: they have no single answer.
pub(crate) fn solve(mut a: Vec<f64>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let size = |r: &usize| a[r * n + k].abs();
        let best = (k..n).max_by(|p, q| size(p).total_cmp(&size(q)))?;
        let pivot = a[best * n + k];
        if !(pivot.abs() > 0.0 && pivot.is_finite()) {
            return None;
        }
        if best != k {
            for c in k..n {
                a.swap(k * n + c, best * n + c);
            }
            b.swap(k, best);
        }
        let (above, below) = a.split_at_mut((k + 1) * n);
        let row = &above[k * n..];
        for (r, line) in below.chunks_exact_mut(n).enumerate() {
            let part = line[k] / pivot;
            if part != 0.0 {
                for c in k..n {
                    line[c] -= part * row[c];
                }
                b[k + 1 + r] -= part * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|c| a[k * n + c] * b[c]).sum();
        b[k] = (b[k] - known) / a[k * n + k];
    }
    b.iter().all(|x| x.is_finite()).then_some(b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows_change_places_where_they_have_to() {
        let a = vec![0.0, 2.0, 1.0, 1.0, 1.0, 1.0, 2.0, 0.0, 3.0];
        let x = super::solve(a, vec![7.0, 6.0, 11.0]).unwrap();
        for (found, wanted) in x.iter().zip([1.0, 2.0, 3.0]) {
            assert!((found - wanted).abs() < 1e-12);
        }
        assert_eq!(super::solve(vec![1.0, 2.0, 2.0, 4.0], vec![1.0, 2.0]), None);
    }
}
