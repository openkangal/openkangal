// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a dimension's tolerance, in Constraint Definition and in Edit
//! Multi-Constraint (docs/design/sketch-dimensions.md, "Tolerances").

use crate::command::{Field, FieldValue};
use crate::sketch::Tolerance;

const ON: &str = "f_tolerance";
const UPPER: &str = "f_tolerance_upper";
const LOWER: &str = "f_tolerance_lower";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ToleranceRows {
    on: bool,
    at: Tolerance,
}

impl ToleranceRows {
    pub fn of(tolerance: Option<Tolerance>) -> Self {
        ToleranceRows {
            on: tolerance.is_some(),
            at: tolerance.unwrap_or_default(),
        }
    }

    /// The rows of a dimension, an angle's in degrees.
    pub fn rows(&self, dimension: bool, angle: bool) -> Vec<Field> {
        if !dimension {
            return Vec::new();
        }
        let mut out = vec![Field {
            key: ON,
            value: FieldValue::Bool(self.on),
        }];
        if self.on {
            for (key, v) in [(UPPER, self.at.upper), (LOWER, self.at.lower)] {
                let value = if angle {
                    FieldValue::Angle(v)
                } else {
                    FieldValue::Length(v)
                };
                out.push(Field { key, value });
            }
        }
        out
    }

    /// Takes a change of one of the rows; false: another row.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (ON, FieldValue::Bool(on)) => self.on = *on,
            (UPPER, FieldValue::Length(v) | FieldValue::Angle(v)) if v.is_finite() => {
                // The other side follows while they are the same size.
                if self.at.lower == -self.at.upper {
                    self.at.lower = -v;
                }
                self.at.upper = *v;
            }
            (LOWER, FieldValue::Length(v) | FieldValue::Angle(v)) if v.is_finite() => {
                self.at.lower = *v;
            }
            _ => return false,
        }
        true
    }

    /// The tolerance to store; refused when the upper limit is below the
    /// lower.
    pub fn checked(&self) -> Result<Option<Tolerance>, &'static str> {
        if self.on && self.at.upper < self.at.lower {
            return Err("err_tolerance_order");
        }
        Ok(self.on.then_some(self.at))
    }
}
