// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a slice has no result.

use kangal_field::flat::FlatFault;
use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum FlatError {
    Mesh(FlatFault),
    /// The elastic constants of this body belong to no material.
    BadMaterial(usize),
    /// A value cannot be used; in words.
    BadValue(String),
    /// A line or node that is not there.
    BadReference(String),
    /// So many pieces of the slice can move as a whole.
    Loose(usize),
    Solve(SolveError),
}

impl fmt::Display for FlatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlatError::Mesh(fault) => fault.fmt(f),
            FlatError::BadMaterial(body) => write!(
                f,
                "the elastic constants of the material of body {body} cannot be used"
            ),
            FlatError::BadValue(what) => write!(f, "{what}"),
            FlatError::BadReference(what) => write!(f, "{what} does not exist"),
            FlatError::Loose(1) => write!(
                f,
                "the slice can still move or turn as a whole; hold it at more places"
            ),
            FlatError::Loose(count) => write!(
                f,
                "{count} pieces of the slice can still move or turn as a whole; hold each of them"
            ),
            FlatError::Solve(SolveError::Stopped) => write!(f, "stopped"),
            FlatError::Solve(SolveError::TooLarge(_)) => {
                write!(f, "the equations need too much memory; use larger elements")
            }
            FlatError::Solve(why) => write!(f, "the equations are not solved: {why}"),
        }
    }
}

impl std::error::Error for FlatError {}

impl From<FlatFault> for FlatError {
    fn from(fault: FlatFault) -> FlatError {
        FlatError::Mesh(fault)
    }
}

impl From<SolveError> for FlatError {
    fn from(why: SolveError) -> FlatError {
        FlatError::Solve(why)
    }
}
