// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a filling cannot be computed.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum MouldError {
    /// The mesh has no tetrahedra, or some without volume.
    Mesh,
    /// No gate lies on the part.
    NoGate,
    /// A value that makes no sense, by its name.
    Value(&'static str),
    /// The melt freezes before it is in the part: its temperature is not
    /// above the one at which it stops flowing.
    Frozen,
    Solve(SolveError),
    Stopped,
}

impl From<SolveError> for MouldError {
    fn from(e: SolveError) -> MouldError {
        match e {
            SolveError::Stopped => MouldError::Stopped,
            other => MouldError::Solve(other),
        }
    }
}

impl fmt::Display for MouldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MouldError::Mesh => write!(f, "the mesh of the part has no volume"),
            MouldError::NoGate => write!(f, "no gate lies on the part"),
            MouldError::Value(what) => write!(f, "{what} makes no sense"),
            MouldError::Frozen => write!(
                f,
                "the melt is not warmer than the temperature at which it stops flowing"
            ),
            MouldError::Solve(e) => write!(f, "the equations of the pressure are not solved: {e}"),
            MouldError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for MouldError {}
