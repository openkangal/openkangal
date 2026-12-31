// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a joint could not be judged.

use kangal_fatigue::FatigueError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FastenError {
    /// A value is not usable; what it is.
    BadInput(&'static str),
    /// The life of a seam could not be computed.
    Fatigue(FatigueError),
}

impl fmt::Display for FastenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FastenError::BadInput(what) => write!(f, "not usable: {what}"),
            FastenError::Fatigue(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FastenError {}

impl From<FatigueError> for FastenError {
    fn from(e: FatigueError) -> Self {
        FastenError::Fatigue(e)
    }
}

/// `value` when it is a number above zero.
pub(crate) fn positive(value: f64, what: &'static str) -> Result<f64, FastenError> {
    check(value.is_finite() && value > 0.0, what)?;
    Ok(value)
}

/// `value` when it is a number of zero or more.
pub(crate) fn not_negative(value: f64, what: &'static str) -> Result<f64, FastenError> {
    check(value.is_finite() && value >= 0.0, what)?;
    Ok(value)
}

pub(crate) fn check(good: bool, what: &'static str) -> Result<(), FastenError> {
    if good {
        Ok(())
    } else {
        Err(FastenError::BadInput(what))
    }
}
