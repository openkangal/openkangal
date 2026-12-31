// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value of a condition: a constant, a formula or a table.
//! Design note: docs/design/analysis-conditions.md.

use super::{Host, Quantity, Table, TableProblem, Unit, Variable};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// The number and unit as the user gave them.
    Constant {
        value: f64,
        unit: String,
    },
    /// Text the host evaluates, with the parameters it knows, in the base unit
    /// of the quantity.
    Formula {
        text: String,
    },
    Table(Table),
}

/// Where and when a value is asked, in base units. The place is given in the
/// axis system of the condition. What the study does not know stays empty.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub time: Option<f64>,
    pub place: Option<[f64; 3]>,
    pub temperature: Option<f64>,
    pub frequency: Option<f64>,
}

impl Point {
    fn get(&self, v: Variable) -> Option<f64> {
        match v {
            Variable::Time => self.time,
            Variable::X => self.place.map(|p| p[0]),
            Variable::Y => self.place.map(|p| p[1]),
            Variable::Z => self.place.map(|p| p[2]),
            Variable::Temperature => self.temperature,
            Variable::Frequency => self.frequency,
        }
    }
}

/// Why a value cannot be worked out.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueError {
    NotFinite,
    /// The unit is not one of the quantity; `expected` is the usual one.
    Unit {
        unit: String,
        expected: &'static str,
    },
    Table(TableProblem),
    /// The host's words about the formula.
    Formula {
        text: String,
        why: String,
    },
    /// The table runs over something the study does not give.
    NotGiven(Variable),
    /// The table refuses values outside its rows.
    Outside {
        over: Variable,
        at: f64,
    },
}

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueError::NotFinite => write!(f, "is not a number"),
            ValueError::Unit { unit, expected } if unit.is_empty() => {
                write!(f, "has no unit, expected for example {expected}")
            }
            ValueError::Unit { unit, expected } => {
                write!(f, "has the unit {unit}, expected for example {expected}")
            }
            ValueError::Table(p) => p.fmt(f),
            ValueError::Formula { text, why } => {
                write!(f, "has the formula \"{text}\" without a result: {why}")
            }
            ValueError::NotGiven(v) => {
                write!(f, "depends on {}, which this study does not give", v.word())
            }
            ValueError::Outside { over, at } => {
                write!(
                    f,
                    "has no row for {} = {at} {}",
                    over.word(),
                    over.quantity().base_unit().symbol
                )
            }
        }
    }
}

fn unit_of(quantity: Quantity, symbol: &str) -> Result<&'static Unit, ValueError> {
    quantity.unit(symbol).ok_or_else(|| ValueError::Unit {
        unit: symbol.to_string(),
        expected: quantity.usual_unit().symbol,
    })
}

fn finite(x: f64) -> Result<f64, ValueError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(ValueError::NotFinite)
    }
}

impl Value {
    pub fn constant(value: f64, unit: &str) -> Self {
        Value::Constant {
            value,
            unit: unit.to_string(),
        }
    }

    pub fn formula(text: &str) -> Self {
        Value::Formula {
            text: text.to_string(),
        }
    }

    /// The value at a point, in the base unit of the quantity.
    pub fn at(
        &self,
        quantity: Quantity,
        point: &Point,
        host: &dyn Host,
    ) -> Result<f64, ValueError> {
        match self {
            Value::Constant { .. } | Value::Formula { .. } => {
                self.all(quantity, host).map(|v| v[0])
            }
            Value::Table(t) => {
                if let Some(p) = t.problem() {
                    return Err(ValueError::Table(p));
                }
                let over_unit = unit_of(t.over.quantity(), &t.over_unit)?;
                let unit = unit_of(quantity, &t.unit)?;
                let x = point.get(t.over).ok_or(ValueError::NotGiven(t.over))?;
                let y = t.at(over_unit.from_base(x)).ok_or(ValueError::Outside {
                    over: t.over,
                    at: x,
                })?;
                finite(unit.to_base(y))
            }
        }
    }

    /// Every number the value is made of, in the base unit: one for a constant
    /// or a formula, one per row for a table. Never empty. No interpolation
    /// leaves the range of these numbers, so signs can be judged on them.
    pub fn all(&self, quantity: Quantity, host: &dyn Host) -> Result<Vec<f64>, ValueError> {
        match self {
            Value::Constant { value, unit } => {
                let unit = unit_of(quantity, unit)?;
                finite(unit.to_base(*value)).map(|v| vec![v])
            }
            Value::Formula { text } => {
                let v = host
                    .evaluate(text, quantity)
                    .map_err(|why| ValueError::Formula {
                        text: text.clone(),
                        why,
                    })?;
                finite(v).map(|v| vec![v])
            }
            Value::Table(t) => {
                if let Some(p) = t.problem() {
                    return Err(ValueError::Table(p));
                }
                unit_of(t.over.quantity(), &t.over_unit)?;
                let unit = unit_of(quantity, &t.unit)?;
                t.rows.iter().map(|r| finite(unit.to_base(r[1]))).collect()
            }
        }
    }
}
