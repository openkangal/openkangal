// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small square matrices.

pub type Matrix3 = [[f64; 3]; 3];
/// Forces and moments over strains and curvatures.
pub type Matrix6 = [[f64; 6]; 6];

pub(crate) fn times<const N: usize>(m: &[[f64; N]; N], v: &[f64; N]) -> [f64; N] {
    m.map(|row| row.iter().zip(v).map(|(a, b)| a * b).sum())
}

/// The inverse by elimination with the largest pivot; `None` when a pivot is
/// lost in rounding against the size of its row.
pub(crate) fn inverse<const N: usize>(m: &[[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut a = *m;
    let mut out = [[0.0; N]; N];
    for (i, row) in out.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    let size = m.map(|row| row.iter().fold(0.0f64, |s, v| s.max(v.abs())));
    let mut row_size = size;
    for col in 0..N {
        let pivot = (col..N).max_by(|&i, &j| {
            let share = |r: usize| (a[r][col] / row_size[r].max(f64::MIN_POSITIVE)).abs();
            share(i).total_cmp(&share(j))
        })?;
        a.swap(col, pivot);
        out.swap(col, pivot);
        row_size.swap(col, pivot);
        let p = a[col][col];
        // Not `<=`: a NaN is refused too.
        let usable = p.abs() > 1e-13 * row_size[col];
        if !usable {
            return None;
        }
        for j in 0..N {
            a[col][j] /= p;
            out[col][j] /= p;
        }
        for i in 0..N {
            let by = a[i][col];
            if i != col && by != 0.0 {
                for j in 0..N {
                    a[i][j] -= by * a[col][j];
                    out[i][j] -= by * out[col][j];
                }
            }
        }
    }
    Some(out)
}
