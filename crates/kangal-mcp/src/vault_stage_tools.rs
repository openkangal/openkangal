// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault tools about the whole vault (docs/design/vault.md): baselines,
//! change requests and the check. A decision on a change needs a person
//! unless the vault setting `agents_may_release` allows an agent.

use crate::tools::Reply;
use crate::vault_tools::{flag, item_of, item_prop, run_order, text, tool, Args};
use crate::Handler;
use kangal_core::vault_bridge::VOrder;
use kangal_core::workspace::Workspace;
use kangal_vault::{Baseline, ChangeOrder};
use serde_json::{json, Value};

pub const TOOLS: &[&str] = &[
    "vault_baselines",
    "vault_make_baseline",
    "vault_open_baseline",
    "vault_changes",
    "vault_request_change",
    "vault_move_change",
    "vault_verify",
];

/// Those that answer with their own JSON.
pub const QUERIES: &[&str] = &["vault_baselines", "vault_changes", "vault_verify"];

pub fn definitions() -> Vec<Value> {
    let name = json!({"type": "string"});
    let comment = json!({"type": "string"});
    vec![
        tool(
            "vault_baselines",
            "The baselines of the vault, newest first: name, author, date, comment and every document each holds with its iteration.",
            json!({}),
            &[],
        ),
        tool(
            "vault_make_baseline",
            "Data > Baselines: records the newest iteration of an item and of everything it pins, all the way down, under a name. A baseline never changes; the name must be new.",
            json!({"name": name, "item": item_prop(), "comment": comment}),
            &["name"],
        ),
        tool(
            "vault_open_baseline",
            "Opens everything a baseline holds, read-only, at the iterations it recorded, from a folder of its own in the work folder.",
            json!({"name": name, "folder": {"type": "string"}}),
            &["name"],
        ),
        tool(
            "vault_changes",
            "The change requests of the vault: name, problem, state (draft, submitted, approved, rejected, implemented, closed), the items with the revision each started from, and every step with user and date.",
            json!({}),
            &[],
        ),
        tool(
            "vault_request_change",
            "Data > Change Requests: a new change request in Draft about items of the vault (ids, names or part numbers).",
            json!({"name": name, "problem": {"type": "string"}, "items": {"type": "array", "items": {"type": "string"}, "minItems": 1}}),
            &["name", "items"],
        ),
        tool(
            "vault_move_change",
            "Moves a change request one step on: Draft, Submitted, Approved, Implemented (releases the new revisions of its items together), Closed; reject turns a submitted one down. The decision is refused for an agent unless the vault allows it.",
            json!({"name": name, "reject": {"type": "boolean"}, "comment": comment}),
            &["name"],
        ),
        tool(
            "vault_verify",
            "Reads every document in the vault and compares it with its content hash: how many were read and what is missing or damaged. Changes nothing.",
            json!({}),
            &[],
        ),
    ]
}

fn baseline_json(b: &Baseline) -> Value {
    let entry = |e: &kangal_vault::BaselineEntry| json!({"item": e.id, "name": e.name, "iteration": e.label});
    json!({
        "name": b.name, "comment": b.comment, "author": b.author, "agent": b.agent,
        "date": b.date, "documents": b.entries.iter().map(entry).collect::<Vec<_>>(),
        "missing": b.missing,
    })
}

fn change_json(c: &ChangeOrder) -> Value {
    let item = |a: &kangal_vault::Affected| json!({"item": a.id, "name": a.name, "from": a.from});
    let step = |s: &kangal_vault::Step| {
        json!({"state": s.state.key(), "user": s.user, "agent": s.agent, "date": s.date,
            "comment": s.comment})
    };
    json!({
        "name": c.name, "problem": c.problem, "state": c.state().key(),
        "items": c.items.iter().map(item).collect::<Vec<_>>(),
        "steps": c.steps.iter().map(step).collect::<Vec<_>>(),
    })
}

/// The ids of the items an `items` argument names.
fn items_arg(ws: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let named = args
        .get("items")
        .and_then(Value::as_array)
        .ok_or("'items' is a list of items of the vault")?;
    let mut ids = Vec::new();
    for v in named {
        let mut one = Args::new();
        one.insert("item".into(), v.clone());
        if !v.is_string() {
            return Err(format!("{v} is no item: give its id, name or part number"));
        }
        ids.push(item_of(ws, &one)?.id);
    }
    Ok(ids)
}

fn name_arg(args: &Args) -> Result<String, String> {
    text(args, "name")
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "'name' must not be empty".to_owned())
}

fn order(ws: &mut Workspace, name: &str, args: &Args) -> Result<VOrder, String> {
    let called = name_arg(args)?;
    let words = |key: &str| text(args, key).unwrap_or("").to_owned();
    Ok(match name {
        "vault_make_baseline" => VOrder::Baseline {
            id: item_of(ws, args)?.id,
            name: called,
            comment: words("comment"),
        },
        "vault_open_baseline" => VOrder::OpenBaseline {
            name: called,
            folder: words("folder"),
        },
        "vault_request_change" => VOrder::RequestChange {
            name: called,
            problem: words("problem"),
            ids: items_arg(ws, args)?,
        },
        _ => VOrder::MoveChange {
            name: called,
            reject: flag(args, "reject"),
            comment: words("comment"),
        },
    })
}

/// Runs the tool `name`; the vault is open and the arguments have their types.
pub fn call(h: &mut Handler, ws: &mut Workspace, name: &str, args: &Args) -> Reply {
    match name {
        "vault_baselines" => {
            let all: Vec<Value> = ws.vault_baselines().iter().map(baseline_json).collect();
            Reply::ok(json!({"baselines": all}).to_string())
        }
        "vault_changes" => {
            let all: Vec<Value> = ws.vault_changes().iter().map(change_json).collect();
            Reply::ok(json!({"changes": all}).to_string())
        }
        "vault_verify" => match ws.vault_check() {
            Ok((read, faults)) => {
                let fault = |f: &kangal_vault::Fault| {
                    let (key, about) = f.text();
                    json!({"fault": key.trim_start_matches("vault_fault_"), "about": about})
                };
                let faults: Vec<Value> = faults.iter().map(fault).collect();
                Reply::ok(json!({"iterations_read": read, "faults": faults}).to_string())
            }
            Err(e) => Reply::error(e),
        },
        _ => {
            let order = order(ws, name, args);
            run_order(h, ws, order)
        }
    }
}
