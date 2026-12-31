// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running a change and reporting what it did.

use super::*;

/// `set_toolbar_layout`: one change of the toolbar layout, then the layout.
pub(super) fn set_toolbar_layout(s: &mut Workspace, args: &Args) -> Result<String, String> {
    use kangal_core::toolbar_layout::{Dock, FLOATING_AT};
    let wb = crate::state::workbench_key(s.cx.workbench);
    let dock = match opt_string(args, "dock")? {
        Some(key) => Some(Dock::from_key(key).ok_or_else(|| {
            format!("unknown dock '{key}': ribbon, bottom, left, right or floating")
        })?),
        None => None,
    };
    let toolbar = opt_string(args, "toolbar")?;
    let shown = match args.get("shown") {
        None | Some(Value::Null) => None,
        Some(_) => Some(flag(args, "shown")?),
    };
    if flag(args, "reset")? {
        s.reset_toolbar_layout();
    } else if let (Some(name), Some(dock)) = (toolbar, dock) {
        let index = match args.get("index") {
            None | Some(Value::Null) => usize::MAX,
            Some(_) => integer(args, "index")? as usize,
        };
        let at = [
            opt_number(args, "x", f64::from(FLOATING_AT[0]))?.round() as i32,
            opt_number(args, "y", f64::from(FLOATING_AT[1]))?.round() as i32,
        ];
        if !s.move_toolbar(name, dock, index, at) {
            return Err(format!(
                "'{name}' is not a toolbar of the {wb} workbench; get_state toolbars lists them"
            ));
        }
    } else if let (Some(name), Some(shown)) = (toolbar, shown) {
        if !s.set_toolbar_shown(name, shown) {
            return Err(format!(
                "'{name}' was not changed: it is not a toolbar of the {wb} workbench, or it cannot \
                 be hidden (it leaves a mode)"
            ));
        }
    } else if let (Some(dock), Some(shown)) = (dock, shown) {
        if !s.set_dock_shown(dock, shown) {
            return Err(format!("the {} cannot be hidden", dock.key()));
        }
    } else {
        return Err(
            "give toolbar and dock (move), toolbar and shown, dock and shown, or reset".into(),
        );
    }
    Ok(crate::state::toolbars_json(s).to_string())
}

// ---- calls -----------------------------------------------------------------------

/// Runs a selection or field-change tool like [`mutate`], and gives the
/// dialog in its short form unless `verbose` is true: what changed, the
/// note, whether OK can make the feature, which boxes are active and empty
/// (docs/design/mcp.md §4, "Short replies").
pub(super) fn short(
    h: &mut Handler,
    s: &mut Workspace,
    args: &Args,
    f: impl FnOnce(&mut Handler, &mut Workspace) -> Result<Vec<String>, String>,
) -> Reply {
    let verbose = match flag(args, "verbose") {
        Ok(v) => v,
        Err(e) => return Reply::error(e),
    };
    let before = (!verbose).then(|| state::dialog_json(s));
    let mut reply = mutate(h, s, f);
    let Some(before) = before else {
        return reply;
    };
    if let Ok(mut v) = serde_json::from_str::<Value>(&reply.text) {
        if let Some(dialog) = state::short_dialog(&before, &v["dialog"]) {
            v["dialog"] = dialog;
            reply.text = v.to_string();
        }
    }
    reply
}

/// What a name given to a selection box stands for.
enum Named {
    Item(FeatureId, Option<SubRef>),
    /// A plane, axis or point of a part in a product.
    Element(kangal_core::asm_constraint::ElementRef),
}

/// `set_field` of selection box `key` with what fills it (`raw`): a feature
/// name or a face, edge or vertex name, or a list of them. The box ends up
/// holding exactly these (audit T16-d, T16-l, T22-b: a click on an object the
/// box holds takes it out, so an item the box was prefilled with used to be
/// toggled off and a pattern silently became a whole-body pattern): it is
/// emptied first, then each is clicked into it as the user does. With
/// `additive` the box keeps what it holds and the names are added; one it
/// holds already stays in.
pub(super) fn fill_box(
    s: &mut Workspace,
    key: &str,
    raw: Option<&Value>,
    additive: bool,
) -> Result<Vec<String>, String> {
    let names: Vec<&str> = match raw {
        Some(Value::String(text)) => vec![text.as_str()],
        Some(Value::Array(list)) => list
            .iter()
            .map(Value::as_str)
            .collect::<Option<_>>()
            .ok_or_else(|| format!("'{key}' takes a list of names"))?,
        _ => vec![],
    };
    let takes = || {
        format!(
            "'{key}' is a selection box: it takes \"activate\", \"clear\", an absolute element \
             (\"X Axis\", \"Y Axis\", \"Z Axis\", \"XY Plane\", \"YZ Plane\", \"ZX Plane\"), or the names of \
             what fills it: features (\"Sketch.2\") or faces, edges and vertices; {}",
            crate::names::HOW_NAMES_ARE_WRITTEN
        )
    };
    if names.is_empty() {
        return Err(takes());
    }
    // Resolve every name before anything is clicked.
    let picks = names
        .iter()
        .map(|name| match feature(s, Some(&json!(name))) {
            Ok(f) => Ok(Named::Item(f, None)),
            Err(why) if s.is_drawing() => Err(why),
            Err(_) => match super::tree_rows::element(s, name) {
                Some(element) => Ok(Named::Element(element)),
                None => crate::names::find_sub(s, None, name)
                    .map(|(f, sub)| Named::Item(f, Some(sub)))
                    .map_err(|why| {
                        if why.starts_with(crate::names::SEVERAL) {
                            return why;
                        }
                        format!(
                            "no feature, face, edge or vertex is named '{name}'. {}",
                            takes()
                        )
                    }),
            },
        })
        .collect::<Result<Vec<_>, String>>()?;
    // What the box holds now (`None` when the dialog no longer has it).
    let held = |s: &Session| {
        s.dialog()?.into_iter().find_map(|f| match f.value {
            FieldValue::Slot { filled, .. } if f.key == key => Some(filled),
            _ => None,
        })
    };
    let count = |filled: Option<kangal_core::command::Pick>| match filled {
        None => 0,
        Some(kangal_core::command::Pick::Several(n)) => n,
        Some(_) => 1,
    };
    if !additive {
        s.set_field(
            key,
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
    }
    // Some boxes have an element of their own when they are empty, which the
    // first name takes the place of. All that stays beside the names is told.
    let left = held(s).map_or(0, count);
    // Everything the dialog shows, whichever box is active: a pick that
    // changes none of it was not taken.
    let shown = |s: &Session| -> Vec<Field> {
        let mut rows = s.dialog().unwrap_or_default();
        for row in &mut rows {
            if let FieldValue::Slot { active, .. } = &mut row.value {
                *active = false;
            }
        }
        rows
    };
    let mut notes = Vec::new();
    let mut last: Option<&str> = None;
    for (name, pick) in names.iter().zip(picks) {
        // Active again before each: a dialog may move on to its next box.
        let Some(before) = held(s) else { break };
        s.set_field(
            key,
            FieldValue::Slot {
                filled: before,
                active: true,
            },
        );
        // Before and after it, what the box holds is asked of the command,
        // which in a window has not followed yet (long-operations.md).
        s.catch_up();
        let rows = shown(s);
        let click = |s: &mut Session| {
            match &pick {
                Named::Item(f, Some(sub)) => s.click_sub(*f, *sub, false),
                Named::Item(f, None) => s.click(*f, false),
                Named::Element(element) => {
                    s.pick_element(element);
                }
            }
            s.catch_up();
        };
        click(s);
        // The box refuses it: the summary's error says why, as after a
        // click; the note says which of the names it was.
        if s.error.is_some() {
            notes.push(format!("'{key}' did not take '{name}'"));
            break;
        }
        let Some(after) = held(s) else { break };
        // The click took out what the box held already: put it back.
        if count(after) < count(before) {
            click(s);
            continue;
        }
        if after == before && shown(s) == rows {
            if after.is_some() {
                notes.push(format!(
                    "'{name}' left '{key}' as it was: the box holds it already or does not take it"
                ));
                continue;
            }
            let wants = (s.request().pick)
                .map_or("nothing now", state::filter_name)
                .to_string();
            return Err(format!("'{key}' does not take '{name}'. It takes: {wants}"));
        }
        // One name after another into a box that keeps one.
        if let (Some(gone), 1, 1) = (last, count(before), count(after)) {
            notes.push(format!(
                "'{key}' keeps one element: '{name}' took the place of '{gone}'"
            ));
        }
        last = Some(name);
    }
    let now = held(s).map_or(0, count);
    if s.error.is_none() && !additive && left > 0 && now > names.len() {
        return Err(format!(
            "'{key}' kept {} of what it held before beside the new ones: it cannot be emptied; \
             give a name it holds to take that one out",
            now - names.len()
        ));
    }
    Ok(notes)
}

/// Runs a mutating tool: `f` reports events to the session; afterwards the
/// requests to the front end are answered and the change summary is returned.
/// `f` returns notes for the agent, or a failure message.
pub(crate) fn mutate(
    h: &mut Handler,
    s: &mut Workspace,
    f: impl FnOnce(&mut Handler, &mut Workspace) -> Result<Vec<String>, String>,
) -> Reply {
    let doc_before = s.active_document();
    let name_before = s.cx.doc.state.name.clone();
    let mut before = Snapshot::take(s);
    let given_before = Session::notices_given();
    let axes_before = state::sketch_axes(s);
    let holes_before = state::holes(s);
    let away_before = super::documents::not_loaded_json(s, doc_before);
    let result = f(h, s);
    let service_notes = h.service(s);
    // The answer tells what the call caused, not what was there before it.
    s.catch_up();
    // Another document became active (New, Open, Close): what changed is
    // what it has against a new part, after the line that says so.
    let switched = s.active_document() != doc_before;
    if switched {
        before = Snapshot::new_part_for(s);
    }
    let (notes, failed) = match result {
        Ok(mut notes) => {
            notes.extend(service_notes);
            (notes, None)
        }
        Err(message) => (service_notes, Some(message)),
    };
    let mut summary = state::summary_json(s, &before, &notes);
    if switched {
        let name = |id: Option<DocumentId>, name: &str| match id {
            Some(id) => format!("{name} ({id})"),
            None => "none".to_owned(),
        };
        let line = format!(
            "active document: {} -> {}",
            name(doc_before, &name_before),
            name(s.active_document(), &s.cx.doc.state.name)
        );
        if let Some(changes) = summary["changes"].as_array_mut() {
            changes.insert(0, json!(line));
        }
        summary["document"] = json!(s.active_document());
    }
    if s.fills() {
        summary["computing"] = json!(
            "shown with the geometry that was kept; the rest is being computed in the window, \
             and the next call that reads or changes a document waits for it"
        );
    }
    if switched && s.shows_earlier() {
        summary["earlier_version"] = json!(
            "shown as it was saved: an earlier version of the program computed the geometry, \
             compute_again makes it anew"
        );
    }
    if switched && s.shows_refused() {
        summary["kept_geometry"] = json!(
            "the computed geometry kept with a file is damaged or does not hold together: what \
             lacked was computed"
        );
    }
    let axes = state::sketch_axes(s);
    if !axes.is_null() && axes != axes_before {
        summary["sketch_axes"] = axes;
    }
    let mut holes = state::holes(s);
    holes.retain(|h| !holes_before.contains(h));
    if !holes.is_empty() && !switched {
        summary["holes"] = json!(holes);
    }
    let away = super::documents::not_loaded_json(s, s.active_document());
    if !away.is_null() && (switched || away != away_before) {
        summary["not_loaded"] = away;
    }
    // A remark on what was done is told in the summary and is no failure.
    let newly_refused = s.notice_refuses() && s.notice_given_after(given_before);
    // Also what came of the files: as a note alone it reads as done.
    let failed = failed.or(h.refused.take());
    if let Some(message) = &failed {
        summary["failed"] = json!(message);
    }
    crate::names::add_named_faces(s, &mut summary);
    let text = summary.to_string();
    if failed.is_some() || newly_refused {
        Reply::error(text)
    } else {
        Reply::ok(text)
    }
}
