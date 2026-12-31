// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum WaveError {
    /// A value cannot be used; in words, with the name of what it is of.
    BadValue(String),
    /// The mesh does not fit the model.
    BadMesh(String),
    /// Something about a port; its name and what is wrong.
    Port(String, String),
    /// Nothing is there for a wave to be in.
    NoSpace,
    /// The equations need more memory than there is.
    TooLarge,
    Solve(String),
    Stopped,
}

impl fmt::Display for WaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WaveError::BadValue(what) => write!(f, "{what} cannot be used"),
            WaveError::BadMesh(why) => write!(f, "the mesh: {why}"),
            WaveError::Port(name, why) => write!(f, "{name}: {why}"),
            WaveError::NoSpace => write!(
                f,
                "there is no body a wave can be in: every one is made of metal"
            ),
            WaveError::TooLarge => write!(
                f,
                "the equations need too much memory; use larger elements or a lower frequency"
            ),
            WaveError::Solve(why) => write!(f, "solution: {why}"),
            WaveError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for WaveError {}

impl From<SolveError> for WaveError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => WaveError::Stopped,
            SolveError::TooLarge(_) => WaveError::TooLarge,
            SolveError::NoConvergence(left) => WaveError::Solve(format!(
                "the equations could not be met (an error of {left:.1e} is left)"
            )),
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                WaveError::Solve("the equations have no single solution".into())
            }
            e => WaveError::Solve(e.to_string()),
        }
    }
}
