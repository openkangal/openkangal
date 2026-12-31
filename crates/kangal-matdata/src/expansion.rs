// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thermal expansion and the free strain it gives
//! (docs/design/material-data.md).

use crate::error::DataError;
use crate::table::check_temperature;
use crate::unit::Dimension;
use crate::value::{Directional, Value};
use serde::{Deserialize, Serialize};

/// What the coefficients of a table mean. For a constant both readings give
/// the same strain.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExpansionKind {
    /// The mean coefficient between `from` (K) and the temperature: the usual
    /// form of data sheets ("20 to 100 °C"). Strain = α(T) · (T − from).
    Mean { from: f64 },
    /// The slope of the strain at the temperature; the strain is its integral.
    Tangent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expansion {
    pub alpha: Directional,
    pub kind: ExpansionKind,
}

impl Expansion {
    /// The free strain along the material axes at `t` kelvin of a body without
    /// strain at `free` kelvin.
    ///
    /// Small strains: the difference of the two strains from the reference of
    /// the table, so a constant gives exactly α · (t − free).
    pub fn strain(&self, t: f64, free: f64) -> Result<[f64; 3], DataError> {
        check_temperature(t)?;
        check_temperature(free)?;
        self.alpha.each(|v| self.strain_of(v, t, free))
    }

    fn strain_of(&self, v: &Value, t: f64, free: f64) -> Result<f64, DataError> {
        let dim = Dimension::PerTemperature;
        match self.kind {
            ExpansionKind::Tangent => v.integral(free, t, dim),
            ExpansionKind::Mean { from } => {
                check_temperature(from)?;
                let (a, b) = (v.at(t, dim)?, v.at(free, dim)?);
                if a == b {
                    return Ok(a * (t - free));
                }
                Ok(a * (t - from) - b * (free - from))
            }
        }
    }
}
