// SPDX-License-Identifier: AGPL-3.0-or-later
//! The node types and their ports as a list for agents and the help.

use super::*;
use kangal_artisan::node::{OptionSpec, PortSpec};
use kangal_artisan::{Graph, Node};
use std::borrow::Cow;

/// Every node type the part knows, for agents and help: id, title,
/// summary, group, and the inputs, outputs and options with their types.
pub fn catalogue_json() -> serde_json::Value {
    types_json(registry())
}

fn port_json(p: &PortSpec) -> serde_json::Value {
    serde_json::json!({
        "name": p.name,
        "type": p.ty.name(),
        "access": format!("{:?}", p.access).to_lowercase(),
        "default": p.default,
        "unit": p.angle().map(|u| u.short()),
        "summary": p.summary,
    })
}

/// The ports of the blocks of `graph` whose ports follow from their
/// settings: a catalogue has an output for each column.
pub fn own_ports_json(registry: &Registry, graph: &Graph) -> serde_json::Value {
    let own = |n: &Node| {
        let def = registry.of(n).filter(|d| matches!(d, Cow::Owned(_)))?;
        let ports = |list: &[PortSpec]| list.iter().map(port_json).collect::<Vec<_>>();
        let usual = registry.get(&n.ty).map_or(0, |d| d.options.len());
        let own = def.options.iter().skip(usual);
        Some(serde_json::json!({
            "node": n.id,
            "inputs": ports(&def.inputs),
            "outputs": ports(&def.outputs),
            "options": own.map(option_json).collect::<Vec<_>>(),
        }))
    };
    graph.nodes.iter().filter_map(own).collect()
}

fn option_json(o: &OptionSpec) -> serde_json::Value {
    serde_json::json!({
        "name": o.name,
        "default": o.default,
        "unit": o.angle().map(|u| u.short()),
        "summary": o.summary,
    })
}

/// The types of `registry`, as [`catalogue_json`] lists them.
pub fn types_json(registry: &Registry) -> serde_json::Value {
    use serde_json::json;
    let port = port_json;
    let nodes: Vec<_> = registry
        .defs()
        .map(|d| {
            json!({
                "type": d.id,
                "title": d.title,
                "summary": d.summary,
                "group": d.group,
                "inputs": d.inputs.iter().map(port).collect::<Vec<_>>(),
                "outputs": d.outputs.iter().map(port).collect::<Vec<_>>(),
                "options": d.options.iter().map(option_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "nodes": nodes })
}
