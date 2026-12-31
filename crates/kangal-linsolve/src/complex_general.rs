// SPDX-License-Identifier: AGPL-3.0-or-later
//! Complex systems whose structure is symmetric and whose numbers are not,
//! as those of waves in one cell of a pattern that repeats. Solutions are
//! refined against the matrix itself. Design:
//! `docs/design/simulation-core.md`, "Without symmetry".

use crate::cholesky::Analysis;
use crate::rounding::{is_all_there_is, length};
use crate::supernodal::{Entries, General, Tree};
use crate::{ComplexCsr, SolveError};
use faer::c64;
use std::sync::Arc;

/// Rounds of refining at most.
const ROUNDS: usize = 8;

/// The factor `L U` of a complex matrix without symmetry.
pub struct GeneralFactor {
    tree: Arc<Tree>,
    place: Arc<Vec<usize>>,
    own: General,
}

impl Analysis {
    /// Factorises `a`, which has the structure this analysis was made of:
    /// with every entry the one across the diagonal, whose number may be
    /// another. It takes four times the memory [`Analysis::bytes`] says.
    pub fn factor_general(
        &self,
        a: &ComplexCsr,
        stopped: &dyn Fn() -> bool,
    ) -> Result<GeneralFactor, SolveError> {
        if a.values.len() != a.pattern.nnz() {
            return Err(SolveError::Shape);
        }
        let entries = Entries {
            pattern: a.pattern,
            values: &a.values,
        };
        Ok(GeneralFactor {
            tree: self.tree.clone(),
            place: self.place.clone(),
            own: General::factor(&self.tree, entries, &self.place, stopped)?,
        })
    }
}

impl GeneralFactor {
    fn once(&self, b: &[c64]) -> Vec<c64> {
        let mut x = vec![c64::default(); b.len()];
        for (v, &at) in b.iter().zip(self.place.iter()) {
            x[at] = *v;
        }
        self.own.solve(&self.tree, &mut x, false);
        self.place.iter().map(|&at| x[at]).collect()
    }

    /// Solves `A x = b` until at most `tolerance` of `b` is left, or as
    /// little as the numbers allow; an error when that is not reached.
    pub fn solve_checked(
        &self,
        a: &ComplexCsr,
        b: &[c64],
        tolerance: f64,
    ) -> Result<Vec<c64>, SolveError> {
        if b.len() != self.place.len() || a.pattern.nrows != b.len() {
            return Err(SolveError::Shape);
        }
        let size = length(b);
        if size == 0.0 {
            return Ok(vec![c64::default(); b.len()]);
        }
        let mut x = self.once(b);
        let mut left = vec![c64::default(); b.len()];
        let mut best = f64::INFINITY;
        for _ in 0..ROUNDS {
            a.matvec(&x, &mut left);
            left.iter_mut().zip(b).for_each(|(l, b)| *l = *b - *l);
            let remainder = length(&left) / size;
            if remainder <= tolerance {
                return Ok(x);
            }
            // Also what is no number ends it.
            if !(remainder < 0.5 * best) {
                let more = || Ok(self.once(&left));
                return match is_all_there_is([remainder, size], a.largest_row(), &x, more)? {
                    true => Ok(x),
                    false => Err(SolveError::NoConvergence(remainder)),
                };
            }
            best = remainder;
            let more = self.once(&left);
            x.iter_mut().zip(more).for_each(|(x, d)| *x += d);
        }
        Err(SolveError::NoConvergence(best))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{never, Csr};

    /// A chain whose links turn the phase one way and back the other, as in a
    /// ring that is cut open: not symmetric.
    #[test]
    fn a_matrix_without_symmetry_is_solved() {
        let n = 60;
        let mut m = Csr {
            nrows: n,
            ncols: n,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        let mut values = Vec::new();
        for r in 0..n {
            for c in 0..n {
                let apart = r.abs_diff(c);
                let v = match apart {
                    0 => c64::new(2.5, -0.1 * (r % 3) as f64),
                    1 | 7 => {
                        let turn = if r < c { 0.6 } else { -0.4 };
                        c64::new(0.0, turn * apart as f64).exp() * -0.7
                    }
                    _ => continue,
                };
                m.indices.push(c as u32);
                values.push(v);
            }
            m.indptr.push(m.indices.len());
        }
        m.vals = vec![0.0; values.len()];
        let analysis = Analysis::of(&m).unwrap();
        let a = ComplexCsr {
            pattern: &m,
            values,
        };
        let wanted: Vec<c64> = (0..n)
            .map(|i| c64::new((i as f64).sin(), 0.3 * i as f64))
            .collect();
        let mut b = vec![c64::default(); n];
        a.matvec(&wanted, &mut b);
        let factor = analysis.factor_general(&a, &never).unwrap();
        let x = factor.solve_checked(&a, &b, 1e-12).unwrap();
        let off = x.iter().zip(&wanted).map(|(x, w)| (*x - *w).norm());
        assert!(off.fold(0.0, f64::max) < 1e-9);
    }
}
