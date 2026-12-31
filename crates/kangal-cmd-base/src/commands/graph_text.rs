// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graph of a texture as text: what its Expression row and the agent
//! interface show, and reading it back.

pub use crate::implicit::read_graph_text;
use crate::implicit::ImplicitBody;
use serde_json::Value;

/// The expression of `data` as the Expression row shows it: the JSON with
/// the parameters under `"params"`.
pub fn graph_text(data: &ImplicitBody) -> String {
    let mut v: Value = serde_json::from_str(&data.graph).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut v {
        let params: serde_json::Map<String, Value> = data
            .params
            .iter()
            .map(|p| (p.name.clone(), Value::from(p.value)))
            .collect();
        map.insert("params".into(), Value::Object(params));
    }
    v.to_string()
}
