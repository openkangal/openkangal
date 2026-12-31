// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small symmetric tensors, as matrices and as columns in the order
//! `xx yy zz yz xz xy`. Design: `docs/design/nonlinear.md`.

pub(super) type M3 = [[f64; 3]; 3];
pub(super) type V6 = [f64; 6];
pub(super) type M6 = [[f64; 6]; 6];

/// The row and column of each entry of a column.
pub(super) const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];
/// The entry of a column for each row and column.
pub(super) const ENTRY: [[usize; 3]; 3] = [[0, 5, 4], [5, 1, 3], [4, 3, 2]];
pub(super) const UNIT: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// The unit tensor as a column.
pub(super) const ONE: V6 = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0];

/// A symmetric matrix as a column of its entries (a stress).
pub(super) fn column(m: &M3) -> V6 {
    PAIRS.map(|(i, j)| m[i][j])
}

/// The matrix of a column of entries.
pub(super) fn matrix(v: &V6) -> M3 {
    ENTRY.map(|row| row.map(|k| v[k]))
}

pub(super) fn product(a: &M3, b: &M3) -> M3 {
    a.map(|row| [0, 1, 2].map(|j| row[0] * b[0][j] + row[1] * b[1][j] + row[2] * b[2][j]))
}

pub(super) fn transposed(a: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[j][i]))
}

/// `a b aᵀ`.
pub(super) fn turned(a: &M3, b: &M3) -> M3 {
    product(&product(a, b), &transposed(a))
}

pub(crate) fn det(m: &M3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The inverse of a matrix with the determinant `det`.
pub(crate) fn inverse(m: &M3, det: f64) -> M3 {
    let minor =
        |a: usize, b: usize, c: usize, d: usize| (m[a][b] * m[c][d] - m[a][d] * m[c][b]) / det;
    [
        [minor(1, 1, 2, 2), minor(0, 2, 2, 1), minor(0, 1, 1, 2)],
        [minor(1, 2, 2, 0), minor(0, 0, 2, 2), minor(0, 2, 1, 0)],
        [minor(1, 0, 2, 1), minor(0, 1, 2, 0), minor(0, 0, 1, 1)],
    ]
}

/// The product of two stresses, `a : b`.
pub(super) fn double(a: &V6, b: &V6) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + 2.0 * (a[3] * b[3] + a[4] * b[4] + a[5] * b[5])
}

/// A stress without its mean part.
pub(super) fn deviator(s: &V6) -> V6 {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    [s[0] - mean, s[1] - mean, s[2] - mean, s[3], s[4], s[5]]
}

/// The eigenvalues of a symmetric matrix and its eigenvectors as columns, by
/// Jacobi's rotations: exact to rounding also for equal values.
pub(super) fn eigen(m: &M3) -> ([f64; 3], M3) {
    let (mut a, mut q) = (*m, UNIT);
    let size = a.iter().flatten().fold(0.0f64, |s, x| s.max(x.abs()));
    for _ in 0..12 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() <= 1e-17 * size {
            break;
        }
        for (p, r) in [(0, 1), (0, 2), (1, 2)] {
            rotate(&mut a, &mut q, p, r);
        }
    }
    ([a[0][0], a[1][1], a[2][2]], q)
}

/// One rotation that makes `a[p][r]` zero.
fn rotate(a: &mut M3, q: &mut M3, p: usize, r: usize) {
    if a[p][r] == 0.0 {
        return;
    }
    let half = (a[r][r] - a[p][p]) / (2.0 * a[p][r]);
    let t = half.signum() / (half.abs() + (1.0 + half * half).sqrt());
    let c = 1.0 / (1.0 + t * t).sqrt();
    let s = t * c;
    for row in a.iter_mut().chain(q.iter_mut()) {
        let (x, y) = (row[p], row[r]);
        row[p] = c * x - s * y;
        row[r] = s * x + c * y;
    }
    for k in 0..3 {
        let (x, y) = (a[p][k], a[r][k]);
        a[p][k] = c * x - s * y;
        a[r][k] = s * x + c * y;
    }
    // Rounding must not build up beside the diagonal.
    a[p][r] = 0.0;
    a[r][p] = 0.0;
}
