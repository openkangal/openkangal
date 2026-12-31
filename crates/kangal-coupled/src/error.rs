// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CoupledError {
    /// A value cannot be used, or something is missing; in words.
    Bad(String),
    Solve(String),
    Stopped,
}

impl CoupledError {
    pub(crate) fn bad(why: impl Into<String>) -> CoupledError {
        CoupledError::Bad(why.into())
    }
}

impl fmt::Display for CoupledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoupledError::Bad(why) => write!(f, "{why}"),
            CoupledError::Solve(why) => write!(f, "the equations: {why}"),
            CoupledError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for CoupledError {}

impl From<SolveError> for CoupledError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => CoupledError::Stopped,
            e => CoupledError::Solve(e.to_string()),
        }
    }
}
