// SPDX-License-Identifier: AGPL-3.0-or-later
//! One value of a report: a text, a number with its quantity, a count, a vector, or nothing.
//! Design note: docs/design/analysis-report.md.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::number::{count, Numbers, Style};
use crate::text;
use crate::units::Quantity;

/// Numbers are given in the unit named at [`Quantity`]; the writer converts them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Text(String),
    /// A computed number, shown with the chosen significant digits.
    Computed(f64, Quantity),
    /// A number the user or a data sheet gave, shown as it was typed.
    Given(f64, Quantity),
    /// A computed vector or a place.
    Vector([f64; 3], Quantity),
    /// A number the caller wrote, in the units and decimals of its user.
    Written(String),
    Count(u64),
    /// Named as missing, never shown as zero.
    Missing,
}

impl Value {
    pub fn text(text: impl Into<String>) -> Value {
        Value::Text(text.into())
    }

    pub fn vector(v: DVec3, quantity: Quantity) -> Value {
        Value::Vector(v.to_array(), quantity)
    }

    pub(crate) fn quantity(&self) -> Option<&Quantity> {
        match self {
            Value::Computed(_, q) | Value::Given(_, q) | Value::Vector(_, q) => Some(q),
            _ => None,
        }
    }

    pub(crate) fn is_number(&self) -> bool {
        matches!(
            self,
            Value::Computed(..) | Value::Given(..) | Value::Written(_) | Value::Count(_)
        )
    }

    pub(crate) fn numbers(&self) -> &[f64] {
        match self {
            Value::Computed(x, _) | Value::Given(x, _) => std::slice::from_ref(x),
            Value::Vector(v, _) => v,
            _ => &[],
        }
    }

    /// The value as text. `unit` is false where the head of a column names the unit.
    pub(crate) fn write(&self, numbers: &Numbers, unit: bool, style: Style) -> String {
        let bare = match self {
            Value::Text(t) | Value::Written(t) => return t.clone(),
            Value::Count(n) => return count(*n, style),
            Value::Missing => {
                return match style {
                    Style::Print => text::MISSING.to_string(),
                    Style::Plain => String::new(),
                }
            }
            Value::Computed(x, q) => numbers.write(*x, q, false, style),
            Value::Given(x, q) => numbers.write(*x, q, true, style),
            Value::Vector(v, q) => {
                let parts = v.map(|x| numbers.write(x, q, false, style));
                format!("({})", parts.join(", "))
            }
        };
        match self.quantity() {
            Some(q) if unit => numbers.with_unit(bare, q),
            _ => bare,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.to_string())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}
