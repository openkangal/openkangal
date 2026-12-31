// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a bearing could not be computed.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BearingError {
    /// A value is not usable; what it is.
    BadInput(&'static str),
    /// No place of the ring was found at which it carries the load.
    NoBalance,
}

impl fmt::Display for BearingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BearingError::BadInput(what) => write!(f, "not usable: {what}"),
            BearingError::NoBalance => {
                write!(f, "the bearing finds no place in which it carries the load")
            }
        }
    }
}

impl std::error::Error for BearingError {}

/// Refuses `what` unless it is a number above zero.
pub(crate) fn positive(value: f64, what: &'static str) -> Result<(), BearingError> {
    check(value.is_finite() && value > 0.0, what)
}

/// Refuses `what` unless it is a number of zero or more.
pub(crate) fn not_negative(value: f64, what: &'static str) -> Result<(), BearingError> {
    check(value.is_finite() && value >= 0.0, what)
}

pub(crate) fn check(good: bool, what: &'static str) -> Result<(), BearingError> {
    if good {
        Ok(())
    } else {
        Err(BearingError::BadInput(what))
    }
}
