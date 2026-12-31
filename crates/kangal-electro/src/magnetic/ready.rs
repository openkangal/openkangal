// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the vector potential ready to be solved: a factor of
//! all of them while it fits into the memory. Else iterations led by a factor
//! of those of the edges alone, which hold all that is wide in the field, and
//! by the diagonal for the unknowns of the faces, which reach no further than
//! two elements.

use crate::beyond::Joined;
use crate::direct::{led_by, Numbering};
use crate::{ElectroError, SolveOptions};
use kangal_linsolve::{pcg_with, Analysis, Cholesky, Csr, Preconditioner, SolveError};
use std::cell::RefCell;

const TOLERANCE: f64 = 1e-9;
const ITERATIONS: usize = 5000;

pub(super) enum Lead {
    Whole(Cholesky),
    Edges(ByEdges),
}

pub(super) struct ByEdges {
    factor: Cholesky,
    /// Places of the unknowns of edges; the others have none.
    place: Vec<Option<u32>>,
    /// Of the others.
    diagonal: Vec<f64>,
    /// What went wrong while the factor was used.
    failed: RefCell<Option<SolveError>>,
}

impl Preconditioner for ByEdges {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        let mut side = Vec::with_capacity(r.len());
        for ((z, r), (p, d)) in z
            .iter_mut()
            .zip(r)
            .zip(self.place.iter().zip(&self.diagonal))
        {
            match p {
                Some(_) => side.push(*r),
                None => *z = r / d,
            }
        }
        match self.factor.solve(&side) {
            Ok(solved) => {
                for (z, p) in z.iter_mut().zip(&self.place) {
                    if let Some(p) = p {
                        *z = solved[*p as usize];
                    }
                }
            }
            Err(e) => *self.failed.borrow_mut() = Some(e),
        }
    }
}

impl Lead {
    /// `is_edge`: is an unknown that of an edge?
    pub fn new(
        a: &Csr,
        is_edge: impl Iterator<Item = bool>,
        options: &SolveOptions,
    ) -> Result<Option<Lead>, ElectroError> {
        if a.nrows == 0 {
            return Ok(None);
        }
        let analysis = Analysis::of(a)?;
        if analysis.bytes() <= options.memory {
            let factor = analysis.factor(a, options.stopped)?;
            return Ok(Some(Lead::Whole(factor)));
        }
        let numbers = Numbering::of(is_edge);
        let edges = numbers.inner(a);
        let analysis = Analysis::of(&edges)?;
        if numbers.count == a.nrows || analysis.bytes() > options.memory {
            return Err(ElectroError::TooLarge);
        }
        let diagonal = a.diagonal();
        if diagonal.iter().any(|d| !(*d > 0.0)) {
            return Err(SolveError::BadDiagonal.into());
        }
        Ok(Some(Lead::Edges(ByEdges {
            factor: analysis.factor(&edges, options.stopped)?,
            place: numbers.place,
            diagonal,
            failed: RefCell::new(None),
        })))
    }

    pub fn solve(
        &self,
        a: Joined,
        sides: &[Vec<f64>],
        options: &SolveOptions,
    ) -> Result<Vec<Vec<f64>>, ElectroError> {
        let edges = match self {
            Lead::Whole(factor) => return led_by(factor, &a, sides, options),
            Lead::Edges(edges) => edges,
        };
        let one = |b: &Vec<f64>| -> Result<Vec<f64>, ElectroError> {
            let found = pcg_with(&a, edges, b, TOLERANCE, ITERATIONS, options.stopped);
            if let Some(e) = edges.failed.borrow_mut().take() {
                return Err(e.into());
            }
            Ok(found?.x)
        };
        sides.iter().map(one).collect()
    }
}
