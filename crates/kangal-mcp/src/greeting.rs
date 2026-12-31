// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a client is told when it connects (`initialize`). It needs nothing of
//! the session, so a client can connect while a long call runs, and stop it.

use crate::{map, LICENSE, PROTOCOL_VERSIONS, SOURCE_URL};
use serde_json::{json, Value};

/// The version of the protocol to speak with the client of these `initialize`
/// parameters.
pub(crate) fn version_for(params: &Value) -> &'static str {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let known = PROTOCOL_VERSIONS.iter().find(|v| Some(**v) == asked);
    known.unwrap_or(&PROTOCOL_VERSIONS[0])
}

/// What `initialize` is answered; `announces`: the client is told when its
/// tools change.
pub(crate) fn greeting(version: &str, announces: bool) -> Value {
    json!({
        "protocolVersion": version,
        "capabilities": {
            "tools": {"listChanged": announces},
            "resources": {},
            "prompts": {},
        },
        "serverInfo": {
            "name": kangal_core::name::WORD,
            "title": kangal_core::name::SHOWN,
            "version": kangal_core::version::NUMBER,
            "version_name": kangal_core::version::display_name(),
            "file_format": kangal_core::version::file_format(),
            "license": LICENSE,
            "source": SOURCE_URL,
        },
        "instructions": map::instructions(),
    })
}

/// Is `message` one nobody waits for an answer to: a notification, or an
/// answer to a request, of which we send none?
pub(crate) fn asks_nothing(message: &Value) -> bool {
    let speaks = message["jsonrpc"] == "2.0";
    let method = message["method"].is_string();
    let answers = message.get("result").is_some() || message.get("error").is_some();
    let has_method = message.get("method").is_some();
    speaks && (method && message.get("id").is_none() || !has_method && answers)
}

/// The answer to `message` when it needs nothing of the session; `tools`
/// makes the list of the client's. Clients over a port are not told of changes
/// of their tools.
pub(crate) fn while_busy(message: &Value, tools: impl FnOnce() -> Value) -> Option<String> {
    let id = (message.get("id")).filter(|id| id.is_string() || id.is_number())?;
    if message["jsonrpc"] != "2.0" {
        return None;
    }
    let result = match message["method"].as_str()? {
        "initialize" => greeting(version_for(&message["params"]), false),
        "ping" => json!({}),
        "tools/list" => tools(),
        "prompts/list" => crate::prompts::list(),
        "resources/templates/list" => crate::resources::templates(),
        _ => return None,
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string())
}
