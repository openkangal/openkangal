// SPDX-License-Identifier: AGPL-3.0-or-later
//! A number a row does not take is no error, as in the window, where one sees
//! that the row keeps its own. A script does not, so it is told.

use super::*;
use kangal_core::command::{Field, Unit};

/// Row `key` of the open dialog or of the running tool's settings window.
fn row(s: &Workspace, key: &str) -> Option<Field> {
    let tool = || s.tool_settings()?.field(key).copied();
    s.dialog_row(key).or_else(tool)
}

/// The number a row holds, whether it is an angle, and the least and the
/// most it takes where the row says so.
fn number_of(v: &FieldValue) -> Option<(f64, bool, Option<[f64; 2]>)> {
    Some(match *v {
        FieldValue::Length(v) | FieldValue::Number(v) => (v, false, None),
        FieldValue::Angle(v) => (v, true, None),
        FieldValue::Integer { value, min, max } => {
            (value as f64, false, Some([min as f64, max as f64]))
        }
        FieldValue::Slider {
            value,
            min,
            max,
            unit,
        } => (value, unit == Unit::Angle, Some([min, max])),
        _ => return None,
    })
}

/// What `text` means in the row that holds `field`, when it is a bare number
/// or one with a unit; a formula is followed by the row itself.
pub(super) fn typed(s: &Workspace, field: &Field, text: &str) -> Option<FieldValue> {
    let quantity = s.field_quantity(field)?;
    let v = s
        .number_format()
        .parse_quantity(quantity, text.trim())
        .ok()?;
    Some(match field.value {
        FieldValue::Length(_) => FieldValue::Length(v),
        FieldValue::Angle(_) => FieldValue::Angle(v),
        FieldValue::Number(_) => FieldValue::Number(v),
        FieldValue::Integer { min, max, .. } => FieldValue::Integer {
            value: v as i64,
            min,
            max,
        },
        _ => return None,
    })
}

/// Says so when row `key` was given `asked` and holds another number now.
pub(super) fn note(s: &Workspace, key: &str, asked: &FieldValue) -> Option<String> {
    let (asked, ..) = number_of(asked)?;
    let (holds, is_angle, range) = number_of(&row(s, key)?.value)?;
    // What a row computes with may lose the last digits.
    if (holds - asked).abs() <= 1e-6 * holds.abs().max(asked.abs()) + 1e-12 {
        return None;
    }
    let told = |v: f64| state::fmt(if is_angle { v.to_degrees() } else { v });
    let range = range.map_or_else(String::new, |[least, most]| {
        format!("; it takes {} to {}", told(least), told(most))
    });
    Some(format!(
        "'{key}' did not take {}: it holds {}{range}",
        told(asked),
        told(holds)
    ))
}
