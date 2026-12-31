// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value over temperature: how it runs between the given points and what
//! holds outside them (docs/design/material-data.md).

use crate::error::DataError;
use crate::unit::TemperatureUnit;
use serde::{Deserialize, Serialize};

/// Temperatures closer than this (K) to an end of the table count as on it,
/// so a conversion between scales never falls off the end.
const END_TOLERANCE: f64 = 1e-6;

/// The run of the value between two points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    /// Each value holds from its temperature up to the next one.
    Step,
}

/// What holds below the first and above the last temperature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outside {
    /// No value there: asking is an error.
    #[default]
    Refuse,
    /// The value of the nearest end.
    Hold,
    /// The straight line through the two points of that end (of a step table
    /// or a single point: the end value).
    Extrapolate,
}

/// Values at rising temperatures.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub temperature_unit: TemperatureUnit,
    pub temperatures: Vec<f64>,
    pub values: Vec<f64>,
    pub interpolation: Interpolation,
    pub outside: Outside,
}

pub(crate) fn check_temperature(t: f64) -> Result<(), DataError> {
    if t.is_finite() && t > 0.0 {
        Ok(())
    } else {
        Err(DataError::BadTemperature(t))
    }
}

impl Table {
    /// Points at temperatures of `unit`; linear between them, refused outside.
    pub fn new(unit: TemperatureUnit, points: &[(f64, f64)]) -> Table {
        Table {
            temperature_unit: unit,
            temperatures: points.iter().map(|p| p.0).collect(),
            values: points.iter().map(|p| p.1).collect(),
            ..Table::default()
        }
    }

    pub fn outside(mut self, rule: Outside) -> Table {
        self.outside = rule;
        self
    }

    pub fn interpolation(mut self, rule: Interpolation) -> Table {
        self.interpolation = rule;
        self
    }

    /// The temperatures in kelvin.
    pub fn kelvins(&self) -> Vec<f64> {
        self.temperatures
            .iter()
            .map(|&t| self.temperature_unit.to_kelvin(t))
            .collect()
    }

    /// Is the table well formed: as many values as temperatures, all numbers,
    /// the temperatures rising?
    pub fn check(&self) -> Result<(), DataError> {
        if self.temperatures.len() != self.values.len() {
            return Err(DataError::TableLengths {
                temperatures: self.temperatures.len(),
                values: self.values.len(),
            });
        }
        if self.temperatures.is_empty() {
            return Err(DataError::EmptyTable);
        }
        if self.values.iter().any(|v| !v.is_finite()) {
            return Err(DataError::NotANumber);
        }
        let k = self.kelvins();
        k.iter().try_for_each(|&t| check_temperature(t))?;
        if k.windows(2).any(|w| w[1] <= w[0]) {
            return Err(DataError::TemperaturesNotRising);
        }
        Ok(())
    }

    /// The value at `t` kelvin, in the unit of the table's values.
    pub fn at(&self, t: f64) -> Result<f64, DataError> {
        self.check()?;
        check_temperature(t)?;
        let (k, v) = (self.kelvins(), &self.values);
        let last = k.len() - 1;
        let (below, above) = (t < k[0], t > k[last]);
        if below || above {
            let (min, max) = (k[0], k[last]);
            let near = t > min - END_TOLERANCE && t < max + END_TOLERANCE;
            let end = if below { 0 } else { last };
            if near || self.outside == Outside::Hold {
                return Ok(v[end]);
            }
            if self.outside == Outside::Refuse {
                return Err(DataError::OutsideTable { at: t, min, max });
            }
            if last == 0 || self.interpolation == Interpolation::Step {
                return Ok(v[end]);
            }
            let i = if below { 0 } else { last - 1 };
            let far = line((k[i], v[i]), (k[i + 1], v[i + 1]), t);
            return far.is_finite().then_some(far).ok_or(DataError::NotANumber);
        }
        // The last point at or below t.
        let i = k.partition_point(|&x| x <= t) - 1;
        if i == last || k[i] == t || self.interpolation == Interpolation::Step {
            return Ok(v[i]);
        }
        Ok(line((k[i], v[i]), (k[i + 1], v[i + 1]), t))
    }
}

/// The straight line through `a` and `b` at `x`.
pub(crate) fn line(a: (f64, f64), b: (f64, f64), x: f64) -> f64 {
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0))
}
