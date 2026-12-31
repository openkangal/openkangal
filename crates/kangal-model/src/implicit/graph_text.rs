// SPDX-License-Identifier: AGPL-3.0-or-later
//! An expression with its parameters in one text, as people and programs
//! write it.

use super::Param;
use serde_json::Value;

/// Reads an Expression typed in: the graph (without `"params"`) and the
/// parameters. Not JSON, or parameters that are not numbers: the reason in
/// words.
pub fn read_graph_text(text: &str) -> Result<(String, Vec<Param>), String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let map = v
        .as_object_mut()
        .ok_or_else(|| "the expression is not a JSON object".to_string())?;
    let mut params = Vec::new();
    if let Some(p) = map.remove("params") {
        let p = p
            .as_object()
            .ok_or_else(|| "\"params\" is not an object".to_string())?;
        for (name, value) in p {
            let value = value
                .as_f64()
                .ok_or_else(|| format!("parameter \"{name}\" is not a number"))?;
            params.push(Param {
                name: name.clone(),
                value,
            });
        }
    }
    Ok((v.to_string(), params))
}
