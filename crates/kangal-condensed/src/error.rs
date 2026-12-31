// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a part cannot be condensed, or a file not be read.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CondenseError {
    /// Something that was given does not fit the rest, in words.
    BadInput(&'static str),
    /// With the kept places held it can still move as a whole.
    Loose,
    /// The kept places do not lead their unknowns apart from each other: two
    /// of them stand on the same stiff piece.
    Tied,
    /// The factor would need this many bytes, more than allowed.
    TooLarge(usize),
    /// What a file says is not such a matrix, in words.
    Unreadable(String),
    Solve(String),
    Stopped,
}

impl fmt::Display for CondenseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CondenseError::BadInput(what) => write!(f, "{what} cannot be used"),
            CondenseError::Loose => {
                write!(
                    f,
                    "with its kept places held the part can still move as a whole"
                )
            }
            CondenseError::Tied => write!(
                f,
                "two kept places stand on one stiff piece, so they cannot move apart"
            ),
            CondenseError::TooLarge(_) => write!(f, "it needs too much memory"),
            CondenseError::Unreadable(why) => write!(f, "{why}"),
            CondenseError::Solve(why) => write!(f, "{why}"),
            CondenseError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for CondenseError {}

impl From<SolveError> for CondenseError {
    fn from(e: SolveError) -> CondenseError {
        match e {
            SolveError::Stopped => CondenseError::Stopped,
            SolveError::TooLarge(bytes) => CondenseError::TooLarge(bytes),
            other => CondenseError::Solve(other.to_string()),
        }
    }
}
