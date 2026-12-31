// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between the values of a script and the journal's own form of a step.

use crate::names::{bare_face, face_call, sub_call, FeatureText};
use kangal_core::naming::{FaceName, SubName};
use kangal_script::{number_text, quoted, Value as Script};
use serde_json::{Map, Number, Value};

/// The keys of a step whose number is a feature.
const FEATURES: [&str; 4] = ["feature", "sketch", "system", "of"];
/// The keys whose contents belong to other parts of the program, with
/// numbers of their own.
const OPAQUE: [&str; 1] = ["edit"];

/// The value a script gave under `key`, as a step holds it.
pub(crate) fn to_json(key: &str, value: &Script) -> Result<Value, String> {
    Ok(match value {
        Script::Nil => Value::Null,
        Script::Bool(b) => Value::Bool(*b),
        // Whole numbers without a point: ids and counts are read as such,
        // and a length takes them too.
        Script::Number(n) => match value.as_whole() {
            Some(whole) => Value::from(whole),
            None => Number::from_f64(*n).map_or(Value::Null, Value::Number),
        },
        Script::Text(t) => Value::from(&**t),
        Script::List(l) => {
            let items: Result<Vec<Value>, String> =
                l.items().iter().map(|v| to_json(key, v)).collect();
            Value::Array(items?)
        }
        Script::Map(m) => {
            // A box and a pick by face hold the bare name.
            if key == "face" {
                if let Some(face) = bare_face(value) {
                    return to_json("", &face);
                }
            }
            let mut out = Map::new();
            for (k, v) in m.entries() {
                out.insert(k.to_string(), to_json(k, v)?);
            }
            Value::Object(out)
        }
        Script::Object(o) => Value::from(o.id),
        Script::Range(..) => return Err("a range cannot stand here".into()),
    })
}

/// What a dialog gave, for a script: the numbers of features are features.
pub(crate) fn from_json(key: &str, value: &Value) -> Result<Script, String> {
    Ok(match value {
        Value::Null => Script::Nil,
        Value::Bool(b) => Script::Bool(*b),
        Value::Number(n) => match n.as_u64() {
            Some(id) if FEATURES.contains(&key) => crate::names::feature(id),
            _ => Script::Number(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(t) => Script::from(t.as_str()),
        Value::Array(items) => {
            let items: Result<Vec<Script>, String> =
                items.iter().map(|v| from_json(key, v)).collect();
            Script::list(items?)?
        }
        Value::Object(entries) => {
            let mut out = Vec::new();
            for (k, v) in entries {
                out.push((k.as_str(), from_json(k, v)?));
            }
            crate::names::map(out)?
        }
    })
}

/// `value`, found under `key` of a step, as a script writes it.
pub(crate) fn to_text(key: &str, value: &Value, name: FeatureText) -> String {
    match value {
        Value::Null => "nil".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_u64() {
            Some(id) if FEATURES.contains(&key) => name(id),
            _ => number_text(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(t) => quoted(t),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(|v| to_text(key, v, name)).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(entries) => {
            if OPAQUE.contains(&key) {
                return plain(value);
            }
            if let Some(call) = name_call(key, value, name) {
                return call;
            }
            let entries: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", key_text(k), to_text(k, v, name)))
                .collect();
            format!("#{{{}}}", entries.join(", "))
        }
    }
}

/// A face, edge or vertex as the call that names it.
fn name_call(key: &str, value: &Value, name: FeatureText) -> Option<String> {
    match key {
        "name" => {
            let sub: SubName = serde_json::from_value(value.clone()).ok()?;
            Some(sub_call(&sub, name))
        }
        "face" => {
            let face: FaceName = serde_json::from_value(value.clone()).ok()?;
            Some(face_call(&face, name))
        }
        _ => None,
    }
}

/// `value` with every number as it is.
fn plain(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(plain).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", key_text(k), plain(v)))
                .collect();
            format!("#{{{}}}", entries.join(", "))
        }
        other => to_text("", other, &|id| id.to_string()),
    }
}

fn key_text(key: &str) -> String {
    let word = !key.is_empty()
        && !key.starts_with(|c: char| c.is_ascii_digit())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if word {
        key.to_owned()
    } else {
        quoted(key)
    }
}
