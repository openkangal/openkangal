// SPDX-License-Identifier: AGPL-3.0-or-later
//! What can be wrong with a board.

use kangal_linsolve::SolveError;
use kangal_response::ResponseError;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum BoardError {
    /// A value that cannot be, in words.
    BadValue(String),
    /// Nothing takes the heat away, so there is no steady temperature.
    NoWayOut,
    /// The temperatures did not settle; how far they still moved, K.
    NotSettled(f64),
    /// Nothing holds the board.
    Free,
    Solve(String),
    Stopped,
}

impl fmt::Display for BoardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BoardError::BadValue(what) => write!(f, "{what}"),
            BoardError::NoWayOut => write!(
                f,
                "nothing takes the heat away: give the board air, radiation or a cold wall"
            ),
            BoardError::NotSettled(by) => write!(
                f,
                "the temperatures did not settle; they still changed by {by:.2} K"
            ),
            BoardError::Free => write!(
                f,
                "nothing holds the board: say at which holes or edges it is held"
            ),
            BoardError::Solve(why) => write!(f, "the equations were not solved: {why}"),
            BoardError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for BoardError {}

impl From<SolveError> for BoardError {
    fn from(e: SolveError) -> BoardError {
        match e {
            SolveError::Stopped => BoardError::Stopped,
            e => BoardError::Solve(e.to_string()),
        }
    }
}

impl From<ResponseError> for BoardError {
    fn from(e: ResponseError) -> BoardError {
        match e {
            ResponseError::Stopped => BoardError::Stopped,
            e => BoardError::Solve(e.to_string()),
        }
    }
}

pub(crate) fn bad(what: impl Into<String>) -> BoardError {
    BoardError::BadValue(what.into())
}
