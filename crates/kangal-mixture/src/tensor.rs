// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stiffnesses as 6x6 matrices in the order `11 22 33 23 13 12` with a factor
//! of the root of two on shear stress and on the shear strain of the tensor.
//! Products of such matrices are products of the tensors.

use std::f64::consts::SQRT_2;

pub type Matrix6 = [[f64; 6]; 6];
pub(crate) type Vector6 = [f64; 6];
/// A turn, or a table of directions.
pub(crate) type Matrix3 = [[f64; 3]; 3];
/// All 81 parts of a stiffness.
pub(crate) type Tensor4 = [[[[f64; 3]; 3]; 3]; 3];

pub(crate) const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];
pub(crate) const FACTOR: Vector6 = [1.0, 1.0, 1.0, SQRT_2, SQRT_2, SQRT_2];

pub(crate) fn one() -> Matrix6 {
    let mut out = [[0.0; 6]; 6];
    for (i, row) in out.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    out
}

/// `a A + b B`.
pub(crate) fn sum(a: f64, m: &Matrix6, b: f64, n: &Matrix6) -> Matrix6 {
    let mut out = *m;
    for (row, other) in out.iter_mut().zip(n) {
        for (v, w) in row.iter_mut().zip(other) {
            *v = a * *v + b * w;
        }
    }
    out
}

pub(crate) fn product(m: &Matrix6, n: &Matrix6) -> Matrix6 {
    let mut out = [[0.0; 6]; 6];
    for (row, own) in out.iter_mut().zip(m) {
        for (v, other) in own.iter().zip(n) {
            row.iter_mut().zip(other).for_each(|(o, w)| *o += v * w);
        }
    }
    out
}

pub(crate) fn times(m: &Matrix6, v: &Vector6) -> Vector6 {
    m.map(|row| row.iter().zip(v).map(|(a, b)| a * b).sum())
}

pub(crate) fn turned_over(m: &Matrix6) -> Matrix6 {
    let mut out = [[0.0; 6]; 6];
    for (r, row) in m.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            out[c][r] = *v;
        }
    }
    out
}

/// The inverse by elimination with the largest pivot; none when there is none.
pub(crate) fn inverse(m: &Matrix6) -> Option<Matrix6> {
    let mut a = *m;
    let mut out = one();
    let largest = m.iter().flatten().fold(0.0f64, |s, v| s.max(v.abs()));
    for c in 0..6 {
        let pivot = (c..6).max_by(|r, s| a[*r][c].abs().total_cmp(&a[*s][c].abs()))?;
        a.swap(c, pivot);
        out.swap(c, pivot);
        let own = a[c][c];
        // Not `<=`: what is no number is refused too.
        let is_usable = own.abs() > 1e-14 * largest;
        if !is_usable {
            return None;
        }
        for k in 0..6 {
            a[c][k] /= own;
            out[c][k] /= own;
        }
        for r in (0..6).filter(|r| *r != c) {
            let by = a[r][c];
            for k in 0..6 {
                a[r][k] -= by * a[c][k];
                out[r][k] -= by * out[c][k];
            }
        }
    }
    Some(out)
}

pub(crate) fn whole(m: &Matrix6) -> Tensor4 {
    let mut out = [[[[0.0; 3]; 3]; 3]; 3];
    for (a, (i, j)) in PAIRS.into_iter().enumerate() {
        for (b, (k, l)) in PAIRS.into_iter().enumerate() {
            let v = m[a][b] / FACTOR[a] / FACTOR[b];
            for (p, q) in [(i, j), (j, i)] {
                for (r, s) in [(k, l), (l, k)] {
                    out[p][q][r][s] = v;
                }
            }
        }
    }
    out
}

/// From the parts `of(i, j, k, l)`.
pub(crate) fn matrix(of: impl Fn(usize, usize, usize, usize) -> f64) -> Matrix6 {
    let mut out = [[0.0; 6]; 6];
    for (a, (i, j)) in PAIRS.into_iter().enumerate() {
        for (b, (k, l)) in PAIRS.into_iter().enumerate() {
            out[a][b] = of(i, j, k, l) * FACTOR[a] * FACTOR[b];
        }
    }
    out
}

/// What turns 6-vectors as `turn` turns the axes; its rows are the turned
/// ones. A stiffness turns to `T C Tᵀ`.
fn turner(turn: &Matrix3) -> Matrix6 {
    let mut out = [[0.0; 6]; 6];
    for (a, (i, j)) in PAIRS.into_iter().enumerate() {
        for (b, (p, q)) in PAIRS.into_iter().enumerate() {
            let straight = turn[i][p] * turn[j][q];
            let crossed = turn[i][q] * turn[j][p];
            // The mean of both orders, and two of them for a mixed pair.
            out[a][b] = match p == q {
                true => straight * FACTOR[a],
                false => 0.5 * (straight + crossed) * FACTOR[a] * FACTOR[b],
            };
        }
    }
    out
}

pub(crate) fn turned(m: &Matrix6, turn: &Matrix3) -> Matrix6 {
    let t = turner(turn);
    product(&product(&t, m), &turned_over(&t))
}

pub(crate) fn turned_vector(v: &Vector6, turn: &Matrix3) -> Vector6 {
    times(&turner(turn), v)
}

/// Turned about axis 3 by `angle`, from 1 to 2.
pub(crate) fn about_3(angle: f64) -> Matrix3 {
    let (s, c) = angle.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// Turned about axis 2 by `angle`.
pub(crate) fn about_2(angle: f64) -> Matrix3 {
    let (s, c) = angle.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the sum over all 81 parts.
    #[test]
    fn a_turned_stiffness_is_the_turned_tensor() {
        let mut m = [[0.0; 6]; 6];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = 1.0 + (r * c) as f64 + if r == c { 20.0 + r as f64 } else { 0.0 };
            }
        }
        let turn = {
            let (a, b) = (about_3(0.4), about_2(-0.7));
            let mut out = [[0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    out[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
                }
            }
            out
        };
        let all = whole(&m);
        let slow = matrix(|i, j, k, l| {
            let mut sum = 0.0;
            for p in 0..3 {
                for q in 0..3 {
                    for r in 0..3 {
                        for s in 0..3 {
                            let by = turn[i][p] * turn[j][q] * turn[k][r] * turn[l][s];
                            sum += by * all[p][q][r][s];
                        }
                    }
                }
            }
            sum
        });
        let fast = turned(&m, &turn);
        for (a, b) in fast.iter().flatten().zip(slow.iter().flatten()) {
            assert!((a - b).abs() < 1e-11, "{a} for {b}");
        }
        let back = inverse(&m).unwrap();
        let full = product(&m, &back);
        for (a, b) in full.iter().flatten().zip(one().iter().flatten()) {
            assert!((a - b).abs() < 1e-12);
        }
    }
}
