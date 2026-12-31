// SPDX-License-Identifier: AGPL-3.0-or-later
//! The MCP tools: their definitions (name, description, JSON Schema of the
//! arguments) and how each one turns into `Session` events.
//!
//! Every tool is a thin translation: arguments in, one or more `Session`
//! events, state out. No modelling happens here.

use crate::state::{self, point_of, Snapshot};
use crate::Handler;
use kangal_core::command::{Field, FieldValue, SelItem};
use kangal_core::constrain::Drag;
use kangal_core::doc::FeatureId;
use kangal_core::export::Format;
use kangal_core::i18n::{tr, Lang};
use kangal_core::naming::SubRef;
use kangal_core::session::{Answer, Session};
use kangal_core::sketch::{ConstraintId, ElementId, Part, Ref};
use kangal_core::units::UnitSystem;
use kangal_core::workspace::put_away::Closed;
use kangal_core::workspace::{CloseRefusal, DocumentId, DocumentKind, Workspace};
use kangal_core::DVec2;
use serde_json::{json, Map, Value};

mod arguments;
mod arguments_analysis;
mod arguments_drawing;
mod block_library;
mod calls_dialog;
mod calls_drawing;
mod calls_files;
mod calls_reading;
mod calls_selection;
mod calls_sketcher;
mod command_list;
mod defs_dialog;
mod defs_parameters;
mod defs_shell;
mod defs_view;
mod documents;
mod exports;
mod graphs;
mod ignored;
mod interface;
mod list_row;
mod macros;
mod messages;
mod pictures;
mod plugins;
mod problem_report;
mod program_window;
mod ready_graphs;
mod replies;
mod run_macro;
mod running_work;
mod schema;
mod set_values;
mod sets;
mod settings;
mod shortcut_files;
mod stop_calls;
mod study_map;
mod taken;
mod tree_rows;
mod variants;
use crate::state::refused_text;
use arguments::{
    active_sketch, checked_sub, constraint, element, element_part, feature, flag, id32, id_text,
    integer, number, opt_number, opt_string, parameter, point2_arg, point_at, selection_item,
    string, sub_ref, xy_arg, Args,
};
pub(crate) use arguments::{flag as flag_argument, opt_string as text_argument};
use calls_dialog::dialog_calls;
use calls_files::file_calls;
use calls_reading::reading_calls;
use calls_selection::selection_calls;
use calls_sketcher::sketcher_calls;
use defs_dialog::dialog_definitions;
use defs_parameters::parameter_definitions;
use defs_shell::shell_definitions;
use defs_view::view_definitions;
use documents::{
    answer_recovery, components_json, constraints_json, document_arg, documents_json,
    list_recovery, NO_KEEPER,
};
use interface::{interface_calls, interface_definitions};
pub(crate) use replies::mutate;
use replies::{fill_box, set_toolbar_layout, short};
pub(crate) use running_work::RUNNING_WORK;
use schema::{
    additive_prop, at_prop, check_arguments, feature_prop, none, path_prop, point2_prop, schema,
    tolerance_prop, tool, xy, WITHOUT_DOCUMENT, WORKSPACE_TOOLS,
};
pub use schema::{definitions, screenshot_definition};
pub(crate) use schema::{overwrite_prop, wrong_arguments};
pub(crate) use sets::{direct, list_for, meant};
pub use sets::{listed, sets_named, ToolSet, FIRST, SETS};
pub(crate) use stop_calls::{means_all, stopping, STOP_CALLS};

/// The snapping distance used when a tool is given no `tolerance` (mm).
pub const DEFAULT_TOLERANCE: f64 = 0.01;

/// The outcome of a tool call: its text, and whether it is a tool-level error.
pub struct Reply {
    pub text: String,
    /// A PNG to answer instead of the text.
    pub png: Option<Vec<u8>>,
    pub is_error: bool,
}

impl Reply {
    pub(crate) fn ok(text: String) -> Reply {
        Reply {
            text,
            png: None,
            is_error: false,
        }
    }

    pub(crate) fn picture(png: Vec<u8>) -> Reply {
        Reply {
            text: String::new(),
            png: Some(png),
            is_error: false,
        }
    }

    pub(crate) fn error(text: String) -> Reply {
        Reply {
            text,
            png: None,
            is_error: true,
        }
    }
}

fn tool_definitions() -> Vec<Value> {
    [
        sets::definitions_of_sets(),
        view_definitions(),
        shell_definitions(),
        interface_definitions(),
        vec![
            macros::definition(),
            plugins::definition(),
            problem_report::definition(),
            variants::definition(),
        ],
        program_window::definitions(),
        ready_graphs::definitions(),
        parameter_definitions(),
        dialog_definitions(),
        settings::setting_definitions(),
        shortcut_files::definitions(),
        graphs::definitions(),
        pictures::definitions(),
        study_map::definitions(),
        stop_calls::definitions(),
        running_work::definitions(),
        messages::definitions(),
    ]
    .concat()
}

/// Calls tool `name`. `None` when there is no such tool. A `document`
/// argument runs the call against that document and gives the active one
/// back afterwards.
pub fn call(h: &mut Handler, ws: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    // One path for argument errors (T14-q): a missing required argument or
    // an unknown one is a tool error before the tool does anything.
    if let Err(e) = check_arguments(name, args) {
        return Some(Reply::error(e));
    }
    // It holds for this call only.
    match flag(args, crate::replacing::OVERWRITE) {
        Ok(said) => h.overwrite = said,
        Err(e) => return Some(Reply::error(e)),
    }
    if sets::TOOLS.contains(&name) {
        return Some(sets::call(h, ws, name, args));
    }
    let target = args.get("document").filter(|v| !v.is_null());
    let vault = crate::vault_tools::is_tool(name);
    // The vault tools say themselves what is missing when nothing is open.
    if vault && target.is_none() {
        return crate::vault_tools::call(h, ws, name, args);
    }
    if shortcut_files::TOOLS.contains(&name) {
        return Some(shortcut_files::call(ws, name, args));
    }
    if settings::TOOLS.contains(&name) {
        return settings::setting_calls(ws, name, args);
    }
    if program_window::TOOLS.contains(&name) {
        return Some(program_window::call(h, ws, name, args));
    }
    if name == plugins::TOOL {
        return Some(plugins::call(ws, args));
    }
    if name == variants::TOOL {
        return Some(variants::call(h, ws, args));
    }
    match name {
        STOP_CALLS => return Some(stop_calls::call()),
        RUNNING_WORK => return Some(running_work::call(h, ws)),
        messages::MESSAGES => return Some(messages::call(ws, args)),
        "list_documents" => return Some(Reply::ok(documents_json(ws).to_string())),
        "new_document" => {
            return Some(mutate(h, ws, |_, ws| {
                let kind = match opt_string(args, "kind")? {
                    None => DocumentKind::Part,
                    Some(k) => DocumentKind::from_key(k).ok_or_else(|| {
                        format!("unknown kind '{k}' (part, product, drawing, analysis or graph)")
                    })?,
                };
                let units = match opt_string(args, "units")? {
                    None => None,
                    Some(u) => Some(UnitSystem::from_name(u).ok_or_else(|| {
                        format!("unknown units '{u}' ({})", UnitSystem::NAMES.join(", "))
                    })?),
                };
                let id = match kind {
                    DocumentKind::Part => ws.new_document(),
                    DocumentKind::Product => ws.new_product(),
                    DocumentKind::Drawing => ws.new_drawing(),
                    DocumentKind::Analysis => ws.new_analysis(),
                    DocumentKind::Graph => ws.new_design_graph(),
                };
                if let (Some(u), Some(s)) = (units, ws.document_mut(id)) {
                    s.begin_in_units(Some(u));
                }
                Ok(vec![format!("new {} document {id}", kind.key())])
            }))
        }
        "list_recovery" => return Some(list_recovery(h, ws)),
        "answer_recovery" => return Some(mutate(h, ws, |h, ws| answer_recovery(h, ws, args))),
        "recover_document" => {
            return Some(mutate(h, ws, |h, ws| {
                let key = string(args, "key")?;
                let keeper = h.keeper.clone().ok_or(NO_KEEPER)?;
                let restored = keeper.borrow_mut().recover(ws, key)?;
                let name = ws
                    .document(restored.document)
                    .map(|d| d.cx.doc.state.name.clone())
                    .unwrap_or_default();
                let mut notes = vec![format!(
                    "recovered document {} ({name}): {} of {} steps replayed",
                    restored.document, restored.replay.done, restored.replay.total
                )];
                notes.extend(restored.stopped_text(&name, ws.lang));
                Ok(notes)
            }));
        }
        "discard_recovery" => {
            let key = match string(args, "key") {
                Ok(k) => k,
                Err(e) => return Some(Reply::error(e)),
            };
            let Some(keeper) = h.keeper.clone() else {
                return Some(Reply::error(NO_KEEPER.to_owned()));
            };
            let removed = {
                let mut keeper = keeper.borrow_mut();
                keeper.discard(key) || keeper.discard_unreadable(key)
            };
            return Some(if removed {
                Reply::ok(json!({"discarded": key}).to_string())
            } else {
                Reply::error(format!(
                    "no recovery record {key}; list_recovery gives them"
                ))
            });
        }
        "activate_document" => {
            return Some(mutate(h, ws, |_, ws| {
                let id = document_arg(ws, args.get("document").unwrap_or(&Value::Null))?;
                ws.activate_document(id);
                Ok(vec![])
            }))
        }
        "close_document" => {
            return Some(mutate(h, ws, |_, ws| {
                let id = match args.get("document") {
                    None | Some(Value::Null) => {
                        ws.active_document().ok_or("no document is open")?
                    }
                    Some(v) => document_arg(ws, v)?,
                };
                let name = ws.document(id).map(|d| d.cx.doc.state.name.clone());
                let name = name.unwrap_or_default();
                match ws.put_away(id, flag(args, "discard")?) {
                    Ok(Closed::Gone) => Ok(vec![format!("closed document {id} ({name})")]),
                    Ok(Closed::KeptFor(product)) => Ok(vec![format!(
                        "document {id} ({name}) stays loaded for {product}, which shows it, and \
                         closes with it: close the product first to be rid of both"
                    )]),
                    Err(CloseRefusal::Modified) => Err(format!(
                        "document {id} has unsaved changes: save it (save_file with document {id}) \
                         or close it with discard: true"
                    )),
                    Err(CloseRefusal::Unknown) => Err(format!("no open document {id}")),
                }
            }))
        }
        _ => {}
    }
    if let Some(target) = target {
        if WORKSPACE_TOOLS.contains(&name) {
            return Some(Reply::error(format!(
                "{name} does not address a document: it takes no 'document' argument"
            )));
        }
        let id = match document_arg(ws, target) {
            Ok(id) => id,
            Err(e) => return Some(Reply::error(e)),
        };
        return ws
            .with_document(id, |ws| {
                if vault {
                    crate::vault_tools::call(h, ws, name, args)
                } else {
                    call_on(h, ws, name, args)
                }
            })
            .flatten();
    }
    if !ws.has_document() && !WORKSPACE_TOOLS.contains(&name) && !WITHOUT_DOCUMENT.contains(&name) {
        return Some(Reply::error(format!(
            "no document is open: {name} needs one (new_document, open_file or load_document_text)"
        )));
    }
    let mut reply = call_on(h, ws, name, args)?;
    if name == "get_state" && !reply.is_error {
        // The open documents, and which one this state is of.
        if let Ok(mut v) = serde_json::from_str::<Value>(&reply.text) {
            v["documents"] = documents_json(ws)["documents"].clone();
            v["document"]["document_id"] = json!(ws.active_document());
            // Components whose documents were not found.
            let away = documents::not_loaded_json(ws, ws.active_document());
            if !away.is_null() {
                v["not_loaded"] = away;
            }
            // The question at start lies over the model until it is answered
            // (answer_recovery).
            v["recovery_question"] = json!(h
                .keeper
                .as_ref()
                .is_some_and(|k| k.borrow().question().is_some()));
            v["graph_canvas"] = program_window::canvas_json(ws);
            // Only the person closes that one: no tool says it was read.
            v["first_word_on_notices"] =
                json!(ws.interface().program_window().is_some() && ws.has_to_tell_of_notices());
            reply.text = v.to_string();
        }
    }
    Some(reply)
}

fn call_on(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    if pictures::TOOLS.contains(&name) {
        return Some(pictures::call(h, s, name, args));
    }
    if graphs::TOOLS.contains(&name) {
        return graphs::call(h, s, name, args);
    }
    if study_map::TOOLS.contains(&name) {
        return study_map::call(h, s, name, args);
    }
    if name == macros::TOOL {
        return Some(macros::call(s, args));
    }
    if name == problem_report::TOOL {
        return Some(problem_report::call(h, s, args));
    }
    if ready_graphs::TOOLS.contains(&name) {
        return Some(ready_graphs::call(h, s, name, args));
    }
    let reply = reading_calls(h, s, name, args)
        .or_else(|| interface_calls(s, name, args))
        .or_else(|| selection_calls(h, s, name, args))
        .or_else(|| sketcher_calls(h, s, name, args))
        .or_else(|| dialog_calls(h, s, name, args))
        .or_else(|| file_calls(h, s, name, args))?;
    // The numbers of the last change of a solid, for get_state (a call
    // answered still_running gives them there).
    if reply.text.contains("\"volumes\"") {
        if let (Ok(v), Some(doc)) = (
            serde_json::from_str::<Value>(&reply.text),
            s.active_document(),
        ) {
            if let Some(volumes) = v.get("volumes").filter(|v| v.is_array()) {
                h.last_volumes
                    .insert(doc, json!({"tool": name, "volumes": volumes}));
            }
        }
    }
    Some(reply)
}
