// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a fatigue case gave no result.

use kangal_matdata::PropertyError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FatigueError {
    /// A value is not usable; what it is.
    BadInput(&'static str),
    /// The stress fields do not belong to the same nodes.
    Sizes { expected: usize, got: usize },
    /// A step of the loading needs one factor for each stress field.
    Factors { cases: usize, given: usize },
    /// The mean stress correction needs a strength that is not given.
    Missing(&'static str),
    /// The material does not give what is asked.
    Material(PropertyError),
    /// A point of the S-N curve, with the mean stress of its tests, lies
    /// above what the mean stress correction allows.
    CurveOverStrength { stress: f64 },
    /// These two choices do not go together; why.
    Together(&'static str),
    /// The user stopped it.
    Stopped,
}

impl fmt::Display for FatigueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FatigueError::BadInput(what) => write!(f, "not usable: {what}"),
            FatigueError::Sizes { expected, got } => write!(
                f,
                "the static cases must share one mesh: {got} nodes instead of {expected}"
            ),
            FatigueError::Factors { cases, given } => {
                write!(f, "a step has {given} factors for {cases} static cases")
            }
            FatigueError::Missing(what) => {
                write!(f, "this mean stress correction needs {what}")
            }
            FatigueError::Material(e) => write!(f, "{e}"),
            FatigueError::CurveOverStrength { stress } => write!(
                f,
                "the S-N curve has a mean stress of {stress:.0} MPa at its top, above the strength of the mean stress correction"
            ),
            FatigueError::Together(why) => write!(f, "{why}"),
            FatigueError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for FatigueError {}

impl From<PropertyError> for FatigueError {
    fn from(e: PropertyError) -> Self {
        FatigueError::Material(e)
    }
}

/// `value` when it is a number above zero.
pub(crate) fn positive(value: f64, what: &'static str) -> Result<f64, FatigueError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(FatigueError::BadInput(what))
    }
}
