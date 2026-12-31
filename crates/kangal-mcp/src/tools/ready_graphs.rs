// SPDX-License-Identifier: AGPL-3.0-or-later
//! `ready_graphs` and `catalogue_file`: the graphs of Artisan's start page
//! (docs/design/artisan-core.md §16), and the tables that fill a block of
//! items (docs/design/market-items.md).

use super::*;
use kangal_core::artisan::engine::NodeId;
use kangal_core::artisan_examples::EXAMPLES;
use kangal_core::session_catalogue::Block;

pub(super) const TOOLS: &[&str] = &["ready_graphs", "catalogue_file"];

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "ready_graphs",
            "The ready graphs on the start page of Artisan, each with a key and what it shows. With open the \
             one of that key becomes a new graph of the part, with its body; artisan_read reads it, \
             artisan_edit changes it.",
            schema(
                json!({"open": {"type": "string", "enum": EXAMPLES.iter().map(|e| e.key).collect::<Vec<_>>(), "description": "The key of the graph to open"}}),
                &[],
            ),
        ),
        tool(
            "catalogue_file",
            "The table behind a block of items (item.catalogue@1) of an Artisan graph or, without feature, of the \
             design graph in front. fill reads comma, semicolon or tab separated text, from the file at path or \
             given as text, and says what changed; read_again reads the file it came from again; save writes it as \
             a .csv to path, or gives it back as base64. One item, column or cell: the edit catalogue of \
             artisan_edit and graph_edit.",
            schema(
                json!({
                    "action": {"type": "string", "enum": ["fill", "read_again", "save"]},
                    "feature": feature_prop("The Artisan graph; none: the design graph in front"),
                    "node": {"type": "integer", "description": "The block"},
                    "inside": {"type": "array", "items": {"type": "integer"}, "description": "The clusters it lies in, the outermost first"},
                    "path": {"type": "string", "description": "fill: the file to read; save: where it goes"},
                    "overwrite": overwrite_prop(),
                    "text": {"type": "string", "description": "fill: the table itself, instead of path"},
                }),
                &["action", "node"],
            ),
        ),
    ]
}

fn node(v: &Value) -> Result<NodeId, String> {
    let id = v.as_u64().and_then(|n| u32::try_from(n).ok());
    id.map(NodeId).ok_or_else(|| "a block is a number".into())
}

fn block(s: &Session, args: &Args) -> Result<Block, String> {
    let named = args.get("feature").filter(|v| !v.is_null());
    let inside = args.get("inside").and_then(Value::as_array);
    Ok(Block {
        feature: named.map(|v| feature(s, Some(v))).transpose()?,
        inside: (inside.into_iter().flatten())
            .map(node)
            .collect::<Result<_, _>>()?,
        node: node(args.get("node").unwrap_or(&Value::Null))?,
    })
}

fn catalogue(h: &mut Handler, s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let block = block(s, args)?;
    let path = opt_string(args, "path")?;
    match string(args, "action")? {
        "fill" => {
            let text = match (opt_string(args, "text")?, path) {
                (Some(text), None) => text.to_owned(),
                (None, Some(path)) => h.text_at(path)?,
                _ => return Err("give either 'path' or 'text'".into()),
            };
            let from = path.map(|p| h.full_place(p));
            let said = s.fill_catalogue(&block, &text, from.as_deref())?;
            Ok(vec![said])
        }
        "read_again" => s.read_catalogue_again(&block).map(|()| Vec::new()),
        "save" => {
            s.save_catalogue(&block)?;
            h.files_go_to(path);
            Ok(Vec::new())
        }
        other => Err(format!("there is no action '{other}'")),
    }
}

fn list() -> Reply {
    let graphs = EXAMPLES.iter();
    let graphs = graphs.map(|e| json!({"key": e.key, "title": e.title, "summary": e.summary}));
    Reply::ok(json!({"graphs": graphs.collect::<Vec<_>>()}).to_string())
}

pub(super) fn call(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Reply {
    if name == "catalogue_file" {
        return mutate(h, s, |h, s| catalogue(h, s, args));
    }
    match opt_string(args, "open") {
        Ok(None) => list(),
        Ok(Some(key)) => mutate(h, s, |_, s| {
            let id = s.open_artisan_example(key)?;
            Ok(vec![format!("added {}", state::feature_name(s, id))])
        }),
        Err(why) => Reply::error(why),
    }
}
