// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small dense systems (a face, a set of bolts) by elimination with row
//! exchange. Design: `docs/design/mesh-connections.md`.

/// Solves `A X = B`, both row-major, `A` of size `n`, `B` with `m`
/// columns. `None` when a pivot is below `tiny` times the largest entry.
pub(crate) fn solve(mut a: Vec<f64>, mut b: Vec<f64>, n: usize, tiny: f64) -> Option<Vec<f64>> {
    let m = b.len() / n.max(1);
    let scale = a.iter().fold(0.0f64, |s, x| s.max(x.abs()));
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs()))?;
        let pivot = a[p * n + c];
        if !pivot.is_finite() || pivot.abs() <= tiny * scale {
            return None;
        }
        if p != c {
            for k in 0..n {
                a.swap(p * n + k, c * n + k);
            }
            for k in 0..m {
                b.swap(p * m + k, c * m + k);
            }
        }
        for r in 0..n {
            if r == c {
                continue;
            }
            let q = a[r * n + c] / pivot;
            if q != 0.0 {
                for k in c..n {
                    a[r * n + k] -= q * a[c * n + k];
                }
                for k in 0..m {
                    b[r * m + k] -= q * b[c * m + k];
                }
            }
        }
    }
    for r in 0..n {
        for k in 0..m {
            b[r * m + k] /= a[r * n + r];
        }
    }
    Some(b)
}
