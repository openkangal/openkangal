// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small full matrix, factorised: the coarsest level of the multigrid.

use super::Matrix;

#[derive(Debug, Default)]
pub(super) struct Dense {
    n: usize,
    lu: Vec<f64>,
    order: Vec<usize>,
}

impl Dense {
    /// Gauss with row exchange. A direction the matrix does not act on (the
    /// level of the pressure in a closed room) is left at zero.
    pub fn new(m: &Matrix) -> Dense {
        let n = m.pattern.rows();
        let mut lu = vec![0.0; n * n];
        for i in 0..n {
            for k in m.pattern.row(i) {
                lu[i * n + m.pattern.cols[k] as usize] = m.values[k];
            }
        }
        let largest = lu.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        let mut order: Vec<usize> = (0..n).collect();
        for c in 0..n {
            let best = (c..n).max_by(|a, b| {
                let of = |r: &usize| lu[r * n + c].abs();
                of(a).total_cmp(&of(b))
            });
            let best = best.unwrap_or(c);
            if best != c {
                (0..n).for_each(|k| lu.swap(c * n + k, best * n + k));
                order.swap(c, best);
            }
            let pivot = lu[c * n + c];
            if pivot.abs() <= 1e-12 * largest {
                lu[c * n + c] = 0.0;
                continue;
            }
            for r in c + 1..n {
                let f = lu[r * n + c] / pivot;
                lu[r * n + c] = f;
                if f != 0.0 {
                    for k in c + 1..n {
                        lu[r * n + k] -= f * lu[c * n + k];
                    }
                }
            }
        }
        Dense { n, lu, order }
    }

    pub fn solve(&self, b: &[f64], x: &mut [f64]) {
        let (n, a) = (self.n, &self.lu);
        for i in 0..n {
            let known: f64 = (0..i).map(|k| a[i * n + k] * x[k]).sum();
            x[i] = b[self.order[i]] - known;
        }
        for i in (0..n).rev() {
            let known: f64 = (i + 1..n).map(|k| a[i * n + k] * x[k]).sum();
            let pivot = a[i * n + i];
            x[i] = if pivot == 0.0 {
                0.0
            } else {
                (x[i] - known) / pivot
            };
        }
    }
}
