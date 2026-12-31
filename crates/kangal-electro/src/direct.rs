// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solutions of positive definite equations of which some unknowns are given:
//! by a factor while it fits into the memory, else by iteration.

use crate::beyond::{Beyond, Joined};
use crate::{ElectroError, SolveOptions};
use kangal_linsolve::{pcg_with, Analysis, Cholesky, Coo, Csr, Preconditioner, SolveError};
use std::cell::RefCell;

/// What an iteration leaves of the right side.
const TOLERANCE: f64 = 1e-10;
const ITERATIONS: usize = 20_000;

/// Numbers the unknowns that are not given.
pub(crate) struct Numbering {
    /// The place of each unknown among the free ones.
    pub place: Vec<Option<u32>>,
    pub count: usize,
}

impl Numbering {
    pub fn of(free: impl Iterator<Item = bool>) -> Numbering {
        let mut count = 0;
        let place = free
            .map(|f| {
                f.then(|| {
                    count += 1;
                    count - 1
                })
            })
            .collect();
        Numbering {
            place,
            count: count as usize,
        }
    }

    /// The free ones of `all`.
    pub fn free<T: Copy + Default>(&self, all: &[T]) -> Vec<T> {
        let mut out = vec![T::default(); self.count];
        for (v, p) in all.iter().zip(&self.place) {
            if let Some(p) = p {
                out[*p as usize] = *v;
            }
        }
        out
    }

    /// `given`, with the free ones from `solved`.
    pub fn all<T: Copy>(&self, solved: &[T], given: &[T]) -> Vec<T> {
        (self.place.iter().zip(given))
            .map(|(p, g)| p.map_or(*g, |p| solved[p as usize]))
            .collect()
    }

    /// The part of `a` between the free unknowns.
    pub fn inner(&self, a: &Csr) -> Csr {
        let mut out = Coo::new(self.count, self.count);
        for (r, row) in self.place.iter().enumerate() {
            let Some(row) = row else { continue };
            for k in a.indptr[r]..a.indptr[r + 1] {
                if let Some(c) = self.place[a.indices[k] as usize] {
                    out.push(*row as usize, c as usize, a.vals[k]);
                }
            }
        }
        out.to_csr()
    }
}

struct Diagonal(Vec<f64>);

impl Preconditioner for Diagonal {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        for ((z, r), d) in z.iter_mut().zip(r).zip(&self.0) {
            *z = r / d;
        }
    }
}

struct ByFactor<'a> {
    factor: &'a Cholesky,
    /// What went wrong while the factor was used.
    failed: RefCell<Option<SolveError>>,
}

impl Preconditioner for ByFactor<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        match self.factor.solve(r) {
            Ok(solved) => z.copy_from_slice(&solved),
            Err(e) => *self.failed.borrow_mut() = Some(e),
        }
    }
}

/// Solves with the factor of the matrix alone: at once when nothing is added
/// to it, else in about as many steps as patterns are added.
pub(crate) fn led_by(
    factor: &Cholesky,
    a: &Joined,
    sides: &[Vec<f64>],
    options: &SolveOptions,
) -> Result<Vec<Vec<f64>>, ElectroError> {
    if a.beyond.is_empty() {
        return Ok(factor.solve_all(sides)?);
    }
    let lead = ByFactor {
        factor,
        failed: RefCell::new(None),
    };
    let one = |b: &Vec<f64>| -> Result<Vec<f64>, ElectroError> {
        let found = pcg_with(a, &lead, b, TOLERANCE, ITERATIONS, options.stopped);
        if let Some(e) = lead.failed.borrow_mut().take() {
            return Err(e.into());
        }
        Ok(found?.x)
    };
    sides.iter().map(one).collect()
}

/// A matrix ready to be solved with.
pub(crate) struct Ready {
    matrix: Csr,
    beyond: Beyond,
    factor: Option<Cholesky>,
}

impl Ready {
    /// `beyond`: what is added to the matrix.
    pub fn new(matrix: Csr, beyond: Beyond, options: &SolveOptions) -> Result<Ready, ElectroError> {
        let mut factor = None;
        if matrix.nrows > 0 {
            let analysis = Analysis::of(&matrix)?;
            if analysis.bytes() <= options.memory {
                factor = Some(analysis.factor(&matrix, options.stopped)?);
            }
        }
        Ok(Ready {
            matrix,
            beyond,
            factor,
        })
    }

    pub fn solve(
        &self,
        sides: &[Vec<f64>],
        options: &SolveOptions,
    ) -> Result<Vec<Vec<f64>>, ElectroError> {
        if self.matrix.nrows == 0 {
            return Ok(sides.to_vec());
        }
        let a = Joined {
            matrix: &self.matrix,
            beyond: &self.beyond,
        };
        if let Some(f) = &self.factor {
            return led_by(f, &a, sides, options);
        }
        let diagonal = self.matrix.diagonal();
        if diagonal.iter().any(|d| !(*d > 0.0)) {
            return Err(kangal_linsolve::SolveError::BadDiagonal.into());
        }
        let m = Diagonal(diagonal);
        let one = |b: &Vec<f64>| -> Result<Vec<f64>, ElectroError> {
            let r = pcg_with(&a, &m, b, TOLERANCE, ITERATIONS, options.stopped)?;
            Ok(r.x)
        };
        sides.iter().map(one).collect()
    }
}
