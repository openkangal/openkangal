// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values of a graph in a macro and back.

use glam::DVec3;
use kangal_artisan::Value;
use kangal_script::Value as Own;

/// `v` as a macro has it; a point or vector is a list of three numbers.
pub(super) fn given(name: &str, v: &Value) -> Result<Own, String> {
    Ok(match v {
        Value::Number(v) => Own::Number(*v),
        Value::Integer(v) => Own::Number(*v as f64),
        Value::Bool(v) => Own::Bool(*v),
        Value::Text(v) => Own::text(v.as_str()),
        Value::Point(p) | Value::Vector(p) => Own::list(p.to_array().map(Own::Number).to_vec())?,
        other => {
            let kind = other.ty().name();
            return Err(format!(
                "input '{name}' gives {kind}: a macro takes numbers, texts, yes or no, and points"
            ));
        }
    })
}

fn point(name: &str, v: &Own) -> Result<Value, String> {
    let of = v.as_list().filter(|l| l.len() == 3);
    let of = of.map(|l| l.iter().filter_map(Own::as_number).collect::<Vec<f64>>());
    match of.as_deref() {
        Some([x, y, z]) => Ok(Value::Point(DVec3::new(*x, *y, *z))),
        _ => Err(format!(
            "output '{name}' is to be a point, a list of three numbers, not {}",
            v.kind()
        )),
    }
}

fn plain(name: &str, v: &Own) -> Result<Value, String> {
    match v {
        Own::Number(v) if v.is_finite() => Ok(Value::Number(*v)),
        Own::Number(_) => Err(format!("output '{name}' is not finite")),
        Own::Bool(v) => Ok(Value::Bool(*v)),
        Own::Text(t) => Ok(Value::Text(t.to_string())),
        _ => Err(format!(
            "output '{name}' holds {}: an output is a number, a text, true or false, or a list of these",
            v.kind()
        )),
    }
}

/// The values of output `name`; none: the macro gave it nothing.
pub(super) fn taken(name: &str, is_point: bool, v: &Own) -> Result<Vec<Value>, String> {
    let one = if is_point { point } else { plain };
    match v {
        Own::Nil => Ok(Vec::new()),
        Own::List(_) => {
            let all = v.as_list().unwrap_or_default();
            // One point, not a list of them.
            let is_one = is_point && all.first().is_some_and(|v| v.as_number().is_some());
            match is_one {
                true => Ok(vec![point(name, v)?]),
                false => all.iter().map(|v| one(name, v)).collect(),
            }
        }
        _ => Ok(vec![one(name, v)?]),
    }
}
