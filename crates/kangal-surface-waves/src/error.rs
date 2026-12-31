// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum SkinError {
    /// A value cannot be used; in words, with the name of what it is of.
    BadValue(String),
    /// The skin of the body and why it cannot be used.
    BadSkin(&'static str),
    /// So many unknowns are more than a full matrix can have.
    TooMany(usize),
    /// So many edges in the length of a wave.
    TooFine(f64),
    Solve(String),
    Stopped,
}

impl fmt::Display for SkinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkinError::BadValue(what) => write!(f, "{what} cannot be used"),
            SkinError::BadSkin(why) => write!(f, "the skin of the body {why}"),
            SkinError::TooMany(edges) => write!(
                f,
                "the skin has {edges} edges, more than the {} that can be computed: take larger \
                 elements or a lower frequency",
                crate::MOST_EDGES
            ),
            SkinError::TooFine(per_wave) => write!(
                f,
                "a wave is as long as {per_wave:.0} edges of the skin: the body is far smaller \
                 than the wave, take larger elements or a study of slow fields"
            ),
            SkinError::Solve(why) => write!(f, "solution: {why}"),
            SkinError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for SkinError {}

impl From<SolveError> for SkinError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => SkinError::Stopped,
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                SkinError::Solve("the equations have no single solution".into())
            }
            e => SkinError::Solve(e.to_string()),
        }
    }
}
