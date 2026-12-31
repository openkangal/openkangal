// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices: the own directions of a symmetric one, and equations
//! solved with exchange of rows.

/// The own values of the symmetric `a` and the directions that go with them,
/// the largest first (turnings of Jacobi).
pub fn own_directions<const N: usize>(mut a: [[f64; N]; N]) -> [(f64, [f64; N]); N] {
    let mut turned = [[0.0; N]; N];
    for (k, row) in turned.iter_mut().enumerate() {
        row[k] = 1.0;
    }
    let size = a.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for _ in 0..60 {
        let mut off = 0.0f64;
        for p in 0..N {
            for q in p + 1..N {
                off = off.max(a[p][q].abs());
                if a[p][q].abs() <= 1e-17 * size {
                    continue;
                }
                let half = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = match half == 0.0 {
                    true => 1.0,
                    false => half.signum() / (half.abs() + half.hypot(1.0)),
                };
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                let turn = |x: f64, y: f64| (c * x - s * y, s * x + c * y);
                for row in a.iter_mut().chain(&mut turned) {
                    (row[p], row[q]) = turn(row[p], row[q]);
                }
                for k in 0..N {
                    (a[p][k], a[q][k]) = turn(a[p][k], a[q][k]);
                }
            }
        }
        if off <= 1e-16 * size {
            break;
        }
    }
    let mut out: [(f64, [f64; N]); N] =
        std::array::from_fn(|k| (a[k][k], std::array::from_fn(|i| turned[i][k])));
    out.sort_by(|x, y| y.0.total_cmp(&x.0));
    out
}

/// Solves `a x = b`, `a` by rows; `None`: it has no single solution.
pub(super) fn solve(mut a: Vec<f64>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let size = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for k in 0..n {
        let of = |i: &usize| a[i * n + k].abs();
        let largest = (k..n).max_by(|i, j| of(i).total_cmp(&of(j)))?;
        if of(&largest) <= 1e-14 * size {
            return None;
        }
        if largest != k {
            for j in 0..n {
                a.swap(k * n + j, largest * n + j);
            }
            b.swap(k, largest);
        }
        let (above, below) = a.split_at_mut((k + 1) * n);
        let pivot = &above[k * n..];
        let own = b[k];
        for (row, value) in below.chunks_exact_mut(n).zip(&mut b[k + 1..]) {
            let part = row[k] / pivot[k];
            if part != 0.0 {
                let both = row[k..].iter_mut().zip(&pivot[k..]);
                both.for_each(|(x, y)| *x -= part * y);
                *value -= part * own;
            }
        }
    }
    for k in (0..n).rev() {
        let row = &a[k * n..(k + 1) * n];
        let behind = row[k + 1..].iter().zip(&b[k + 1..]);
        let known: f64 = behind.map(|(x, y)| x * y).sum();
        b[k] = (b[k] - known) / row[k];
    }
    b.iter().all(|v| v.is_finite()).then_some(b)
}
