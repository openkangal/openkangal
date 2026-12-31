// SPDX-License-Identifier: AGPL-3.0-or-later
//! Complex symmetric systems, as those of waves: `K - w² M + j w C`. They are
//! not definite, so the factor `L Lᵀ` is made without exchanging rows and
//! every solution can be checked and refined against the matrix itself.
//! Design: `docs/design/simulation-core.md`, "Complex symmetric matrices".

use crate::cholesky::{solve_some, solve_together, Analysis};
use crate::rounding::{is_all_there_is, length};
use crate::supernodal::{Entries, Tree};
use crate::{Csr, SolveError};
use faer::c64;
use std::sync::Arc;

/// Rounds of refinement at most. Each takes the error down by a factor of
/// about the growth of the numbers in the factorisation times the machine
/// precision, so more would not help.
const ROUNDS: usize = 12;

/// A complex symmetric matrix on the structure of a real one.
#[derive(Clone, Debug)]
pub struct ComplexCsr<'a> {
    pub pattern: &'a Csr,
    /// In the order of the values of `pattern`.
    pub values: Vec<c64>,
}

impl<'a> ComplexCsr<'a> {
    /// The sum of matrices, each times its factor. All have the structure of
    /// the first one.
    pub fn sum(terms: &[(c64, &'a Csr)]) -> Result<ComplexCsr<'a>, SolveError> {
        let Some((_, first)) = terms.first() else {
            return Err(SolveError::Shape);
        };
        let mut values = vec![c64::default(); first.nnz()];
        for (factor, m) in terms {
            if m.indptr != first.indptr || m.indices != first.indices {
                return Err(SolveError::Shape);
            }
            for (v, m) in values.iter_mut().zip(&m.vals) {
                *v += *factor * *m;
            }
        }
        Ok(ComplexCsr {
            pattern: first,
            values,
        })
    }

    /// `y = A x`.
    pub fn matvec(&self, x: &[c64], y: &mut [c64]) {
        let a = self.pattern;
        for (r, y) in y.iter_mut().enumerate().take(a.nrows) {
            let row = a.indptr[r]..a.indptr[r + 1];
            let mut sum = c64::default();
            for (v, c) in self.values[row.clone()].iter().zip(&a.indices[row]) {
                sum += *v * x[*c as usize];
            }
            *y = sum;
        }
    }

    /// The largest sum of the sizes in a row.
    pub(crate) fn largest_row(&self) -> f64 {
        let rows = self.pattern.indptr.windows(2);
        let sums = rows.map(|r| {
            self.values[r[0]..r[1]]
                .iter()
                .map(|v| v.norm())
                .sum::<f64>()
        });
        sums.fold(0.0, f64::max)
    }
}

/// The factor of a complex symmetric matrix.
pub struct ComplexFactor {
    tree: Arc<Tree>,
    place: Arc<Vec<usize>>,
    values: Vec<c64>,
}

impl Analysis {
    /// Factorises `a`, which has the structure this analysis was made of. The
    /// numbers take twice the memory [`Analysis::bytes`] says.
    pub fn factor_complex(
        &self,
        a: &ComplexCsr,
        stopped: &dyn Fn() -> bool,
    ) -> Result<ComplexFactor, SolveError> {
        if a.values.len() != a.pattern.nnz() {
            return Err(SolveError::Shape);
        }
        let own = Entries {
            pattern: a.pattern,
            values: &a.values,
        };
        Ok(ComplexFactor {
            tree: self.tree.clone(),
            place: self.place.clone(),
            values: self.numbers(own, None, stopped)?,
        })
    }
}

impl ComplexFactor {
    /// Solves `A x = b`. Where `A` may be far from definite, use
    /// [`ComplexFactor::solve_checked`].
    pub fn solve(&self, b: &[c64]) -> Result<Vec<c64>, SolveError> {
        let mut x = vec![c64::default(); b.len()];
        solve_some(
            &self.tree,
            &self.place,
            &self.values,
            &[b],
            &mut [x.as_mut_slice()],
        )?;
        Ok(x)
    }

    /// [`ComplexFactor::solve`] for several right sides in much less time
    /// than one after the other.
    pub fn solve_all(&self, b: &[Vec<c64>]) -> Result<Vec<Vec<c64>>, SolveError> {
        solve_together(&self.tree, &self.place, &self.values, b)
    }

    /// Solves `A x = b` and refines the solution until what is left of the
    /// right side is at most `tolerance` of it, or as little as the numbers
    /// allow; `a` is the matrix the factor was made of.
    pub fn solve_checked(
        &self,
        a: &ComplexCsr,
        b: &[c64],
        tolerance: f64,
    ) -> Result<Vec<c64>, SolveError> {
        let size = length(b);
        if size == 0.0 {
            return Ok(vec![c64::default(); b.len()]);
        }
        let mut x = self.solve(b)?;
        let mut left = vec![c64::default(); b.len()];
        let mut best = f64::INFINITY;
        for _ in 0..ROUNDS {
            a.matvec(&x, &mut left);
            for (l, b) in left.iter_mut().zip(b) {
                *l = *b - *l;
            }
            let remainder = length(&left) / size;
            if remainder <= tolerance {
                return Ok(x);
            }
            // One that no longer gets better, or is no number.
            if !(remainder < 0.5 * best) {
                let more = || self.solve(&left);
                return match is_all_there_is([remainder, size], a.largest_row(), &x, more)? {
                    true => Ok(x),
                    false => Err(SolveError::NoConvergence(remainder)),
                };
            }
            best = remainder;
            for (x, d) in x.iter_mut().zip(self.solve(&left)?) {
                *x += d;
            }
        }
        Err(SolveError::NoConvergence(best))
    }
}
