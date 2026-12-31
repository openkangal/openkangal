// SPDX-License-Identifier: AGPL-3.0-or-later
//! Documents, components, constraints and recovery records.

use super::*;

/// The document a `document` argument names.
pub(super) fn document_arg(ws: &Workspace, value: &Value) -> Result<DocumentId, String> {
    let found = match value {
        Value::Number(n) => n
            .as_u64()
            .and_then(|n| DocumentId::try_from(n).ok())
            .filter(|&id| ws.document(id).is_some()),
        Value::String(text) => ws.find(text),
        _ => return Err("'document' is a document id or name".into()),
    };
    found.ok_or_else(|| format!("no open document {value}; list_documents gives the open ones"))
}

/// `list_components` of product document `id` as JSON.
pub(super) fn components_json(ws: &Workspace, id: DocumentId) -> Value {
    use kangal_core::workspace::assembly::Status;
    let components: Vec<Value> = ws
        .components(id)
        .into_iter()
        .map(|c| {
            let status = match &c.status {
                Status::Loaded => "loaded",
                Status::Unloaded => "unloaded",
                Status::Searching => "searching",
                Status::Missing(_) => "missing",
                Status::Cycle => "cycle",
                Status::Lost(..) => "lost",
            };
            let mut row = json!({
                "id": c.id,
                "instance": c.instance,
                "reference": c.reference,
                "kind": c.kind,
                "document_id": c.document_id,
                "document": c.document,
                "parent": c.parent,
                "placement": {
                    "rotation": c.placement.rotation,
                    "translation": c.placement.translation,
                },
                "status": status,
                "fixed": c.fixed,
                "dof": c.dof,
                "problem": ws.component_problem(c.id),
            });
            // The switches of Component State, where one is set.
            let switches = [
                ("off", c.off),
                ("not_listed", c.not_listed),
                ("weightless", c.weightless),
                ("lifted", c.lifted),
            ];
            for (name, _) in switches.iter().filter(|(_, on)| *on) {
                row[*name] = json!(true);
            }
            if let Some(shows) = &c.shows {
                row["shows"] = json!(shows);
            }
            if let Some(kg) = c.mass {
                row["typed_mass_kg"] = json!(kg);
            }
            if let Some(number) = &c.number {
                row["number"] = json!(number);
            }
            row
        })
        .collect();
    let mut out = json!({"product": ws.cx.doc.state.name, "components": components});
    // What a check or a sum over the product would be without.
    let away = ws.document(id).map(|s| &s.cx.constraints.absent[..]);
    let away = away.unwrap_or_default();
    if !away.is_empty() {
        let missed = away.iter().map(|a| a.missed(Lang::En));
        out["not_here"] = json!(missed.collect::<Vec<_>>());
    }
    out
}

/// The components of product document `id` that are not shown, with why, and
/// how to give them a document; null when all are there.
pub(crate) fn not_loaded_json(ws: &Workspace, id: Option<DocumentId>) -> Value {
    let list = id.map(|d| ws.not_loaded(d)).unwrap_or_default();
    if list.is_empty() {
        return Value::Null;
    }
    let components: Vec<Value> = list
        .iter()
        .map(|n| {
            json!({
                "component": n.component,
                "instance": n.instance,
                "product": n.product,
                "reason": match n.other {
                    _ if !n.several.is_empty() => {
                        "several files hold it and differ: open the one that is meant"
                    }
                    Some(_) => "another document lies at this path",
                    None => "no file",
                },
                "several": n.several,
                "path": n.other,
                "looked_for": n.looked,
            })
        })
        .collect();
    json!({
        "components": components,
        "help": "they keep their places and constraints; run_command asm_take_found takes the \
                 documents at 'path' for all of them; or select a component by its instance name \
                 and call replace_component with the file to take, or open the file of the \
                 document it was made with",
    })
}

/// `list_constraints` of product document `id` as JSON.
pub(super) fn constraints_json(ws: &Workspace, id: kangal_core::workspace::DocumentId) -> Value {
    let constraints: Vec<Value> = ws
        .constraints(id)
        .into_iter()
        .map(|k| {
            json!({
                "id": k.id,
                "name": k.name,
                "kind": k.kind,
                "value": k.value,
                "orientation": k.orientation,
                "mode": k.mode,
                "active": k.active,
                "state": k.state,
                "problem": k.problem,
                "components": k.components,
                "elements": k.elements,
            })
        })
        .collect();
    let dof: Vec<Value> = ws
        .components(id)
        .into_iter()
        .filter_map(|c| {
            c.dof
                .map(|d| json!({"id": c.id, "instance": c.instance, "dof": d}))
        })
        .collect();
    let needs_update = ws.document(id).is_some_and(|s| s.needs_update());
    json!({"constraints": constraints, "dof": dof, "needs_update": needs_update})
}

/// `list_documents` as JSON.
pub(super) fn documents_json(ws: &Workspace) -> Value {
    json!({
        "documents": ws.documents().iter().map(|d| json!({
            "id": d.id,
            "name": d.name,
            "location": d.location,
            "kind": d.kind.key(),
            "modified": d.modified,
            "units": ws.document(d.id).and_then(|s| s.cx.doc.units()).map(|u| u.name()),
            "active": d.active,
        })).collect::<Vec<_>>(),
        "active": ws.active_document(),
    })
}

pub(super) const NO_KEEPER: &str = "this server keeps no recovery data";

/// `list_recovery` as JSON.
pub(super) fn list_recovery(h: &Handler, ws: &Workspace) -> Reply {
    let Some(keeper) = &h.keeper else {
        return Reply::error(NO_KEEPER.to_owned());
    };
    let records: Vec<Value> = keeper
        .borrow_mut()
        .pending()
        .iter()
        .map(|r| {
            json!({
                "key": r.key,
                "document": r.document,
                "name": r.name,
                "location": r.location,
                "kind": r.kind,
                "steps": r.steps.len(),
                "unsaved": r.unsaved_text(ws.lang),
                "last_change": r.last_at_text(),
                "new_part": r.snapshot.is_none(),
                "contents": r.contents_text(ws.lang),
                "damaged": r.damaged,
            })
        })
        .collect();
    let unreadable: Vec<Value> = keeper
        .borrow_mut()
        .unreadable()
        .iter()
        .map(|u| json!({"key": u.key, "name": u.name, "bytes": u.bytes, "why": u.reason(ws.lang)}))
        .collect();
    let question = keeper.borrow().question().is_some();
    Reply::ok(
        json!({"records": records, "unreadable": unreadable, "question": question, "enabled": ws.cx.options.recovery})
            .to_string(),
    )
}

/// `answer_recovery`: the question the window asks at start.
pub(super) fn answer_recovery(
    h: &Handler,
    ws: &mut Workspace,
    args: &Args,
) -> Result<Vec<String>, String> {
    use kangal_core::recovery_question::Answer;
    let name = string(args, "answer")?;
    let answer = Answer::ALL
        .into_iter()
        .find(|a| a.key() == name)
        .ok_or_else(|| format!("unknown answer '{name}' (recover, discard or later)"))?;
    let keys: Option<Vec<String>> = match args.get("keys").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(
            serde_json::from_value(v.clone())
                .map_err(|_| "keys: a list of record keys (list_recovery)")?,
        ),
    };
    // Deleting is for good: the records are named, never "all checked".
    if answer == Answer::Discard && keys.is_none() {
        return Err("discard needs keys: name the records to delete (list_recovery)".into());
    }
    let keeper = h.keeper.clone().ok_or(NO_KEEPER)?;
    let done = keeper.borrow_mut().answer(ws, answer, keys.as_deref())?;
    let mut notes = vec![match answer {
        Answer::Recover => format!("recovered {} document(s)", done.recovered.len()),
        Answer::Discard => format!("discarded {} record(s)", done.discarded.len()),
        Answer::Later => "the question is closed; every record is kept".to_owned(),
    }];
    notes.extend(done.problems);
    Ok(notes)
}
