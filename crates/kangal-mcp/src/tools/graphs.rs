// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design graphs for agents (docs/design/design-loop.md): what the graph in
//! front holds and what it may name, and its edits. It is run, compared and
//! applied with run_command, as in the window. In an analysis they are of the
//! block diagram of the current study (docs/design/block-diagrams.md).

use super::*;
use kangal_core::artisan::engine::{NodeState, PortRef};
use kangal_core::artisan::ArtisanEdit;
use kangal_core::artisan_report::NodeReport;
use kangal_core::design_loop::engine::{is_only_within, Round};
use kangal_core::design_loop::{DesignLoop, LoopEdit, NUMBER, STUDY};

pub(super) const TOOLS: &[&str] = &["graph_edit", "graph_read"];

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "graph_edit",
            "Changes the design graph in front (new_document kind 'graph'), or in an analysis the block diagram of \
             the current Blocks over Time study (ana_case_blocks), in order; the first refused edit \
             stops the rest and says why. The edits are those of artisan_edit (add_node, remove_node, \
             set_constant, set_option, connect, disconnect, move, catalogue, ...), and \
             connect_back {from: {node, port}, to: {node, port}, start: [values]}: a feedback wire, which \
             carries the value of the round before and has start in the first round; disconnect_back {to}. \
             set_option of a design variable takes as \"of\" the name of a dimension, of a study result as \
             \"study\" the name of a study, both as graph_read lists them: {\"Text\": \"Bracket\\\\Pad.1\\\\...\"}. A catalogue \
             (item.catalogue@1) or a loop.choice@1 with the option search true is left to Goal Search, which tries \
             the items that fit; a variable with the option \"values\" ({\"Text\": \"1; 1.5; 2\"}) takes only these. Nothing \
             is computed: run_command graph_run runs the rounds, graph_run_once one more, graph_compare shows \
             them, graph_apply gives a design to the model. In a block diagram wires may go round without connect_back, \
             types are those of graph_read with types true (time.*), a wire between shafts, rods or places \
             with a temperature joins both sides, time.look@1 shows a value over time, time.loop_cut@1 gives gain and \
             phase of a loop; layout with the change {do: \"name\", node, name} names a block and its line; ana_compute computes it.",
            schema(
                json!({"edits": {"type": "array", "items": {"type": "object"}, "description": "The edits, in order"}}),
                &["edits"],
            ),
        ),
        tool(
            "graph_read",
            "The design graph in front, or the block diagram of the current study (its blocks and wires and what \
             each block lacks). Of a design graph: its blocks, wires and feedback wires as stored, what each block \
             stands for, its state and its values in the round shown, the rounds that were run (the \
             variables, whether the requirements hold and which of them miss their limit but stay within \
             their tolerance, what went wrong), how they ended and the best of a search; \
             and the dimensions and studies its blocks may name. With types true also every type of block. Lengths are mm, angles degrees, stresses MPa, masses kg; a port with unit rad (of a formula block or a curve) counts in radians and also takes {\"Text\": \"360 deg\"}.",
            schema(
                json!({"types": {"type": "boolean", "description": "List the types of blocks too"}}),
                &[],
            ),
        ),
    ]
}

/// An edit as an agent writes it.
fn read_edit(e: &Value) -> Result<LoopEdit, String> {
    let port = |name: &str| -> Result<PortRef, String> {
        let given = e.get(name).cloned().unwrap_or(Value::Null);
        serde_json::from_value(given).map_err(|why| format!("'{name}': {why}"))
    };
    match e.get("edit").and_then(Value::as_str) {
        Some("connect_back") => {
            let start = e.get("start").cloned().unwrap_or(json!([]));
            Ok(LoopEdit::ConnectBack {
                from: port("from")?,
                to: port("to")?,
                start: serde_json::from_value(start).map_err(|why| format!("'start': {why}"))?,
            })
        }
        Some("disconnect_back") => Ok(LoopEdit::DisconnectBack { to: port("to")? }),
        _ => {
            let change: ArtisanEdit =
                serde_json::from_value(e.clone()).map_err(|w| w.to_string())?;
            Ok(LoopEdit::Blocks { change })
        }
    }
}

/// Is an analysis with a block diagram in front?
fn is_diagram(s: &Workspace) -> bool {
    s.is_analysis() && s.has_diagram()
}

fn edit_one(s: &mut Workspace, e: &Value) -> Result<Option<u32>, String> {
    if !is_diagram(s) {
        return s.graph_edit(&read_edit(e)?);
    }
    match read_edit(e)? {
        LoopEdit::Blocks { change } => s.diagram_edit(&change),
        LoopEdit::ConnectBack { .. } | LoopEdit::DisconnectBack { .. } => {
            Err("the wires of a block diagram may go round: use connect".into())
        }
    }
}

fn edit(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let edits = args.get("edits").and_then(Value::as_array);
    let edits = edits.ok_or("'edits' is an array of edits")?;
    let mut notes = Vec::new();
    for (i, e) in edits.iter().enumerate() {
        let made = edit_one(s, e).map_err(|why| format!("edit {}: {why}", i + 1))?;
        notes.extend(made.map(|n| format!("edit {}: made {n}", i + 1)));
    }
    Ok(notes)
}

fn block_json(r: &NodeReport) -> Value {
    let (state, detail) = match &r.state {
        NodeState::Ok => ("ok", json!(null)),
        NodeState::Warning(w) => ("warning", json!(w)),
        NodeState::Error(e) => ("error", json!(e)),
        NodeState::Stale => ("out of date", json!(null)),
    };
    let values = r.outputs.iter().map(|o| (o.port.clone(), json!(o.first)));
    json!({
        "node": r.node,
        "stands_for": r.label,
        "state": state,
        "detail": detail,
        "values": values.collect::<serde_json::Map<_, _>>(),
    })
}

/// A design with the numbers of its blocks: what was measured, not only
/// whether it holds, and which requirements only their tolerance keeps.
fn round_json(own: &DesignLoop, r: &Round) -> Value {
    let nodes = own.graph.graph().nodes.iter();
    let within = nodes.filter(|n| is_only_within(n, r)).map(|n| n.id);
    let measured = r.values.iter();
    let measured = measured.map(|(port, values)| json!({"port": port, "values": values}));
    json!({
        "design": r.design,
        "holds": r.holds,
        "missed_within_tolerance": within.collect::<Vec<_>>(),
        "values": measured.collect::<Vec<_>>(),
        "troubles": r.troubles,
    })
}

fn read_diagram(s: &Workspace, with_types: bool) -> Result<Value, String> {
    let blocks = kangal_core::diagram::registry();
    let (study, drawn) = s.diagram()?;
    let lacks = s.diagram_report();
    let mut out = json!({
        "study": study,
        "graph": drawn,
        "ports": kangal_core::artisan::own_ports_json(blocks, &drawn.graph),
        "blocks": lacks.nodes.iter().map(block_json).collect::<Vec<_>>(),
    });
    if with_types {
        out["types"] = kangal_core::artisan::types_json(blocks);
    }
    Ok(out)
}

fn read(s: &Workspace, args: &Args) -> Result<Value, String> {
    let with_types = args.get("types").and_then(Value::as_bool) == Some(true);
    if is_diagram(s) {
        return read_diagram(s, with_types);
    }
    let own = s.design_graph()?;
    let sources = &s.cx.graph;
    let report = s.design_graph_report();
    let studies = sources.named.iter().flat_map(|n| {
        let name = move |s: &kangal_core::analysis::Study| format!("{}\\{}", n.name(), s.name);
        n.studies().iter().map(name)
    });
    let results = own
        .graph
        .graph()
        .nodes
        .iter()
        .filter(|n| n.options.contains_key(STUDY));
    let results = results.map(|n| {
        let all = s.design_graph_choices(n, NUMBER).into_iter();
        json!({"node": n.id, "numbers": all.map(|c| c.value).collect::<Vec<_>>()})
    });
    let rounds = own.history.rounds.iter().map(|r| round_json(own, r));
    let blocks = kangal_core::registry::registry().graph_blocks();
    let ports = kangal_core::artisan::own_ports_json(blocks.registry(), own.graph.graph());
    let mut out = json!({
        "graph": own.graph,
        "ports": ports,
        "blocks": report.nodes.iter().map(block_json).collect::<Vec<_>>(),
        "rounds": rounds.collect::<Vec<_>>(),
        "end": own.history.end,
        "ended": report.rounds.as_ref().map(|r| r.ended.as_str()),
        "best": own.history.best,
        "analyses": sources.named.iter().map(|n| n.name()).collect::<Vec<_>>(),
        "not_open": sources.missing.iter().map(|m| &m.0).collect::<Vec<_>>(),
        "dimensions": sources.dimensions().iter().map(|d| {
            json!({"name": d.name(), "value": d.row.value})
        }).collect::<Vec<_>>(),
        "values": sources.values().iter().map(|d| d.name()).collect::<Vec<_>>(),
        "studies": studies.collect::<Vec<_>>(),
        "results": results.collect::<Vec<_>>(),
    });
    if with_types {
        out["types"] = kangal_core::artisan::types_json(blocks.registry());
    }
    Ok(out)
}

pub(super) fn call(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    match name {
        "graph_edit" => Some(mutate(h, s, |_, s| edit(s, args))),
        "graph_read" => Some(match read(s, args) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(why) => Reply::error(why),
        }),
        _ => None,
    }
}
