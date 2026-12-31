// SPDX-License-Identifier: AGPL-3.0-or-later
//! Element matrices put together over the unknowns, and the factor of what comes out:
//! symmetric, but for some unknowns above and for others below zero, which needs
//! no exchange of rows (R. J. Vanderbei 1995).

use crate::error::CoupledError;
use crate::held::Sum;
use crate::Stopped;
use kangal_linsolve::{c64, Analysis, ComplexCsr, ComplexFactor, Csr, SolveError};

/// What may be left of a right side.
const LEFT: f64 = 1e-10;
/// What still counts as solved when refining gets no further.
const ENOUGH: f64 = 1e-7;

/// Values, each a sum of unknowns, and the structure of their equations.
pub(crate) struct System {
    pub of: Vec<Sum>,
    pub pattern: Csr,
    analysis: Analysis,
}

/// Numbers on the structure, and what the given values take to the right side.
#[derive(Clone)]
pub(crate) struct Numbers {
    pub values: Vec<f64>,
    pub right: Vec<f64>,
}

impl System {
    /// `elements`: the values each element ties together.
    pub fn new(of: Vec<Sum>, count: usize, elements: &[Vec<u32>]) -> Result<System, CoupledError> {
        if count == 0 {
            return Err(CoupledError::bad(
                "everything is held: there is nothing to find",
            ));
        }
        let own: Vec<Vec<u32>> = (elements.iter())
            .map(|e| {
                let all = e.iter().flat_map(|d| of[*d as usize].terms());
                let mut all: Vec<u32> = all.map(|t| t.0).collect();
                all.sort_unstable();
                all.dedup();
                all
            })
            .collect();
        let mut on = vec![Vec::new(); count];
        for (e, own) in own.iter().enumerate() {
            own.iter().for_each(|u| on[*u as usize].push(e as u32));
        }
        let mut pattern = Csr {
            nrows: count,
            ncols: count,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for (u, on) in on.iter().enumerate() {
            let all = on.iter().flat_map(|e| own[*e as usize].iter().copied());
            let mut row: Vec<u32> = all.chain([u as u32]).collect();
            row.sort_unstable();
            row.dedup();
            pattern.indices.extend(row);
            pattern.indptr.push(pattern.indices.len());
        }
        pattern.vals = vec![0.0; pattern.indices.len()];
        let analysis = Analysis::of(&pattern)?;
        // Complex numbers take twice as much.
        let bytes = analysis.bytes().saturating_mul(2);
        if bytes > kangal_limits::memory() {
            return Err(SolveError::TooLarge(bytes).into());
        }
        Ok(System {
            of,
            pattern,
            analysis,
        })
    }

    pub fn numbers(&self) -> Numbers {
        Numbers {
            values: vec![0.0; self.pattern.nnz()],
            right: vec![0.0; self.pattern.nrows],
        }
    }

    /// Adds an element matrix, by rows, over the values `on`.
    pub fn add(&self, to: &mut Numbers, on: &[u32], matrix: &[f64]) {
        for (i, a) in on.iter().enumerate() {
            let row = &matrix[i * on.len()..(i + 1) * on.len()];
            for (r, by) in self.of[*a as usize].terms() {
                for (b, k) in on.iter().zip(row) {
                    if *k == 0.0 {
                        continue;
                    }
                    let b = &self.of[*b as usize];
                    to.right[*r as usize] -= by * k * b.fixed;
                    for (c, times) in b.terms() {
                        if let Some(at) = self.pattern.position(*r as usize, *c as usize) {
                            to.values[at] += by * k * times;
                        }
                    }
                }
            }
        }
    }

    /// A right side given for each of the values, over the unknowns.
    pub fn gathered(&self, given: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.pattern.nrows];
        for (sum, v) in self.of.iter().zip(given) {
            for (u, by) in sum.terms() {
                out[*u as usize] += by * v;
            }
        }
        out
    }

    /// All the values from the unknowns; without the given ones when these stand
    /// for a change.
    pub fn spread(&self, x: &[f64], with_given: bool) -> Vec<f64> {
        let of = |s: &Sum| {
            let own: f64 = s.terms().iter().map(|(u, by)| by * x[*u as usize]).sum();
            own + if with_given { s.fixed } else { 0.0 }
        };
        self.of.iter().map(of).collect()
    }

    pub fn factor(&self, values: Vec<c64>, stopped: Stopped) -> Result<Factor<'_>, CoupledError> {
        let matrix = ComplexCsr {
            pattern: &self.pattern,
            values,
        };
        let factor = self.analysis.factor_complex(&matrix, stopped)?;
        Ok(Factor { matrix, factor })
    }

    pub fn factor_real(
        &self,
        values: &[f64],
        stopped: Stopped,
    ) -> Result<Factor<'_>, CoupledError> {
        self.factor(values.iter().map(|v| c64::new(*v, 0.0)).collect(), stopped)
    }
}

pub(crate) struct Factor<'a> {
    matrix: ComplexCsr<'a>,
    factor: ComplexFactor,
}

impl Factor<'_> {
    pub fn solve(&self, b: &[c64]) -> Result<Vec<c64>, SolveError> {
        match self.factor.solve_checked(&self.matrix, b, LEFT) {
            Err(SolveError::NoConvergence(left)) if left <= ENOUGH => {
                self.factor.solve_checked(&self.matrix, b, 2.0 * left)
            }
            found => found,
        }
    }

    pub fn solve_real(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        let b: Vec<c64> = b.iter().map(|v| c64::new(*v, 0.0)).collect();
        Ok(self.solve(&b)?.into_iter().map(|v| v.re).collect())
    }
}
