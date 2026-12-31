// SPDX-License-Identifier: AGPL-3.0-or-later
//! Samples that send out more than goes in: a passive part cannot. The largest
//! singular value of its parameters is at most 1.

use crate::vector::{NOTHING, ONE};
use crate::Matrix;
use faer::c64;

const TURNS: usize = 60;

/// `s v = w` with the columns of `w` square to each other, by turns of two
/// columns at a time (one-sided Jacobi), and the lengths of the columns.
fn columns_square(s: &Matrix) -> (Matrix, Matrix, Vec<f64>) {
    let n = s.size;
    let (mut w, mut v) = (s.clone(), Matrix::one(n));
    for _ in 0..TURNS {
        let mut most = 0.0f64;
        for p in 0..n {
            for q in p + 1..n {
                let square = |i: usize| -> f64 { (0..n).map(|k| w.at(k, i).norm_sqr()).sum() };
                let (a, b) = (square(p), square(q));
                let c: c64 = (0..n).map(|k| w.at(k, p).conj() * w.at(k, q)).sum();
                let size = c.norm();
                if !(size > 1e-15 * (a * b).sqrt()) || size == 0.0 {
                    continue;
                }
                most = kangal_field::larger(most, size / (a * b).sqrt());
                let phase = c / size;
                let zeta = (b - a) / (2.0 * size);
                let t = zeta.signum() / (zeta.abs() + (1.0 + zeta * zeta).sqrt());
                let cos = 1.0 / (1.0 + t * t).sqrt();
                let sin = cos * t;
                for m in [&mut w, &mut v] {
                    for k in 0..n {
                        let (x, y) = (m.at(k, p), m.at(k, q) * phase.conj());
                        m.set(k, p, x * cos - y * sin);
                        m.set(k, q, x * sin + y * cos);
                    }
                }
            }
        }
        if most < 1e-14 {
            break;
        }
    }
    let length = |i: usize| -> f64 { (0..n).map(|k| w.at(k, i).norm_sqr()).sum() };
    let lengths = (0..n).map(|i| length(i).sqrt()).collect();
    (w, v, lengths)
}

/// The most that can come out over what goes in, as a ratio of waves.
pub fn largest_out(s: &Matrix) -> f64 {
    columns_square(s)
        .2
        .into_iter()
        .fold(0.0, kangal_field::larger)
}

/// The nearest parameters of a part that sends out no more than `most` times
/// what goes in. Samples mended one by one no longer belong to one part in
/// time.
pub fn held(s: &Matrix, most: f64) -> Matrix {
    let (w, v, lengths) = columns_square(s);
    let less = |l: f64| if l > most { most / l } else { 1.0 };
    let n = s.size;
    Matrix::of(n, |i, j| {
        let each = (0..n).map(|k| w.at(i, k) * v.at(j, k).conj() * (ONE * less(lengths[k])));
        each.fold(NOTHING, |a, b| a + b)
    })
}
