// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small symmetric matrices without negative directions: how the weights of
//! the patterns go together on average.

/// A full symmetric matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Symmetric {
    size: usize,
    values: Vec<f64>,
}

impl Symmetric {
    pub fn zero(size: usize) -> Symmetric {
        Symmetric {
            size,
            values: vec![0.0; size * size],
        }
    }

    pub fn from_fn(size: usize, of: impl Fn(usize, usize) -> f64) -> Symmetric {
        let values = (0..size * size).map(|at| of(at / size, at % size));
        Symmetric {
            size,
            values: values.collect(),
        }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.values[i * self.size + j]
    }

    /// Adds `v` to the entry `(i, j)`, on one side only.
    pub(crate) fn add(&mut self, i: usize, j: usize, v: f64) {
        self.values[i * self.size + j] += v;
    }

    /// Copies the lower triangle to the upper one.
    pub(crate) fn mirror(&mut self) {
        for i in 0..self.size {
            for j in 0..i {
                self.values[j * self.size + i] = self.values[i * self.size + j];
            }
        }
    }

    /// Vectors whose squares add up to the matrix, `A = sum(c c')`: a
    /// Cholesky factor that takes the largest pivot first and ends when
    /// nothing but rounding is left.
    pub fn roots(&self) -> Vec<Vec<f64>> {
        let n = self.size;
        // Scaled to a diagonal of 1, so weights of very different size are
        // all kept.
        let scale: Vec<f64> = (0..n).map(|i| self.at(i, i).max(0.0).sqrt()).collect();
        let part = |i: usize, j: usize| {
            let by = scale[i] * scale[j];
            if by > 0.0 {
                self.at(i, j) / by
            } else {
                0.0
            }
        };
        let mut left: Vec<f64> = (0..n).map(|i| part(i, i)).collect();
        let mut out: Vec<Vec<f64>> = Vec::new();
        while let Some(p) = (0..n).max_by(|a, b| left[*a].total_cmp(&left[*b])) {
            if left[p] <= 1e-13 || out.len() == n {
                break;
            }
            let length = left[p].sqrt();
            let entry = |i: usize| {
                let known: f64 = out.iter().map(|c| c[i] * c[p]).sum();
                (part(i, p) - known) / length
            };
            let column: Vec<f64> = (0..n).map(entry).collect();
            for (l, c) in left.iter_mut().zip(&column) {
                *l -= c * c;
            }
            left[p] = 0.0;
            out.push(column);
        }
        for column in &mut out {
            column.iter_mut().zip(&scale).for_each(|(c, s)| *c *= s);
        }
        out
    }
}
