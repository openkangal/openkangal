// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices of complex numbers, by rows.

use kangal_linsolve::c64;

pub type Matrix = Vec<Vec<c64>>;

const ZERO: c64 = c64::new(0.0, 0.0);
const ONE: c64 = c64::new(1.0, 0.0);
/// A pivot below this part of the largest entry is none.
const NOTHING: f64 = 1e-14;

fn size(v: c64) -> f64 {
    v.norm_sqr().sqrt()
}

/// Entries of `a` in these rows and columns.
fn part(a: &Matrix, rows: &[usize], columns: &[usize]) -> Matrix {
    let row = |i: &usize| columns.iter().map(|j| a[*i][*j]).collect();
    rows.iter().map(row).collect()
}

/// `m^T a m` for a table `m` of plain numbers by rows.
pub(super) fn around(m: &[Vec<f64>], a: &Matrix) -> Matrix {
    let columns = m.first().map_or(0, Vec::len);
    let one = |p: usize, q: usize| {
        let mut sum = ZERO;
        for (i, row) in a.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                sum += *v * (m[i][p] * m[j][q]);
            }
        }
        sum
    };
    (0..columns)
        .map(|p| (0..columns).map(|q| one(p, q)).collect())
        .collect()
}

/// `None` when it has none.
pub(super) fn inverse(a: &Matrix) -> Option<Matrix> {
    let n = a.len();
    let sizes = a.iter().flatten().map(|v| size(*v));
    let most = sizes.fold(0.0, kangal_field::larger);
    let mut left = a.clone();
    let mut out: Matrix = (0..n)
        .map(|i| (0..n).map(|j| if i == j { ONE } else { ZERO }).collect())
        .collect();
    for c in 0..n {
        let best = (c..n).max_by(|i, j| size(left[*i][c]).total_cmp(&size(left[*j][c])))?;
        if !(size(left[best][c]) > NOTHING * most) {
            return None;
        }
        left.swap(c, best);
        out.swap(c, best);
        let by = ONE / left[c][c];
        left[c].iter_mut().for_each(|v| *v *= by);
        out[c].iter_mut().for_each(|v| *v *= by);
        let (own, of_out) = (left[c].clone(), out[c].clone());
        for i in (0..n).filter(|i| *i != c) {
            let f = left[i][c];
            for j in 0..n {
                left[i][j] -= f * own[j];
                out[i][j] -= f * of_out[j];
            }
        }
    }
    Some(out)
}

/// What is left of `a` for the rows `kept` when the others answer by
/// themselves so that their own side is 0: `a_kk - a_kg a_gg^-1 a_gk`.
pub(super) fn without(a: &Matrix, kept: &[usize], gone: &[usize]) -> Option<Matrix> {
    let mut out = part(a, kept, kept);
    if gone.is_empty() {
        return Some(out);
    }
    let middle = inverse(&part(a, gone, gone))?;
    for (p, i) in kept.iter().enumerate() {
        for (q, j) in kept.iter().enumerate() {
            for (r, g) in gone.iter().enumerate() {
                for (s, h) in gone.iter().enumerate() {
                    out[p][q] -= a[*i][*g] * middle[r][s] * a[*h][*j];
                }
            }
        }
    }
    Some(out)
}

/// Is a symmetric matrix of plain numbers positive in every direction?
pub(super) fn is_positive(a: &[Vec<f64>]) -> bool {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let sum: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            let left = a[i][j] - sum;
            if i == j {
                if !(left > 1e-12 * a[i][i].abs()) {
                    return false;
                }
                l[i][i] = left.sqrt();
            } else {
                l[i][j] = left / l[j][j];
            }
        }
    }
    true
}
