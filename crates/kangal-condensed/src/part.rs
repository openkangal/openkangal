// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is condensed: the matrices of a part, and what of it is kept.

use crate::CondenseError;
use kangal_linsolve::Csr;

/// Numbers in the rows of what is kept, squared and summed, above which a
/// place spread over a face fills the memory.
const WIDEST: usize = 50_000_000;

/// A part over its unknowns: symmetric matrices, nothing held.
#[derive(Clone, Debug)]
pub struct Part {
    pub stiffness: Csr,
    pub mass: Csr,
    /// Each row gives one kept number from the unknowns: one that is an
    /// unknown itself has a single 1.
    pub kept: Csr,
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// `a += by b`.
pub(crate) fn add(a: &mut [f64], by: f64, b: &[f64]) {
    for (a, b) in a.iter_mut().zip(b) {
        *a += by * b;
    }
}

/// The sum of `columns`, each `by` times.
pub(crate) fn mixed(columns: &[Vec<f64>], by: &[f64], size: usize) -> Vec<f64> {
    let mut out = vec![0.0; size];
    for (c, b) in columns.iter().zip(by) {
        add(&mut out, *b, c);
    }
    out
}

pub(crate) fn times(a: &Csr, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; a.nrows];
    a.matvec(x, &mut y);
    y
}

impl Part {
    /// How many unknowns it has.
    pub fn size(&self) -> usize {
        self.stiffness.nrows
    }

    pub(crate) fn check(&self) -> Result<(), CondenseError> {
        let n = self.size();
        let square = |a: &Csr| a.nrows == n && a.ncols == n;
        if n == 0 || !square(&self.stiffness) || !square(&self.mass) {
            return Err(CondenseError::BadInput("the matrices of the part"));
        }
        let rows = self.kept.indptr.windows(2).map(|w| w[1] - w[0]);
        if self.kept.ncols != n || self.kept.nrows == 0 || self.kept.nrows >= n {
            return Err(CondenseError::BadInput("the places kept"));
        }
        let wide: usize = rows.map(|r| r * r).sum();
        if wide > WIDEST {
            return Err(CondenseError::TooLarge(16 * wide));
        }
        let all = self.stiffness.vals.iter().chain(&self.mass.vals);
        if !all.chain(&self.kept.vals).all(|v| v.is_finite()) {
            return Err(CondenseError::BadInput("a matrix of the part"));
        }
        Ok(())
    }

    /// Row `r` of what is kept as forces on the unknowns: 1 along it.
    pub(crate) fn push(&self, r: usize) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        for p in self.kept.indptr[r]..self.kept.indptr[r + 1] {
            out[self.kept.indices[p] as usize] += self.kept.vals[p];
        }
        out
    }
}
