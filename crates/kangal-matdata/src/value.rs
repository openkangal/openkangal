// SPDX-License-Identifier: AGPL-3.0-or-later
//! One material value: constant or table, unit, source and quality mark
//! (docs/design/material-data.md).

use crate::error::DataError;
use crate::table::{check_temperature, Table};
use crate::unit::{Dimension, Unit};
use serde::{Deserialize, Serialize};

/// How far a value can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// Stated in the standard that the source names.
    Standard,
    /// From tests of this material; the source names them.
    Measured,
    /// A usual value of the grade from public references, rounded.
    Typical,
    /// Derived from other values by a rule; the source names it.
    Estimated,
    /// Only to try something out; replace it before relying on a result.
    Example,
    /// Entered by the user.
    #[default]
    User,
}

impl Quality {
    /// How little a value can be trusted: the higher, the less.
    pub fn doubt(self) -> u8 {
        match self {
            Quality::Standard => 0,
            Quality::Measured => 1,
            Quality::User => 2,
            Quality::Typical => 3,
            Quality::Estimated => 4,
            Quality::Example => 5,
        }
    }
}

/// In a source: the value was not found in anything that can be read again.
/// Whoever compared it takes these words out.
pub const TO_CHECK: &str = "to be checked";

/// Is a value of this quality and source still to be checked?
pub fn is_to_check(quality: Quality, source: &str) -> bool {
    quality == Quality::Example || source.contains(TO_CHECK)
}

/// The numbers of a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Data {
    /// The same at every temperature.
    Constant(f64),
    Table(Table),
}

/// A value as it was given: the numbers stay in the unit they were typed in,
/// so nothing is rounded by storing it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    pub data: Data,
    pub unit: Unit,
    #[serde(default)]
    pub quality: Quality,
    /// Where the value comes from. A [`Quality::Standard`] value names the
    /// standard here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Value {
    /// A constant entered by the user.
    pub fn constant(value: f64, unit: Unit) -> Value {
        Value {
            data: Data::Constant(value),
            unit,
            quality: Quality::User,
            source: String::new(),
            note: String::new(),
        }
    }

    /// A table entered by the user.
    pub fn table(table: Table, unit: Unit) -> Value {
        Value {
            data: Data::Table(table),
            ..Value::constant(0.0, unit)
        }
    }

    pub fn sourced(mut self, quality: Quality, source: &str) -> Value {
        self.quality = quality;
        self.source = source.into();
        self
    }

    pub fn note(mut self, note: &str) -> Value {
        self.note = note.into();
        self
    }

    /// The value at `t` kelvin in interface units.
    pub fn at(&self, t: f64, dimension: Dimension) -> Result<f64, DataError> {
        if self.unit.dimension() != dimension {
            return Err(DataError::WrongUnit {
                unit: self.unit,
                needed: dimension,
            });
        }
        check_temperature(t)?;
        let v = match &self.data {
            Data::Constant(v) => *v,
            Data::Table(table) => table.at(t)?,
        };
        let v = self.unit.to_interface(v);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(DataError::NotANumber)
        }
    }

    /// The value at `t` kelvin in `unit`: exactly the number that was typed
    /// when it was typed in this unit.
    pub fn in_unit_at(&self, t: f64, unit: Unit) -> Result<f64, DataError> {
        check_temperature(t)?;
        let v = match &self.data {
            Data::Constant(v) => *v,
            Data::Table(table) => table.at(t)?,
        };
        let v = self.unit.convert(v, unit)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(DataError::NotANumber)
        }
    }

    /// The same as [`Value::at`], refused unless greater than zero.
    pub fn positive_at(&self, t: f64, dimension: Dimension) -> Result<f64, DataError> {
        let v = self.at(t, dimension)?;
        if v > 0.0 {
            Ok(v)
        } else {
            Err(DataError::NotPositive(v))
        }
    }

    /// A share of a whole: refused below 0 and above 1.
    pub fn share_at(&self, t: f64) -> Result<f64, DataError> {
        let v = self.non_negative_at(t, Dimension::Ratio)?;
        if v <= 1.0 {
            Ok(v)
        } else {
            Err(DataError::AboveOne(v))
        }
    }

    /// The same as [`Value::at`], refused when negative.
    pub fn non_negative_at(&self, t: f64, dimension: Dimension) -> Result<f64, DataError> {
        let v = self.at(t, dimension)?;
        if v >= 0.0 {
            Ok(v)
        } else {
            Err(DataError::Negative(v))
        }
    }

    /// The temperatures of the table in kelvin; none for a constant.
    pub fn kelvins(&self) -> Vec<f64> {
        match &self.data {
            Data::Constant(_) => Vec::new(),
            Data::Table(t) => t.kelvins(),
        }
    }

    /// The integral over temperature from `a` to `b` kelvin, in interface
    /// units times kelvin. Exact: the value is linear or constant between its
    /// points, where the midpoint rule makes no error.
    pub fn integral(&self, a: f64, b: f64, dimension: Dimension) -> Result<f64, DataError> {
        self.at(a, dimension)?;
        self.at(b, dimension)?;
        let (lo, hi) = (a.min(b), a.max(b));
        let mut cuts = vec![lo];
        cuts.extend(self.kelvins().into_iter().filter(|&t| t > lo && t < hi));
        cuts.push(hi);
        let mut sum = 0.0;
        for w in cuts.windows(2) {
            if w[1] > w[0] {
                sum += (w[1] - w[0]) * self.at(0.5 * (w[0] + w[1]), dimension)?;
            }
        }
        Ok(if a <= b { sum } else { -sum })
    }
}

/// A value that may differ along the three material axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Directional {
    Same(Value),
    /// Along the material axes x, y, z.
    Axes(Box<[Value; 3]>),
}

impl Directional {
    pub fn is_same(&self) -> bool {
        matches!(self, Directional::Same(_))
    }

    /// The values given: one or three.
    pub fn values(&self) -> &[Value] {
        match self {
            Directional::Same(v) => std::slice::from_ref(v),
            Directional::Axes(v) => v.as_slice(),
        }
    }

    pub fn values_mut(&mut self) -> &mut [Value] {
        match self {
            Directional::Same(v) => std::slice::from_mut(v),
            Directional::Axes(v) => v.as_mut_slice(),
        }
    }

    /// Runs `f` on the value of each axis.
    pub fn each<T: Copy>(
        &self,
        f: impl Fn(&Value) -> Result<T, DataError>,
    ) -> Result<[T; 3], DataError> {
        match self {
            Directional::Same(v) => Ok([f(v)?; 3]),
            Directional::Axes(v) => Ok([f(&v[0])?, f(&v[1])?, f(&v[2])?]),
        }
    }
}
