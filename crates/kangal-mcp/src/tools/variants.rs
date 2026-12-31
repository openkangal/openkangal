// SPDX-License-Identifier: AGPL-3.0-or-later
//! `try_variants`: many sets of parameter values, one after the other, and
//! what the same calls answer for each (docs/design/generators.md, "What it
//! may ask"). The part is afterwards as it was.

use super::*;

pub(super) const TOOL: &str = "try_variants";

/// Calls that make no sense for each variant, or never end.
const NOT_WITHIN: &[&str] = &[
    TOOL,
    sets::CALL_TOOL,
    STOP_CALLS,
    RUNNING_WORK,
    "close_document",
    "run_command",
];

pub(super) fn definition() -> Value {
    tool(
        TOOL,
        "Tries many variants of a part in one call: for each of 'variants' ({\"Height\": 20, \"Holes\": 6}: \
         parameters by name or path, as 'values' of set_parameter) the values are set, the part is computed and \
         every one of 'calls' ({\"tool\": \"find_subs\", \"arguments\": {...}}: measures, results of studies, \
         pictures are left out) is made; the answer has the results of each variant in order. A variant whose \
         values are refused, or a call that fails, says so in its place and the others go on. Afterwards the part \
         has the values it had. A call that names another 'document' (an analysis of the part) works there, and \
         what it computes there stays. stop_calls ends it after the variant in work.",
        schema(
            json!({
                "variants": {"type": "array", "items": {"type": "object"}, "description": "The values of each variant"},
                "calls": {"type": "array", "items": {"type": "object"}, "description": "What to ask of each: {tool, arguments}"},
                "document": {"type": ["integer", "string"], "description": "The part whose parameters change (default: the active document)"},
            }),
            &["variants", "calls"],
        ),
    )
}

pub(super) fn call(h: &mut Handler, ws: &mut Workspace, args: &Args) -> Reply {
    match tried(h, ws, args) {
        Ok(v) => Reply::ok(v.to_string()),
        Err(why) => Reply::error(why),
    }
}

/// A call of the list: the tool and its arguments.
fn asked(v: &Value) -> Result<(&str, Args), String> {
    let name = v.get("tool").and_then(Value::as_str);
    let name = name.ok_or("every call is {\"tool\": name, \"arguments\": {...}}")?;
    if NOT_WITHIN.contains(&name) {
        return Err(format!("{name} is not among the calls of a variant"));
    }
    match v.get("arguments") {
        None | Some(Value::Null) => Ok((name, Args::new())),
        Some(Value::Object(a)) => Ok((name, a.clone())),
        Some(_) => Err(format!("the arguments of {name} are an object")),
    }
}

fn tried(h: &mut Handler, ws: &mut Workspace, args: &Args) -> Result<Value, String> {
    let list = |key: &str| {
        let list = args.get(key).and_then(Value::as_array);
        list.ok_or_else(|| format!("'{key}' is a list"))
    };
    let variants = list("variants")?;
    let calls = list("calls")?.iter().map(asked);
    let calls = calls.collect::<Result<Vec<_>, _>>()?;
    let id = match args.get("document").filter(|v| !v.is_null()) {
        Some(v) => document_arg(ws, v)?,
        None => ws.active_document().ok_or("no document is open")?,
    };
    let depth = |ws: &Workspace| ws.document(id).map(|d| d.cx.doc.undo_depth());
    let before = depth(ws).ok_or("the document is not open")?;
    let mut out = Vec::new();
    let mut stopped = false;
    for variant in variants {
        if kangal_core::kernel::interrupt::stopped() {
            stopped = true;
            break;
        }
        let mut one = json!({"values": variant});
        let empty = variant.as_object().is_some_and(Map::is_empty);
        let mut set = Args::new();
        set.insert("values".into(), variant.clone());
        set.insert("document".into(), json!(id));
        // The part as it is, is a variant too.
        let set = (!empty).then(|| super::call(h, ws, "set_parameter", &set));
        match set.flatten().filter(|r| r.is_error) {
            Some(refused) => one["error"] = json!(refused.text),
            None => {
                let results = calls
                    .iter()
                    .map(|(name, args)| result(h, ws, name, args, id));
                one["results"] = results.collect();
            }
        }
        out.push(one);
        let back = ws.with_document(id, |ws| {
            while ws.cx.doc.undo_depth() > before && ws.run("undo") {}
        });
        if back.is_none() || depth(ws) != Some(before) {
            return Err("a call changed the history of the part, so the variants ended; undo takes back what is left".into());
        }
    }
    Ok(json!({"variants": out, "stopped": stopped}))
}

/// What one call answered; one that names no document asks the part.
fn result(h: &mut Handler, ws: &mut Workspace, name: &str, args: &Args, id: DocumentId) -> Value {
    let mut args = args.clone();
    if !args.contains_key("document") && !WORKSPACE_TOOLS.contains(&name) {
        args.insert("document".into(), json!(id));
    }
    let Some(reply) = super::call(h, ws, name, &args) else {
        return json!({"tool": name, "error": format!("there is no tool {name}")});
    };
    if reply.is_error {
        return json!({"tool": name, "error": reply.text});
    }
    if reply.png.is_some() {
        return json!({"tool": name, "note": "a picture is not part of this answer"});
    }
    let read = serde_json::from_str::<Value>(&reply.text);
    json!({"tool": name, "result": read.unwrap_or(Value::String(reply.text))})
}
