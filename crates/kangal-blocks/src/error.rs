// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fmt;

/// Why a diagram cannot be computed, in words, with the block it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockError {
    /// It is not drawn so that it can be.
    Drawn(String),
    /// The equations have no solution, or none that is found.
    Unsolved(String),
    Stopped,
}

impl BlockError {
    pub(crate) fn drawn<T>(why: impl Into<String>) -> Result<T, BlockError> {
        Err(BlockError::Drawn(why.into()))
    }

    pub(crate) fn unsolved<T>(why: impl Into<String>) -> Result<T, BlockError> {
        Err(BlockError::Unsolved(why.into()))
    }
}

impl fmt::Display for BlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BlockError::Drawn(why) | BlockError::Unsolved(why) => f.write_str(why),
            BlockError::Stopped => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for BlockError {}
