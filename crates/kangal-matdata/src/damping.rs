// SPDX-License-Identifier: AGPL-3.0-or-later
//! Damping of a material in the forms data comes in
//! (docs/design/material-data.md).

use crate::error::DataError;
use crate::unit::Dimension;
use crate::value::Value;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Damping {
    /// Share of the critical damping, the same at every frequency.
    Ratio(Value),
    /// Loss factor η of a complex stiffness E(1 + iη); at a resonance
    /// η = 2 · ratio.
    LossFactor(Value),
    /// C = mass · M + stiffness · K, with `mass` in 1/s, `stiffness` in s.
    Rayleigh { mass: Value, stiffness: Value },
}

impl Damping {
    /// The damping ratio of a mode with the angular frequency `omega` (rad/s)
    /// at `t` kelvin.
    pub fn ratio_at(&self, t: f64, omega: f64) -> Result<f64, DataError> {
        if !(omega.is_finite() && omega > 0.0) {
            return Err(DataError::BadArgument(omega));
        }
        match self {
            Damping::Ratio(v) => v.non_negative_at(t, Dimension::Ratio),
            Damping::LossFactor(v) => Ok(0.5 * v.non_negative_at(t, Dimension::Ratio)?),
            Damping::Rayleigh { mass, stiffness } => {
                let a = mass.non_negative_at(t, Dimension::Rate)?;
                let b = stiffness.non_negative_at(t, Dimension::Time)?;
                Ok(0.5 * (a / omega + b * omega))
            }
        }
    }

    pub fn values(&self) -> Vec<&Value> {
        match self {
            Damping::Ratio(v) | Damping::LossFactor(v) => vec![v],
            Damping::Rayleigh { mass, stiffness } => vec![mass, stiffness],
        }
    }

    pub fn values_mut(&mut self) -> Vec<&mut Value> {
        match self {
            Damping::Ratio(v) | Damping::LossFactor(v) => vec![v],
            Damping::Rayleigh { mass, stiffness } => vec![mass, stiffness],
        }
    }
}
