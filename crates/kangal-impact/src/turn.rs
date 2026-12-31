// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turnings as matrices, rows first.

use crate::vec3::{dot, length, V3};

pub(crate) type M3 = [V3; 3];

pub(crate) const UNIT: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub(crate) fn turned_by(m: &M3, v: V3) -> V3 {
    m.map(|row| dot(row, v))
}

pub(crate) fn times(a: &M3, b: &M3) -> M3 {
    let column = |j: usize| [b[0][j], b[1][j], b[2][j]];
    a.map(|row| [0, 1, 2].map(|j| dot(row, column(j))))
}

pub(crate) fn transposed(a: &M3) -> M3 {
    [0, 1, 2].map(|i| [a[0][i], a[1][i], a[2][i]])
}

/// `a` transposed times `b`.
pub(crate) fn transposed_times(a: &M3, b: &M3) -> M3 {
    times(&transposed(a), b)
}

/// The turning about `by`, its length the angle (O. Rodrigues).
pub(crate) fn about(by: V3) -> M3 {
    let angle = length(by);
    let (one, two) = if angle > 1e-6 {
        (angle.sin() / angle, (1.0 - angle.cos()) / (angle * angle))
    } else {
        (1.0 - angle * angle / 6.0, 0.5)
    };
    let [x, y, z] = by;
    let skew = [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]];
    let square = times(&skew, &skew);
    let mut out = UNIT;
    for (i, row) in out.iter_mut().enumerate() {
        for (j, o) in row.iter_mut().enumerate() {
            *o += one * skew[i][j] + two * square[i][j];
        }
    }
    out
}

/// What [`about`] makes `m` from; for less than half a turn.
pub(crate) fn logarithm(m: &M3) -> V3 {
    let half = [
        0.5 * (m[2][1] - m[1][2]),
        0.5 * (m[0][2] - m[2][0]),
        0.5 * (m[1][0] - m[0][1]),
    ];
    let sine = length(half);
    let cosine = 0.5 * (m[0][0] + m[1][1] + m[2][2] - 1.0);
    let factor = if sine > 1e-9 {
        sine.atan2(cosine) / sine
    } else {
        1.0
    };
    half.map(|v| factor * v)
}

/// The own axes of a symmetric matrix as the rows of a turning, and its values
/// along them (C. G. J. Jacobi 1846).
pub(crate) fn axes_of(mut a: M3) -> (M3, V3) {
    let mut axes = UNIT;
    for _ in 0..30 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let half = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
            let t = half.signum() / (half.abs() + (1.0 + half * half).sqrt());
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;
            let mut turn = UNIT;
            (turn[p][p], turn[q][q], turn[p][q], turn[q][p]) = (c, c, -s, s);
            a = times(&times(&turn, &a), &transposed(&turn));
            axes = times(&turn, &axes);
        }
    }
    (axes, [a[0][0], a[1][1], a[2][2]])
}

/// `None` for a matrix that presses space flat.
pub(crate) fn inverse(m: &M3) -> Option<M3> {
    let cofactor = |i: usize, j: usize| {
        let (a, b) = ((i + 1) % 3, (i + 2) % 3);
        let (c, d) = ((j + 1) % 3, (j + 2) % 3);
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let whole: f64 = (0..3).map(|j| m[0][j] * cofactor(0, j)).sum();
    let size = m.iter().map(|r| length(*r)).fold(0.0, f64::max);
    if whole.abs() <= 1e-9 * size.powi(3) || !whole.is_finite() {
        return None;
    }
    Some([0, 1, 2].map(|i| [0, 1, 2].map(|j| cofactor(j, i) / whole)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turning_and_back() {
        let by = [0.3, -1.1, 0.7];
        let turn = about(by);
        let back = logarithm(&turn);
        assert!(by.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-12));
        let unit = transposed_times(&turn, &turn);
        let inverse = times(&inverse(&turn).unwrap(), &turn);
        for m in [unit, inverse] {
            let off = m.iter().flatten().zip(UNIT.iter().flatten());
            assert!(off.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max) < 1e-12);
        }
        // A quarter turn about z takes x to y.
        let quarter = turned_by(
            &about([0.0, 0.0, std::f64::consts::FRAC_PI_2]),
            [1.0, 0.0, 0.0],
        );
        assert!((quarter[1] - 1.0).abs() < 1e-12);
        assert!(inverse_of_a_line().is_none());
    }

    #[test]
    fn the_own_axes_of_a_matrix() {
        let turn = about([0.4, -0.2, 1.3]);
        let values = [[3.0, 0.0, 0.0], [0.0, 5.0, 0.0], [0.0, 0.0, 11.0]];
        let a = times(&times(&turn, &values), &transposed(&turn));
        let (axes, own) = axes_of(a);
        let mut sorted = own;
        sorted.sort_by(f64::total_cmp);
        assert!(sorted
            .iter()
            .zip([3.0, 5.0, 11.0])
            .all(|(a, b)| (a - b).abs() < 1e-12));
        let back = times(&times(&axes, &a), &transposed(&axes));
        for (i, row) in back.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let want = if i == j { own[i] } else { 0.0 };
                assert!((v - want).abs() < 1e-12);
            }
        }
    }

    fn inverse_of_a_line() -> Option<M3> {
        inverse(&[[0.0; 3], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]])
    }
}
