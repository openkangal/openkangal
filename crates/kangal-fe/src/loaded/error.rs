// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a study about a loaded state gave no result.

use crate::coupling::CouplingError;
use crate::FeError;
use kangal_linsolve::SolveError;

#[derive(Debug, PartialEq)]
pub enum LoadedError {
    /// A value or a list that does not fit, in words.
    BadInput(&'static str),
    /// The part or a piece of it is not held.
    NotHeld,
    /// The state itself is not stable: the structure buckles, or flies apart,
    /// before what is asked for can happen.
    Unstable,
    /// The two cut faces of a sector do not stay together: they move apart by
    /// this part of the largest displacement.
    CutsApart(f64),
    Fe(FeError),
    Joints(CouplingError),
}

impl From<FeError> for LoadedError {
    fn from(e: FeError) -> Self {
        LoadedError::Fe(e)
    }
}

impl From<SolveError> for LoadedError {
    fn from(e: SolveError) -> Self {
        LoadedError::Fe(FeError::Solve(e))
    }
}

impl From<CouplingError> for LoadedError {
    fn from(e: CouplingError) -> Self {
        match e {
            CouplingError::Solve(e) => e.into(),
            CouplingError::Engine { error, .. } => LoadedError::Fe(error),
            e => LoadedError::Joints(e),
        }
    }
}
