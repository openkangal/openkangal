// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a script for the rows of a dialog: the row says what it
//! takes, so `set("f_angle", 30)` is 30 degrees and `set("f_length", 30)`
//! 30 mm.

use kangal_core::command::{FieldValue, Unit};
use kangal_core::i18n::{tr, Lang};
use kangal_core::journal::Val;
use kangal_script::{number_text, Value};

pub(crate) fn is_number(row: &FieldValue) -> bool {
    kangal_core::params::ParamKind::of_field(row).is_some()
}

/// `value` for a row like `row`; the error goes on after the row's name.
pub(crate) fn row_value(row: &FieldValue, value: &Value) -> Result<Val, String> {
    let wants = |what: &str| format!("takes {what}, here is {}", value.kind());
    let index = |v: &Value| v.as_whole().and_then(|n| usize::try_from(n).ok());
    Ok(match row {
        FieldValue::Length(_) => Val::Length {
            v: value.as_number().ok_or_else(|| wants("a length in mm"))?,
        },
        FieldValue::Angle(_) => Val::Angle {
            v: angle(value).ok_or_else(|| wants("an angle in degrees"))?,
        },
        FieldValue::Number(_) | FieldValue::Slider { .. } => Val::Number {
            v: value.as_number().ok_or_else(|| wants("a number"))?,
        },
        FieldValue::Integer { .. } => Val::Integer {
            v: value.as_whole().ok_or_else(|| wants("a whole number"))?,
        },
        FieldValue::Bool(_) => Val::Bool {
            v: value.as_bool().ok_or_else(|| wants("true or false"))?,
        },
        FieldValue::Choice { options, .. } => {
            // By the key of the option, as it is recorded, or by what is shown.
            let selected = match value {
                Value::Text(t) => {
                    let shown = |o: &&str| tr(Lang::En, o) == &**t;
                    let key = options.iter().position(|o| *o == &**t);
                    key.or_else(|| options.iter().position(|o| shown(o)))
                }
                v => index(v),
            };
            let Some(selected) = selected.filter(|i| *i < options.len()) else {
                let shown: Vec<&str> = options.iter().map(|o| tr(Lang::En, o)).collect();
                return Err(format!("takes one of {}", shown.join(", ")));
            };
            let option = Some(options[selected].to_owned());
            Val::Choice { selected, option }
        }
        FieldValue::List { .. } | FieldValue::Table { .. } => Val::List {
            selected: index(value),
        },
        FieldValue::Colour { .. } => Val::Colour {
            v: value.as_text().map(str::to_owned),
        },
        FieldValue::Edit => Val::Text { v: text(value)? },
        FieldValue::Slot { .. } => return Err("is a selection box: write box(...)".into()),
        _ => return Err("is only read".into()),
    })
}

/// A number of a row, or nil: a result that is no number is none a script can
/// count with.
fn number(v: f64) -> Value {
    match v.is_finite() {
        true => Value::Number(v),
        false => Value::Nil,
    }
}

/// What stands in a row, in full: lengths in mm, angles in degrees, a choice
/// as it is shown. `None`: the row is a text of the dialog.
pub(crate) fn value_of(row: &FieldValue) -> Result<Option<Value>, String> {
    Ok(Some(match row {
        FieldValue::Length(v) | FieldValue::Number(v) | FieldValue::Slider { value: v, .. } => {
            number(*v)
        }
        FieldValue::Angle(v) => number(degrees(*v)),
        FieldValue::Reading { value, unit, .. } => number(match unit {
            Unit::Angle => degrees(*value),
            _ => *value,
        }),
        FieldValue::ReadingPoint { v, .. } => Value::list(v.map(number).to_vec())?,
        FieldValue::Integer { value, .. } => Value::Number(*value as f64),
        FieldValue::Count(count) => Value::Number(*count as f64),
        FieldValue::Info(key) => Value::from(tr(Lang::En, key)),
        FieldValue::Bool(v) => Value::Bool(*v),
        FieldValue::Choice { selected, options } => match options.get(*selected) {
            Some(option) => Value::from(tr(Lang::En, option)),
            None => Value::Nil,
        },
        FieldValue::List { selected, .. } | FieldValue::Table { selected, .. } => {
            selected.map_or(Value::Nil, |i| Value::Number(i as f64))
        }
        _ => return Ok(None),
    }))
}

/// Degrees of radians, without the last digits the change of unit brings.
pub(crate) fn degrees(v: f64) -> f64 {
    (v.to_degrees() * 1e10).round() / 1e10
}

/// Radians of an angle: a number is degrees, `rad(x)` radians.
fn angle(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => Some(n.to_radians()),
        Value::Map(m) => m.entries().get("rad")?.as_number(),
        _ => None,
    }
}

pub(crate) fn text(value: &Value) -> Result<String, String> {
    match value {
        Value::Text(t) => Ok(t.to_string()),
        Value::Number(n) => Ok(number_text(*n)),
        v => Err(format!("a text is needed here, not {}", v.kind())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_row_says_comes_out_and_no_number_is_nil() {
        kangal_core::i18n::set_texts(|_| None);
        let of = |row: FieldValue| value_of(&row).unwrap().unwrap();
        assert_eq!(of(FieldValue::Count(3)), Value::Number(3.0));
        assert_eq!(of(FieldValue::Length(2.5)), Value::Number(2.5));
        assert_eq!(
            of(FieldValue::Info("plain words")),
            Value::from("plain words")
        );
        for v in [f64::NAN, f64::INFINITY] {
            assert_eq!(of(FieldValue::Number(v)), Value::Nil);
            assert_eq!(of(FieldValue::Angle(v)), Value::Nil);
        }
    }
}
