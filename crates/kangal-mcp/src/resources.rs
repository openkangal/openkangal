// SPDX-License-Identifier: AGPL-3.0-or-later
//! The open documents as MCP resources: what an agent (or the person beside
//! it) attaches to a conversation without calling a tool. Each is the answer
//! of the reading tool with the same contents, of the document its address
//! names.
//!
//! The list is asked for, not announced: the server sends nothing outside a
//! call, so it declares neither `listChanged` nor subscriptions.

use crate::{base64, code, guide, map, tools, Handler};
use kangal_core::name::{address, shown};
use kangal_core::workspace::Workspace;
use serde_json::{json, Map, Value};

const DOCUMENT: &str = address!("document/");
const FORMAT: &str = address!("format");

/// What can be read of a document: the last part of the address, the tool,
/// its media type and what it is.
const PARTS: [(&str, &str, &str, &str); 5] = [
    (
        "state",
        "get_state",
        "application/json",
        "Tree, dimensions, volumes and errors",
    ),
    (
        "file",
        "get_document_text",
        "",
        "The document as its file has it",
    ),
    (
        "journal",
        "get_journal",
        "text/plain",
        "What was done, as a macro",
    ),
    (
        "parameters",
        "list_parameters",
        "application/json",
        "Parameters and relations",
    ),
    (
        "picture",
        "render_shaded",
        "image/png",
        "A shaded picture of the model",
    ),
];

fn media(tool: &str, given: &'static str) -> &'static str {
    match tool {
        "get_document_text" => kangal_core::format::MEDIA_TYPE,
        _ => given,
    }
}

/// `resources/list`: the map, the format, the guide and the parts of every
/// open document.
pub fn list(ws: &Workspace) -> Value {
    let mut rows = vec![map::row()];
    rows.push(json!({
        "uri": FORMAT,
        "name": concat!(shown!(), " file format"),
        "description": "The specification of the document format",
        "mimeType": "text/markdown",
    }));
    rows.push(guide::row());
    for d in ws.documents() {
        let name = ws.document(d.id).map(|s| s.cx.doc.state.name.clone());
        let name = name.unwrap_or_default();
        for (part, tool, given, what) in PARTS {
            rows.push(json!({
                "uri": format!("{DOCUMENT}{}/{part}", d.id),
                "name": format!("{name}: {part}"),
                "description": what,
                "mimeType": media(tool, given),
            }));
        }
    }
    json!({ "resources": rows })
}

/// `resources/templates/list`.
pub fn templates() -> Value {
    let mut rows: Vec<Value> = PARTS
        .iter()
        .map(|(part, tool, given, what)| {
            json!({
                "uriTemplate": format!("{DOCUMENT}{{document}}/{part}"),
                "name": format!("Document {part}"),
                "description": format!("{what}; document: an id of list_documents"),
                "mimeType": media(tool, given),
            })
        })
        .collect();
    rows.push(guide::template());
    rows.push(map::template());
    json!({ "resourceTemplates": rows })
}

/// JSON-RPC code of an address that names nothing.
const NOT_FOUND: i64 = -32002;

/// `resources/read`.
pub fn read(h: &mut Handler, ws: &mut Workspace, params: &Value) -> Result<Value, (i64, String)> {
    let uri = params.get("uri").and_then(Value::as_str);
    let uri = uri.ok_or((
        code::INVALID_PARAMS,
        "resources/read needs a uri".to_owned(),
    ))?;
    let missing = || (NOT_FOUND, format!("Resource not found: {uri}"));
    let page = map::at_address(ws, uri);
    if page.is_some() {
        h.clients.current().knows_map = true;
    }
    if let Some(text) = page.or_else(|| guide::text(uri).map(str::to_owned)) {
        let contents = json!({"uri": uri, "mimeType": "text/markdown", "text": text});
        return Ok(json!({ "contents": [contents] }));
    }
    let mut args = Map::new();
    let (tool, media_type) = if uri == FORMAT {
        ("get_format_spec", "text/markdown")
    } else {
        let rest = uri.strip_prefix(DOCUMENT).ok_or_else(missing)?;
        let (id, part) = rest.split_once('/').ok_or_else(missing)?;
        let id: u64 = id.parse().map_err(|_| missing())?;
        let row = PARTS.iter().find(|p| p.0 == part).ok_or_else(missing)?;
        args.insert("document".into(), json!(id));
        (row.1, media(row.1, row.2))
    };
    let reply = tools::call(h, ws, tool, &args).ok_or_else(missing)?;
    if reply.is_error {
        return Err((NOT_FOUND, reply.text));
    }
    let mut contents = json!({"uri": uri, "mimeType": media_type});
    match reply.png {
        Some(png) => contents["blob"] = json!(base64::encode(&png)),
        None => contents["text"] = json!(reply.text),
    }
    Ok(json!({ "contents": [contents] }))
}
