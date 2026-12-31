// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why something about a battery was not computed, in words.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum BatteryError {
    /// What is wrong with what was given.
    Input(String),
    /// What was asked for lies outside what the method can say.
    Outside(String),
    /// The equations were not solved.
    NotSolved(String),
    Stopped,
}

impl BatteryError {
    pub(crate) fn input<T>(why: impl Into<String>) -> Result<T, BatteryError> {
        Err(BatteryError::Input(why.into()))
    }
}

impl fmt::Display for BatteryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BatteryError::Input(why)
            | BatteryError::Outside(why)
            | BatteryError::NotSolved(why) => f.write_str(why),
            BatteryError::Stopped => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for BatteryError {}
