// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool list: schema helpers, the lists of tool kinds, argument names
//! and the definitions of the document tools.

use super::*;

// ---- definitions -----------------------------------------------------------------

pub(super) fn schema(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required})
}

pub(super) fn feature_prop(what: &str) -> Value {
    json!({
        "type": ["string", "integer"],
        "description": format!("{what}: its name as in the tree (e.g. \"xy plane\", \"Sketch.1\", \"Pad.1\") or its numeric id")
    })
}

pub(super) fn additive_prop() -> Value {
    json!({"type": "boolean", "description": "Ctrl+click: add to / remove from the selection instead of replacing it (default false)"})
}

pub(super) fn path_prop() -> Value {
    json!({"type": "string", "description": "Only where this writes a file (a save button, a report): where to (relative to the server's working directory); without it the file comes back as base64 in the notes"})
}

/// Of every tool that writes to a path (`replacing.rs`).
pub(crate) fn overwrite_prop() -> Value {
    json!({"type": "boolean", "description": "Write over another file at 'path' (default false)"})
}

pub(super) fn at_prop() -> Value {
    json!({"type": ["array", "object"], "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Optional: the model point [x, y, z] (mm) where the click lands on the object, as the cursor ray meets it ({x, y, z} is accepted too)"})
}

/// A point of the sketch plane in the canonical shape of every tool (audit
/// F-09): `[x, y]` in mm, as get_state and list_subs write points.
pub(super) fn point2_prop(what: &str) -> Value {
    json!({"type": ["array", "object"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": format!("{what}: [x, y] mm in the sketch plane's frame ({{x, y}} is accepted too)")})
}

pub(super) fn tolerance_prop() -> Value {
    json!({"type": "number", "description": format!("Snapping distance in mm: the point snaps to the nearest sketch point (line end, circle centre, the origin) within it, else onto a line, circle or arc, else to a corner or edge of the solid (default {DEFAULT_TOLERANCE})")})
}

pub(super) fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": one_line(description),
        "inputSchema": input_schema,
        "outputSchema": crate::output::output_schema(name),
    })
}

/// The tools that do not address a document: they take no `document`
/// argument (docs/design/workspace.md).
pub(super) const WORKSPACE_TOOLS: &[&str] = &[
    "abilities",
    "tool_sets",
    super::sets::CALL_TOOL,
    crate::answers::READ_MORE,
    super::STOP_CALLS,
    super::RUNNING_WORK,
    super::messages::MESSAGES,
    "list_documents",
    "activate_document",
    "close_document",
    "list_recovery",
    "answer_recovery",
    "recover_document",
    "discard_recovery",
    "new_document",
    "open_file",
    "load_document_text",
    "get_format_spec",
    "get_tool_help",
    "set_language",
    "get_shortcuts",
    "set_shortcut",
    "clear_shortcut",
    "reset_shortcuts",
    "export_shortcuts",
    "import_shortcuts",
    "set_ribbon_pin",
    "get_settings",
    "set_setting",
    "export_settings",
    "import_settings",
    "set_ribbon_visibility",
    "set_toolbar_layout",
    "interface_settings",
    "customize_layout",
    "program_window",
    "recent_files",
    "plugins",
    super::variants::TOOL,
    crate::SCREENSHOT_TOOL,
    "vault_attach",
    "vault_status",
    "vault_search",
    "vault_open",
    "vault_baselines",
    "vault_open_baseline",
    "vault_changes",
    "vault_request_change",
    "vault_move_change",
    "vault_verify",
];

/// The tools that also work with no document open (the Options and
/// Keyboard Shortcuts dialogs, the save question, the preferences, the user's
/// own macros) and the
/// vault tools that may name their item (without `item`, or without a
/// document where one is needed, they say what is missing).
pub(super) const WITHOUT_DOCUMENT: &[&str] = &[
    "get_state",
    "switch_workbench",
    "list_commands",
    "run_command",
    "set_field",
    "ok",
    "cancel",
    "preview",
    "answer",
    "dismiss_notice",
    "macros",
    "problem_report",
    "vault_check_out",
    "vault_history",
    "vault_diff",
    "vault_where_used",
    "vault_impact",
    "vault_promote",
    "vault_demote",
    "vault_revise",
    "vault_paper",
    "vault_make_baseline",
];

/// The selection and field-change tools: their reply gives the dialog in
/// its short form unless `verbose` (docs/design/mcp.md §4, "Short replies").
const SHORT_TOOLS: &[&str] = &[
    "click_feature",
    "click_sub",
    "click_element",
    "click_frame",
    "click_handle",
    "drag_handle",
    "move_grip",
    "click_point",
    "set_field",
    "select_trapped",
];

fn document_prop() -> Value {
    json!({
        "type": ["integer", "string"],
        "description": "Open document to act on, by id or name (default: the active one)"
    })
}

/// The argument names a tool takes and those it requires.
type Arguments = (Vec<String>, Vec<String>);

/// The argument names a tool takes and those it requires, from its
/// definition (`None` for an unknown tool or one only a host lists).
fn arguments_of(name: &str) -> Option<&'static Arguments> {
    static TABLE: std::sync::OnceLock<Vec<(String, Arguments)>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        definitions()
            .into_iter()
            .chain(std::iter::once(screenshot_definition()))
            .map(|t| {
                let schema = &t["inputSchema"];
                let names = schema["properties"]
                    .as_object()
                    .map(|p| p.keys().cloned().collect())
                    .unwrap_or_default();
                let required = schema["required"]
                    .as_array()
                    .map(|r| {
                        r.iter()
                            .filter_map(|k| k.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                (
                    t["name"].as_str().unwrap_or_default().to_owned(),
                    (names, required),
                )
            })
            .collect()
    });
    table.iter().find(|t| t.0 == name).map(|t| &t.1)
}

/// Are the arguments those the tool's schema names, with every required
/// one given? The error names what is wrong and lists what the tool takes.
pub(super) fn check_arguments(name: &str, args: &Args) -> Result<(), String> {
    let Some((names, required)) = arguments_of(name) else {
        return Ok(());
    };
    let takes = || {
        if names.is_empty() {
            format!("{name} takes no arguments")
        } else {
            format!("{name} takes: {}", names.join(", "))
        }
    };
    let mut wrong: Vec<String> = args
        .keys()
        .filter(|k| !names.contains(k))
        .map(|k| format!("unknown argument '{k}'"))
        .collect();
    wrong.extend(
        required
            .iter()
            .filter(|k| !args.contains_key(k.as_str()))
            .map(|k| format!("missing argument '{k}'")),
    );
    if wrong.is_empty() {
        return Ok(());
    }
    wrong.push(takes());
    Err(wrong.join("; "))
}

/// [`check_arguments`] of the whole message of a call.
pub(crate) fn wrong_arguments(name: &str, message: &Value) -> Result<(), String> {
    match &message["params"]["arguments"] {
        Value::Null => Ok(()),
        Value::Object(args) => check_arguments(name, args),
        _ => Err("tool arguments must be an object".to_owned()),
    }
}

/// `text` with single spaces: a line break in the source is none in the list.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every tool: the document tools, and every other tool with
/// the optional `document` argument when it addresses a document.
pub fn definitions() -> Vec<Value> {
    let mut list = document_definitions();
    for mut t in tool_definitions()
        .into_iter()
        .chain(crate::vault_tools::definitions())
        .chain(crate::vault_stage_tools::definitions())
    {
        let name = t["name"].as_str().unwrap_or_default().to_owned();
        if !WORKSPACE_TOOLS.contains(&name.as_str()) {
            t["inputSchema"]["properties"]["document"] = document_prop();
        }
        if SHORT_TOOLS.contains(&name.as_str()) {
            t["inputSchema"]["properties"]["verbose"] = json!({
                "type": "boolean",
                "description": "Give the whole dialog, not only what changed (default false)"
            });
        }
        list.push(t);
    }
    list
}

fn document_definitions() -> Vec<Value> {
    let id = json!({"type": ["integer", "string"], "description": "The document: its id (list_documents) or its name"});
    vec![
        tool(
            "list_documents",
            "The open documents in the order they were opened: id (stable while the program runs, never \
             given out twice), name, location (the file, or null), kind (part, product, drawing, analysis or graph), modified, active. \
             Every other tool acts on the active document unless its 'document' argument names another one.",
            schema(json!({}), &[]),
        ),
        tool(
            "new_document",
            "File > New: a new part (Part2, Part3, ...), or with kind 'product' File > New Product: a new \
             product (Product1, ...) in Assembly Design, becomes the active document; the documents open \
             before stay open. Returns the change summary with the new document's id. In a product, \
             run_command asm_new_part / asm_new_product / asm_new_component add components, \
             insert_components inserts saved files, list_components lists them. A 'graph' is a design graph of \
             the analyses at hand (graph_read, graph_edit).",
            schema(
                json!({"kind": {"type": "string", "enum": ["part", "product", "drawing", "analysis", "graph"], "description": "What to make (default part)"},
                    "units": {"type": "string", "enum": UnitSystem::NAMES, "description": "The unit system the document keeps in its file; absent: as the user's settings say. Changes what is shown, never the numbers of these tools (mm, degrees). Later: run_command document_units"}}),
                &[],
            ),
        ),
        tool(
            "activate_document",
            "Makes an open document the active one (Window menu): the window shows it and tools act \
             on it. It keeps its own view, workbench, selection, running command and undo history.",
            schema(json!({"document": id}), &["document"]),
        ),
        tool(
            "close_document",
            "Closes an open document (the active one when 'document' is not given). A document with \
             unsaved changes is refused unless 'discard' is true (save it first with save_file and \
             'document'). A part that an open product shows stays loaded for it, and the answer \
             says so: close the product first. Closing the last one leaves no document: only new_document, open_file, \
             load_document_text and the preferences work then.",
            schema(
                json!({
                    "document": id,
                    "discard": {"type": "boolean", "description": "Close even with unsaved changes, losing them (default false)"},
                }),
                &[],
            ),
        ),
        tool(
            "list_recovery",
            "The recovery records of an earlier run that ended unexpectedly (docs/design/recovery.md): for \
             each document that had unsaved changes, key, document id, name, location (the file it came \
             from, or null), steps (recorded after the stored version), last_change (UTC time, or null), \
             new_part (never saved) and damaged (the end of the record was cut and is ignored). The \
             records of the documents open now are not listed. contents names the commands used most. \
             'question' is true while the window asks what to do with them (answer_recovery). 'enabled' \
             is the option 'Write recovery data'.",
            schema(json!({}), &[]),
        ),
        tool(
            "answer_recovery",
            "Answers the question the window asks at start, 'The last session ended unexpectedly', which \
             lies over the model until then (get_state: recovery_question). later closes it and keeps every \
             record for the next start: the answer to give when the user said nothing about them. recover \
             opens the documents of 'keys', or of the checked rows (all at first). discard deletes the \
             records of 'keys' for good; it is the user's work, so only when they ask for it.",
            schema(
                json!({
                    "answer": {"type": "string", "enum": ["later", "recover", "discard"], "description": "The button"},
                    "keys": {"type": "array", "items": {"type": "string"}, "description": "The records (list_recovery); needed for discard"},
                }),
                &["answer"],
            ),
        ),
        tool(
            "recover_document",
            "Opens a document from a recovery record as another document (the active one): the stored \
             version is loaded and the recorded steps are replayed. It is a modified document with its \
             original location, so save_file writes over the original (or give a path); nothing is \
             written until then. Its undo history starts at the recovered state. If a step fails the \
             notes say which and the document keeps what was rebuilt before it.",
            schema(
                json!({"key": {"type": "string", "description": "The record (list_recovery)"}}),
                &["key"],
            ),
        ),
        tool(
            "discard_recovery",
            "Deletes a recovery record without recovering it.",
            schema(
                json!({"key": {"type": "string", "description": "The record (list_recovery)"}}),
                &["key"],
            ),
        ),
    ]
}

pub(super) fn none() -> Value {
    schema(json!({}), &[])
}

pub(super) fn xy(what: &str) -> Value {
    json!({
        "at": point2_prop(what),
        "x": {"type": "number", "description": format!("{what} x, mm, in the sketch plane's frame (instead of 'at')")},
        "y": {"type": "number", "description": format!("{what} y, mm, in the sketch plane's frame (instead of 'at')")},
        "tolerance": tolerance_prop(),
    })
}

/// The `tools/list` entry of the screenshot tool, listed only by a host that
/// can take one (`Handler::screenshots`).
pub fn screenshot_definition() -> Value {
    tool(
        crate::SCREENSHOT_TOOL,
        "A PNG picture of the application window exactly as the user sees it: ribbon, tree, dialogs, status          bar and the shaded 3D view. Only when connected to the running application (not headless; there use          render_shaded). The picture is taken on the next frame, so it shows the result of the previous tool calls.",
        schema(
            json!({"scale": {"type": "number", "description": "The part of the window's size, 0.1 to 1 (default 1): half the size is a quarter of the picture to read"}}),
            &[],
        ),
    )
}
