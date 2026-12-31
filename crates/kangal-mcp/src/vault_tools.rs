// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault tools (docs/design/vault.md, D8): the Data commands without a
//! dialog. An agent may check out, check in, promote to Frozen, revise and
//! query; Release and Obsolete need a person unless the vault setting
//! `agents_may_release` allows them. Every event the vault records says
//! which client made it.

use crate::tools::{flag_argument, mutate, text_argument, Reply};
use crate::Handler;
use kangal_core::vault_bridge::{ItemRow, VOrder};
use kangal_core::workspace::Workspace;
use kangal_vault::{Rule, State};
use serde_json::{json, Map, Value};

pub const TOOLS: &[&str] = &[
    "vault_attach",
    "vault_status",
    "vault_search",
    "vault_save",
    "vault_open",
    "vault_check_out",
    "vault_check_in",
    "vault_undo_check_out",
    "vault_history",
    "vault_diff",
    "vault_where_used",
    "vault_impact",
    "vault_promote",
    "vault_demote",
    "vault_revise",
    "vault_paper",
];

/// Is `name` a tool about the vault?
pub fn is_tool(name: &str) -> bool {
    TOOLS.contains(&name) || crate::vault_stage_tools::TOOLS.contains(&name)
}

/// The tools that answer with their own JSON (the rest answer like every
/// mutating tool, with what changed).
pub const QUERIES: &[&str] = &[
    "vault_status",
    "vault_search",
    "vault_history",
    "vault_diff",
    "vault_where_used",
    "vault_impact",
];

pub(crate) fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
        "outputSchema": crate::output::output_schema(name),
    })
}

pub(crate) fn item_prop() -> Value {
    json!({"type": "string", "description": "The item: its permanent id, its name or its part number (default: the active document's item)"})
}

pub fn definitions() -> Vec<Value> {
    let folder = json!({"type": "string", "description": "The work folder for working copies (default: the folder of the active item, else 'work' in the vault)"});
    vec![
        tool(
            "vault_attach",
            "Data > New Vault / Open Vault: opens the vault in a folder (making it when create is true). One vault is open at a time; the other vault tools need it.",
            json!({"directory": {"type": "string"}, "create": {"type": "boolean", "description": "Make the vault (the folder is made too); default false: open an existing one"}}),
            &["directory"],
        ),
        tool(
            "vault_status",
            "The open vault and where each open document stands: item, iteration (A.3), state (in_work, frozen, released, obsolete), who has it checked out, and links that pin an older iteration than the newest. Also whether agents may release.",
            json!({}),
            &[],
        ),
        tool(
            "vault_search",
            "Items of the vault: every word of 'query' must be found in the name, the part number, the kind (part, product, drawing) or a property of the newest iteration. Optionally only those in a state, by an author, or whose newest iteration is of the days from..to (2026-03-01, or 2026-03 for the month).",
            json!({"query": {"type": "string"}, "state": {"type": "string", "enum": State::KEYS}, "author": {"type": "string"}, "from": {"type": "string"}, "to": {"type": "string"}}),
            &[],
        ),
        tool(
            "vault_save",
            "Data > Save to Vault: puts the active document and the open documents it links to that are not in the vault into it as new items (A.1, In Work, checked in), parts before the products that use them.",
            json!({"comment": {"type": "string"}, "folder": folder}),
            &[],
        ),
        tool(
            "vault_open",
            "Data > Open from Vault: opens an item read-only as the revision rule says: as_saved, latest or latest_released (default latest), with the parts a product links to.",
            json!({"item": item_prop(), "rule": {"type": "string", "enum": ["as_saved", "latest", "latest_released"]}, "iteration": {"type": "string", "description": "Open exactly this iteration (A.2) instead of using a rule"}, "folder": folder}),
            &["item"],
        ),
        tool(
            "vault_check_out",
            "Data > Check Out: locks the item for you and opens a working copy you can edit. Refused when someone has it or its revision is Frozen, Released or Obsolete (use vault_revise).",
            json!({"item": item_prop(), "folder": folder}),
            &[],
        ),
        tool(
            "vault_check_in",
            "Data > Check In: puts your changes of the active document and the open documents it links to that you have checked out into the vault as new iterations, and releases the locks.",
            json!({"comment": {"type": "string"}, "pin_latest": {"type": "boolean", "description": "Pin the links to the newest iterations (Replace by latest); default false"}}),
            &[],
        ),
        tool(
            "vault_undo_check_out",
            "Data > Undo Check Out: gives up the check out of the active document and the documents it links to; the working copy goes back to what the vault holds.",
            json!({}),
            &[],
        ),
        tool(
            "vault_history",
            "The iterations of an item, newest first: label, author, agent, date, comment, state.",
            json!({"item": item_prop()}),
            &[],
        ),
        tool(
            "vault_diff",
            "What changed between iteration 'from' of an item and iteration 'to' (default: the open document): features added, removed, renamed, changed (with the parameters), reordered; components moved; links re-pinned.",
            json!({"item": item_prop(), "from": {"type": "string", "description": "An iteration, A.1"}, "to": {"type": "string"}}),
            &["from"],
        ),
        tool(
            "vault_where_used",
            "The revisions of other items whose pinned links name the item.",
            json!({"item": item_prop()}),
            &[],
        ),
        tool(
            "vault_impact",
            "Where the item is used all the way to the top, nearest first, with states: what a change would touch.",
            json!({"item": item_prop()}),
            &[],
        ),
        tool(
            "vault_promote",
            "Data > Promote: In Work to Frozen, Frozen to Released, Released to Obsolete. A Release needs every pinned link Released (with_links promotes them first). Release and Obsolete are refused for an agent unless the vault allows it.",
            json!({"item": item_prop(), "with_links": {"type": "boolean"}}),
            &[],
        ),
        tool(
            "vault_paper",
            "Data > History > Released Paper: the PDF made when a drawing was released (its revision, Released, the day and who released it), exactly as it was kept then. A drawing is released only when it is up to date with the parts it pins and has lost no dimension.",
            json!({"item": item_prop(), "revision": {"type": "string", "description": "The revision, B (default: the newest that has a paper)"}, "path": {"type": "string", "description": "Where to write the PDF; omit to get base64"}, "overwrite": crate::tools::overwrite_prop()}),
            &[],
        ),
        tool(
            "vault_demote",
            "Data > Demote: Frozen back to In Work.",
            json!({"item": item_prop()}),
            &[],
        ),
        tool(
            "vault_revise",
            "Data > Revise: the next revision of a Released item (B.1), In Work and checked out to you.",
            json!({"item": item_prop(), "folder": folder}),
            &[],
        ),
    ]
}

pub(crate) type Args = Map<String, Value>;

pub(crate) fn text<'a>(args: &'a Args, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

pub(crate) fn flag(args: &Args, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The item an `item` argument names, or the active document's.
pub(crate) fn item_of(ws: &mut Workspace, args: &Args) -> Result<ItemRow, String> {
    let items = ws.vault_search("", None);
    if let Some(q) = text(args, "item") {
        let lower = q.to_lowercase();
        let found = items.iter().find(|i| {
            i.id == q
                || i.name.to_lowercase() == lower
                || i.part_number
                    .as_deref()
                    .is_some_and(|p| p.to_lowercase() == lower)
        });
        return found
            .cloned()
            .ok_or_else(|| format!("no item '{q}' in the vault; vault_search lists them"));
    }
    let docs = ws.vault_documents();
    let active = ws.active_document();
    active
        .and_then(|a| docs.iter().find(|d| d.doc == a))
        .and_then(|d| d.status.as_ref())
        .and_then(|s| items.iter().find(|i| i.id == s.id).cloned())
        .ok_or_else(|| "the active document is not in the vault: give 'item'".to_owned())
}

fn need_vault(ws: &Workspace) -> Result<(), String> {
    if ws.vault_open() {
        Ok(())
    } else {
        Err("no vault is open: vault_attach opens one".into())
    }
}

fn item_json(i: &ItemRow) -> Value {
    json!({
        "id": i.id, "name": i.name, "kind": i.kind, "part_number": i.part_number,
        "iteration": i.label, "state": i.state.key(), "checked_out_by": i.lock, "mine": i.mine,
    })
}

fn state_arg(args: &Args) -> Result<Option<State>, String> {
    match text(args, "state") {
        None => Ok(None),
        Some(s) => State::KEYS
            .iter()
            .position(|k| *k == s)
            .map(|i| {
                Some(
                    [
                        State::InWork,
                        State::Frozen,
                        State::Released,
                        State::Obsolete,
                    ][i],
                )
            })
            .ok_or_else(|| format!("unknown state '{s}' (in_work, frozen, released, obsolete)")),
    }
}

/// Is every argument given of the type its tool declares? A wrong one is an
/// error, not a default: `with_links: "yes"` must not promote alone.
fn check_types(args: &Args) -> Result<(), String> {
    for key in args.keys() {
        match key.as_str() {
            "create" | "pin_latest" | "with_links" | "reject" => {
                flag_argument(args, key)?;
            }
            // A number or a name, a list of names; read by the caller.
            "document" | "items" => {}
            _ => {
                text_argument(args, key)?;
            }
        }
    }
    Ok(())
}

fn rule_arg(args: &Args) -> Result<Rule, String> {
    match text(args, "rule") {
        None | Some("latest") => Ok(Rule::Latest),
        Some("as_saved") => Ok(Rule::AsSaved),
        Some("latest_released") => Ok(Rule::LatestReleased),
        Some(other) => Err(format!(
            "unknown rule '{other}' (as_saved, latest, latest_released)"
        )),
    }
}

/// Runs a vault order as a mutating tool: what changed, and the vault's note.
/// The folder its files go to is made ready first, so that an order whose
/// files cannot be written is refused before it locks or stores anything.
pub(crate) fn run_order(
    h: &mut Handler,
    ws: &mut Workspace,
    order: Result<VOrder, String>,
) -> Reply {
    mutate(h, ws, |h, ws| {
        let order = order?;
        for folder in ws.vault_order_folders(&order) {
            h.storage.prepare_folder(&folder)?;
        }
        ws.vault_run(order).map(|note| vec![note])
    })
}

pub fn call(h: &mut Handler, ws: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    if let Err(e) = check_types(args) {
        return Some(Reply::error(e));
    }
    if name != "vault_attach" {
        if let Err(e) = need_vault(ws) {
            return Some(Reply::error(e));
        }
    }
    let folder = text(args, "folder").unwrap_or("").to_owned();
    Some(match name {
        n if crate::vault_stage_tools::TOOLS.contains(&n) => {
            crate::vault_stage_tools::call(h, ws, n, args)
        }
        "vault_attach" => {
            let order = text(args, "directory")
                .filter(|d| !d.trim().is_empty())
                .map(|d| VOrder::Attach {
                    directory: d.trim().to_owned(),
                    create: flag(args, "create"),
                })
                .ok_or_else(|| "'directory' is the vault folder".to_owned());
            run_order(h, ws, order)
        }
        "vault_status" => {
            let docs: Vec<Value> = ws
                .vault_documents()
                .into_iter()
                .map(|d| match d.status {
                    Some(s) => json!({
                        "document": d.doc, "name": d.name, "kind": d.kind, "modified": d.modified,
                        "in_vault": true, "item": s.id, "iteration": s.label, "newest": s.latest,
                        "state": s.state.key(), "checked_out_by": s.lock, "checked_out_by_you": s.mine,
                        "newer_links": s.newer.iter().map(|(n, p, l)| json!({"name": n, "pinned": p, "newest": l})).collect::<Vec<_>>(),
                    }),
                    None => json!({"document": d.doc, "name": d.name, "kind": d.kind,
                        "modified": d.modified, "in_vault": false}),
                })
                .collect();
            let (name, agents) = ws.vault_info().unwrap_or_default();
            Reply::ok(
                json!({"vault": name, "agents_may_release": agents, "documents": docs}).to_string(),
            )
        }
        "vault_search" => match state_arg(args) {
            Ok(state) => {
                let words = |key: &str| text(args, key).unwrap_or("").to_owned();
                let query = kangal_vault::Query {
                    text: words("query"),
                    state,
                    author: words("author"),
                    from: words("from"),
                    to: words("to"),
                };
                match ws.vault_ask(&query) {
                    Ok(found) => {
                        let items: Vec<Value> = found.iter().map(item_json).collect();
                        Reply::ok(json!({"items": items}).to_string())
                    }
                    Err(e) => Reply::error(e),
                }
            }
            Err(e) => Reply::error(e),
        },
        "vault_save" => {
            let docs: Vec<_> = ws
                .vault_documents()
                .into_iter()
                .filter(|d| d.status.is_none())
                .map(|d| d.doc)
                .collect();
            let tree = ws.vault_active_tree();
            let docs: Vec<_> = tree.into_iter().filter(|d| docs.contains(d)).collect();
            let order = Ok(VOrder::Save {
                docs,
                comment: text(args, "comment").unwrap_or("").to_owned(),
                folder,
            });
            run_order(h, ws, order)
        }
        "vault_open" => {
            let order = item_of(ws, args).and_then(|i| {
                let id = i.id;
                Ok(match text(args, "iteration") {
                    Some(label) => VOrder::OpenIteration {
                        id,
                        label: label.to_owned(),
                        folder,
                    },
                    None => VOrder::OpenItem {
                        id,
                        rule: rule_arg(args)?,
                        folder,
                    },
                })
            });
            run_order(h, ws, order)
        }
        "vault_check_out" => {
            let order = item_of(ws, args).map(|i| VOrder::CheckOut { id: i.id, folder });
            run_order(h, ws, order)
        }
        "vault_check_in" | "vault_undo_check_out" => {
            let mine: Vec<_> = {
                let tree = ws.vault_active_tree();
                let docs = ws.vault_documents();
                tree.into_iter()
                    .filter(|t| {
                        docs.iter()
                            .any(|d| d.doc == *t && d.status.as_ref().is_some_and(|s| s.mine))
                    })
                    .collect()
            };
            let order = if mine.is_empty() {
                Err("nothing is checked out by you here: vault_check_out first".to_owned())
            } else if name == "vault_check_in" {
                Ok(VOrder::CheckIn {
                    docs: mine,
                    comment: text(args, "comment").unwrap_or("").to_owned(),
                    repin: flag(args, "pin_latest"),
                })
            } else {
                Ok(VOrder::UndoCheckOut { docs: mine })
            };
            run_order(h, ws, order)
        }
        "vault_history" | "vault_where_used" | "vault_impact" => {
            let item = match item_of(ws, args) {
                Ok(i) => i,
                Err(e) => return Some(Reply::error(e)),
            };
            let Some(ins) = ws.vault_inspect_item(&item.id) else {
                return Some(Reply::error("no vault is open".into()));
            };
            let used = |u: &kangal_vault::Use| {
                json!({"item": u.item, "name": u.name, "part_number": u.part_number,
                    "iteration": u.label, "state": u.state.key(), "uses": u.pinned})
            };
            Reply::ok(
                match name {
                    "vault_history" => json!({"item": item_json(&item), "iterations": ins.history.iter().map(|r| json!({
                        "iteration": r.label, "author": r.author, "agent": r.agent, "date": r.date,
                        "comment": r.comment, "state": r.state.key()})).collect::<Vec<_>>()}),
                    "vault_where_used" => json!({"item": item_json(&item),
                        "used_by": ins.where_used.iter().map(used).collect::<Vec<_>>()}),
                    _ => json!({"item": item_json(&item), "impact": ins.impact.iter().map(|r| {
                        let mut u = used(&r.usage);
                        u["depth"] = json!(r.depth);
                        u
                    }).collect::<Vec<_>>()}),
                }
                .to_string(),
            )
        }
        "vault_diff" => {
            let item = match item_of(ws, args) {
                Ok(i) => i,
                Err(e) => return Some(Reply::error(e)),
            };
            let Some(from) = text(args, "from") else {
                return Some(Reply::error("'from' is an iteration such as A.1".into()));
            };
            match ws.vault_compare_item(&item.id, from, text(args, "to")) {
                Ok(changes) => Reply::ok(
                    json!({"item": item_json(&item), "from": from, "to": text(args, "to"),
                        "changes": changes.iter().map(|c| json!({
                            "change": c.kind.key().trim_start_matches("diff_"),
                            "scope": c.scope, "id": c.id, "name": c.name, "detail": c.detail,
                        })).collect::<Vec<_>>()})
                    .to_string(),
                ),
                Err(e) => Reply::error(e),
            }
        }
        "vault_paper" => {
            let order = item_of(ws, args).map(|i| VOrder::Paper {
                id: i.id,
                letter: text(args, "revision").map(str::to_owned),
            });
            if order.is_ok() {
                h.files_go_to(text(args, "path"));
            }
            run_order(h, ws, order)
        }
        "vault_promote" | "vault_demote" | "vault_revise" => {
            let order = item_of(ws, args).map(|i| match name {
                "vault_promote" => VOrder::Promote {
                    id: i.id,
                    with_links: flag(args, "with_links"),
                },
                "vault_demote" => VOrder::Demote { id: i.id },
                _ => VOrder::Revise { id: i.id, folder },
            });
            run_order(h, ws, order)
        }
        _ => return None,
    })
}
