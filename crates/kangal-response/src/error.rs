// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a response was refused.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum ResponseError {
    /// A value that is no usable number, in words.
    BadValue(&'static str),
    /// A list does not fit the modes.
    WrongLength {
        what: &'static str,
        expected: usize,
        got: usize,
    },
    /// This mode (from 0) is driven at its own frequency without damping:
    /// the motion has no bound.
    Undamped(usize),
    /// More steps than can be kept.
    TooManySteps(usize),
    /// What was asked for needs a base whose acceleration is given.
    NeedsAcceleration,
    /// The user stopped it.
    Stopped,
}

impl fmt::Display for ResponseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResponseError::BadValue(what) => write!(f, "{what} cannot be used"),
            ResponseError::WrongLength {
                what,
                expected,
                got,
            } => write!(f, "{what}: {got} values instead of {expected}"),
            ResponseError::Undamped(k) => write!(
                f,
                "mode {} has no damping and is driven at its own frequency: the motion would \
                 grow without bound; give it some damping",
                k + 1
            ),
            ResponseError::TooManySteps(n) => write!(
                f,
                "{n} steps are too many; use a longer time step or a shorter time"
            ),
            ResponseError::NeedsAcceleration => {
                write!(f, "the motion of the base must be given as acceleration")
            }
            ResponseError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for ResponseError {}
