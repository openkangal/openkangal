// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's library of blocks for agents (docs/design/artisan-core.md §19):
//! listed by artisan_read, and the edits of artisan_edit that place, renew
//! and save a block. The folder is read again each time: others save to it.

use super::*;
use kangal_core::artisan::engine::node::{OptionSpec, PortSpec};
use kangal_core::artisan::engine::{Node, NodeId};
use kangal_core::artisan::{registry, ArtisanEdit, Fragment};
use kangal_core::block_library::{LibraryBlock, NewBlock};
use kangal_core::doc::FeatureId;

fn read_again(h: &mut Handler, s: &mut Workspace) {
    s.want_block_library(true);
    h.service(s);
}

fn block_json(b: &LibraryBlock) -> Value {
    let shown = b.blocks.nodes.first().filter(|_| b.cluster.is_some());
    let def = shown.and_then(|n: &Node| registry().of(n));
    let ports = |list: &[PortSpec]| -> Vec<&'static str> { list.iter().map(|p| p.name).collect() };
    let settings = |all: &[OptionSpec]| -> Vec<Value> {
        let own = all.iter().filter(|o| {
            let cluster = b.cluster.as_ref();
            cluster.is_some_and(|d| d.settings.iter().any(|s| s.name == o.name))
        });
        own.map(|o| json!({"name": o.name, "default": o.default}))
            .collect()
    };
    json!({
        "id": b.about.id,
        "version": b.about.version,
        "name": b.about.name,
        "group": b.about.group,
        "note": b.about.note,
        "file": b.location,
        "can_be_linked": b.cluster.is_some(),
        "inputs": def.as_ref().map(|d| ports(&d.inputs)),
        "outputs": def.as_ref().map(|d| ports(&d.outputs)),
        "settings": def.as_ref().map(|d| settings(&d.options)),
    })
}

/// The library, as artisan_read gives it.
pub(super) fn list(h: &mut Handler, s: &mut Workspace) -> Value {
    read_again(h, s);
    let library = s.block_library();
    json!({
        "folder": s.cx.block_library_folder(),
        "library": library.blocks().iter().map(|b| block_json(b)).collect::<Vec<_>>(),
        "problems": library.problems,
    })
}

fn text(e: &Value, key: &str) -> String {
    let found = e.get(key).and_then(Value::as_str);
    found.unwrap_or_default().to_owned()
}

fn node(v: &Value) -> Result<NodeId, String> {
    let id = v.as_u64().and_then(|n| u32::try_from(n).ok());
    id.map(NodeId).ok_or_else(|| "a node is a number".into())
}

/// Does `e` if it is an edit of the library; says what was done.
pub(super) fn edit(
    h: &mut Handler,
    s: &mut Workspace,
    id: FeatureId,
    e: &Value,
) -> Option<Result<String, String>> {
    let done = match e.get("edit")?.as_str()? {
        "from_library" => {
            read_again(h, s);
            place(s, id, e)
        }
        "update_from_library" => {
            read_again(h, s);
            update(s, id, e)
        }
        "to_library" => {
            read_again(h, s);
            save(h, s, id, e)
        }
        _ => return None,
    };
    Some(done)
}

fn place(s: &mut Workspace, id: FeatureId, e: &Value) -> Result<String, String> {
    let linked = e.get("linked").and_then(Value::as_bool).unwrap_or_default();
    let mut fragment = s.library_fragment(&text(e, "block"), linked)?;
    if let Some(at) = e.get("at").and_then(Value::as_array) {
        let at = |i: usize| at.get(i).and_then(Value::as_f64).unwrap_or_default() as f32;
        let corner = fragment.corner().unwrap_or_default();
        for p in fragment.positions.values_mut() {
            *p = [p[0] - corner[0] + at(0), p[1] - corner[1] + at(1)];
        }
    }
    let offset = [0.0, 0.0];
    let made = s.artisan_edit(id, &ArtisanEdit::Paste { fragment, offset })?;
    Ok(made.map_or_else(|| "placed".to_owned(), |n| format!("made {n}")))
}

fn update(s: &mut Workspace, id: FeatureId, e: &Value) -> Result<String, String> {
    let at = node(e.get("node").unwrap_or(&Value::Null))?;
    let own = s.artisan(id)?.graph.graph.node(at).cloned();
    let own = own.ok_or_else(|| format!("there is no node {at}"))?;
    let change = s.library_update(&own)?;
    s.artisan_edit(id, &change)?;
    Ok("it is as in the library".into())
}

fn save(h: &mut Handler, s: &mut Workspace, id: FeatureId, e: &Value) -> Result<String, String> {
    let nodes = e.get("nodes").and_then(Value::as_array);
    let nodes = nodes.ok_or("'nodes' is an array of node ids")?;
    let nodes = nodes.iter().map(node).collect::<Result<Vec<_>, _>>()?;
    let name = text(e, "name");
    let is_version = e.get("new_version") == Some(&json!(true));
    let there = s.block_library().find(&name);
    let there = there.map(|b| (b.about.id.clone(), b.about.version));
    if is_version && there.is_none() {
        return Err(format!("the library has no '{name}'"));
    }
    let blocks = Fragment::of(&s.artisan(id)?.graph, &nodes);
    s.save_to_library(NewBlock {
        name,
        group: text(e, "group"),
        note: text(e, "note"),
        picture: text(e, "picture"),
        blocks,
        replaces: there.filter(|_| is_version),
    })?;
    let notes = h.service(s);
    match s.status_text.clone() {
        Some(said) if notes.iter().any(|n| n.starts_with("wrote ")) => Ok(said),
        Some(why) => Err(why),
        None => Err(notes.join("; ")),
    }
}
