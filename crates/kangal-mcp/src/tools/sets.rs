// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tools in sets, so that the first list is short enough for every
//! client: a first set that draws, computes and looks, and others that are
//! turned on. `abilities` opens the map, `tool_sets` turns sets on,
//! `call_tool` reaches a tool whose name the client was not given.

use super::*;
use crate::answers::READ_MORE;
use crate::map;

pub(super) const TOOLS: &[&str] = &["abilities", "tool_sets", CALL_TOOL, READ_MORE];
/// Runs another tool: taken apart by [`direct`] before anything else looks
/// at the call, so what holds for the tool holds for it.
pub(super) const CALL_TOOL: &str = "call_tool";

/// The first list, in this order.
pub const FIRST: &[&str] = &[
    "abilities",
    "tool_sets",
    CALL_TOOL,
    "get_state",
    READ_MORE,
    "list_commands",
    "run_command",
    "get_tool_help",
    "click_feature",
    "click_sub",
    "click_empty",
    "activate",
    "find_subs",
    "set_field",
    "ok",
    "cancel",
    "sketch_point",
    "click_element",
    "edit_constraint",
    "new_document",
    "open_file",
    "save_file",
    "export_file",
    "insert_components",
    "list_documents",
    "activate_document",
    "close_document",
    "render_shaded",
    "answer",
    "answer_recovery",
    "dismiss_notice",
    STOP_CALLS,
    RUNNING_WORK,
];

/// Tools that belong together: key, what they are for, their names.
pub struct ToolSet {
    pub key: &'static str,
    pub what: &'static str,
    pub tools: &'static [&'static str],
}

pub static SETS: [ToolSet; 11] = [
    ToolSet {
        key: "sketch",
        what: "points, drags and snaps while a sketch is open",
        tools: &[
            "sketch_double_click",
            "sketch_hover",
            "sketch_drag",
            "set_value_field",
            "click_constraint",
            "click_point",
            "click_frame",
            "edit_point",
            "drag",
            "drag_label",
        ],
    },
    ToolSet {
        key: "select",
        what: "handles, lists of faces, selection by area, line pictures, preview, repair",
        tools: &[
            "list_subs",
            "select_trapped",
            "drag_area",
            "click_handle",
            "drag_handle",
            "move_grip",
            "pick_point",
            "render",
            "preview",
            "parents_children",
            "update_diagnosis",
        ],
    },
    ToolSet {
        key: "parameters",
        what: "named numbers and formulas",
        tools: &[
            "list_parameters",
            "add_parameter",
            "set_parameter",
            "set_formula",
            "rename_parameter",
            "delete_parameter",
            "try_variants",
        ],
    },
    ToolSet {
        key: "assembly",
        what: "components and constraints of a product",
        tools: &["list_components", "list_constraints", "replace_component"],
    },
    ToolSet {
        key: "analysis",
        what: "the map of studies: add, connect, compute",
        tools: study_map::TOOLS,
    },
    ToolSet {
        key: "graphs",
        what: "blocks of Artisan and of the design loop",
        tools: &[
            "artisan_create",
            "artisan_edit",
            "artisan_read",
            "graph_edit",
            "graph_read",
            "ready_graphs",
            "catalogue_file",
        ],
    },
    ToolSet {
        key: "files",
        what: "import, documents as text, the format, recovery",
        tools: &[
            "import_file",
            "get_document_text",
            "load_document_text",
            "get_format_spec",
            "recent_files",
            "list_recovery",
            "recover_document",
            "discard_recovery",
        ],
    },
    ToolSet {
        key: "vault",
        what: "versions, check out and in, release, baselines",
        tools: &[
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
            "vault_baselines",
            "vault_make_baseline",
            "vault_open_baseline",
            "vault_changes",
            "vault_request_change",
            "vault_move_change",
            "vault_verify",
        ],
    },
    ToolSet {
        key: "window",
        what: "workbench, ribbon, toolbars, size of the window, shortcuts",
        tools: &[
            "switch_workbench",
            "program_window",
            "set_ribbon_pin",
            "set_ribbon_visibility",
            "set_toolbar_layout",
            "interface_settings",
            "customize_layout",
            "get_shortcuts",
            "set_shortcut",
            "clear_shortcut",
            "reset_shortcuts",
            "export_shortcuts",
            "import_shortcuts",
        ],
    },
    ToolSet {
        key: "settings",
        what: "the options of the program and its language",
        tools: &[
            "get_settings",
            "set_setting",
            "export_settings",
            "import_settings",
            "set_language",
        ],
    },
    ToolSet {
        key: "macros",
        what: "macros, the journal, plugins, reports of a problem, the messages of this run",
        tools: &[
            "run_macro",
            macros::TOOL,
            "get_journal",
            "run_journal",
            plugins::TOOL,
            problem_report::TOOL,
            messages::MESSAGES,
            "save_bug_report",
        ],
    },
];

/// The sets `text` names, with commas between them; `all` is every one.
pub fn sets_named(text: &str) -> Result<Vec<&'static str>, String> {
    let keys = || SETS.iter().map(|s| s.key);
    if text.trim() == "all" {
        return Ok(keys().collect());
    }
    let names = text.split(',').map(str::trim).filter(|n| !n.is_empty());
    let known = names.map(|n| {
        let all: Vec<&str> = keys().collect();
        let why = || format!("no tool set '{n}': all, {}", all.join(", "));
        keys().find(|k| *k == n).ok_or_else(why)
    });
    known.collect()
}

/// What `tools/list` tells a client with these sets on. The output schemas
/// are most of the text of a tool and no client needs them to call it, so
/// they are left out unless `schemas`.
pub fn listed(on: &[&'static str], schemas: bool) -> Vec<Value> {
    let mut all = definitions();
    let sets = SETS.iter().filter(|s| on.contains(&s.key));
    let names = FIRST.iter().chain(sets.flat_map(|s| s.tools));
    let mut out = Vec::new();
    for name in names {
        if let Some(at) = all.iter().position(|t| t["name"] == **name) {
            out.push(all.swap_remove(at));
        }
    }
    if !schemas {
        out.iter_mut().for_each(without_output);
    }
    out
}

/// The answer to `tools/list` of a client that has the sets `on`.
pub(crate) fn list_for(on: &[&'static str], schemas: bool, screenshots: bool) -> Value {
    let mut list = listed(on, schemas);
    if screenshots {
        let mut own = screenshot_definition();
        if !schemas {
            without_output(&mut own);
        }
        list.push(own);
    }
    json!({"tools": list})
}

fn without_output(tool: &mut Value) {
    if let Some(tool) = tool.as_object_mut() {
        tool.remove("outputSchema");
    }
}

pub(super) fn definitions_of_sets() -> Vec<Value> {
    let text = |what: &str| json!({"type": "string", "description": what});
    let keys: Vec<&str> = SETS.iter().map(|s| s.key).collect();
    let sets: Vec<String> = SETS
        .iter()
        .map(|s| format!("{}: {}", s.key, s.what))
        .collect();
    vec![
        tool(
            "abilities",
            &format!(
                "START HERE. The map of what the program can do: without arguments every aim and what \
                 is possible now; with 'at' one page (an aim, a command with its dialog keys, \
                 recipe/..., guide/...); with 'aim' what fits your words. Aims: {}.",
                map::titles()
            ),
            schema(
                json!({
                    "at": text("A page: strength, strength/loads, pad, recipe/sketch-and-pad, guide/sketcher"),
                    "aim": text("What you want in words: \"will this bracket hold 500 N\""),
                }),
                &[],
            ),
        ),
        tool(
            "tool_sets",
            &format!(
                "Turns on more tools and answers with their definitions; without 'on' it lists the \
                 sets. If your client does not show the new tools, use call_tool. Sets: {}.",
                sets.join("; ")
            ),
            schema(
                json!({"on": text(&format!("Sets with commas between them, or all: {}", keys.join(", ")))}),
                &[],
            ),
        ),
        tool(
            CALL_TOOL,
            "Runs the tool named in 'tool' with 'arguments', exactly as calling that tool itself: what \
             it changes, refuses or leaves to the person is the same. For tools of a set your client \
             does not list (tool_sets gives their arguments).",
            schema(
                json!({
                    "tool": text("The name of the tool that is run"),
                    "arguments": {"type": "object", "description": "Its arguments"},
                }),
                &["tool"],
            ),
        ),
        tool(
            READ_MORE,
            "Reads on in an answer that was cut: a long answer keeps the first rows of its lists and \
             'left_out' names the places with how many there are. Give its 'answer', and 'at' and 'from' \
             of a place. The last 16 are kept as they were told, whatever changed since.",
            schema(
                json!({
                    "answer": text("left_out.answer, e.g. a3"),
                    "at": text("The place, e.g. /tree or /solids/0/faces (default: the whole answer)"),
                    "from": {"type": "integer", "description": "The first row, entry or character (default 0)"},
                    "characters": {"type": "integer", "description": "At most this many at once, for a script that takes more"},
                }),
                &["answer"],
            ),
        ),
    ]
}

/// `abilities` and `tool_sets`; a `call_tool` that comes here names no tool
/// it can run.
pub(super) fn call(h: &mut Handler, ws: &Workspace, name: &str, args: &Args) -> Reply {
    let answer = match name {
        "abilities" => abilities(h, ws, args),
        "tool_sets" => turn_on(h, args),
        READ_MORE => read_more(h, args),
        _ => Err(format!("{CALL_TOOL} runs another tool: name it in 'tool'")),
    };
    answer.map_or_else(Reply::error, Reply::ok)
}

fn abilities(h: &mut Handler, ws: &Workspace, args: &Args) -> Result<String, String> {
    h.clients.current().knows_map = true;
    let (at, aim) = (opt_string(args, "at")?, opt_string(args, "aim")?);
    match (at, aim) {
        (Some(at), _) => {
            let page = map::page(ws, at);
            // Not a page: what is meant may be found by its words.
            Ok(page.unwrap_or_else(|| {
                let words = at.replace(['/', '_', '-'], " ");
                format!("There is no page '{at}'.\n\n{}", map::of_words(ws, &words))
            }))
        }
        (None, Some(aim)) => Ok(map::of_words(ws, aim)),
        (None, None) => Ok(map::page(ws, "").unwrap_or_default()),
    }
}

fn read_more(h: &Handler, args: &Args) -> Result<String, String> {
    let whole = |key: &str| match args.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => match v.as_u64() {
            Some(n) => Ok(Some(n as usize)),
            None => Err(format!("'{key}' is a whole number, not {v}")),
        },
    };
    let (id, at) = (string(args, "answer")?, opt_string(args, "at")?);
    let (from, characters) = (whole("from")?.unwrap_or(0), whole("characters")?);
    let client = h.clients.name();
    h.answers
        .read(client, id, at.unwrap_or_default(), from, characters)
}

fn turn_on(h: &mut Handler, args: &Args) -> Result<String, String> {
    let Some(on) = opt_string(args, "on")? else {
        let on = &h.clients.current().sets;
        let row = |s: &ToolSet| json!({"set": s.key, "what": s.what, "tools": s.tools, "on": on.contains(&s.key)});
        let rows: Vec<Value> = SETS.iter().map(row).collect();
        return Ok(json!({ "sets": rows }).to_string());
    };
    let asked = sets_named(on)?;
    let client = h.clients.current();
    let new: Vec<&str> = asked
        .iter()
        .copied()
        .filter(|k| !client.sets.contains(k))
        .collect();
    client.sets.extend(&new);
    let on = client.sets.clone();
    h.news |= !new.is_empty();
    let names = SETS
        .iter()
        .filter(|s| asked.contains(&s.key))
        .flat_map(|s| s.tools);
    let names: Vec<&str> = names.copied().collect();
    let mut tools = definitions();
    tools.retain(|t| names.iter().any(|n| t["name"] == *n));
    tools.iter_mut().for_each(without_output);
    let note = "call them by name; if your client does not know them, call_tool runs them";
    Ok(json!({"on": on, "tools": tools, "note": note}).to_string())
}

/// The call a `call_tool` stands for: the name and the arguments of the tool
/// it names. Any other call, and one that names itself, stays as it is.
pub(crate) fn meant(name: &str, args: &Args) -> Option<(String, Args)> {
    let tool = args.get("tool").and_then(Value::as_str)?;
    if name != CALL_TOOL || tool == CALL_TOOL {
        return None;
    }
    let inner = match args.get("arguments") {
        None | Some(Value::Null) => Args::new(),
        Some(Value::Object(inner)) => inner.clone(),
        Some(_) => return None,
    };
    Some((tool.to_owned(), inner))
}

/// `message` with the call a `call_tool` stands for in its place: what hosts
/// and transports know of a tool by its name they know of this one too.
pub(crate) fn direct(message: &str) -> std::borrow::Cow<'_, str> {
    if !message.contains(CALL_TOOL) {
        return message.into();
    }
    let Ok(mut v) = serde_json::from_str::<Value>(message) else {
        return message.into();
    };
    if v["method"] != "tools/call" {
        return message.into();
    }
    let found = v["params"]["arguments"].as_object().and_then(|args| {
        let name = v["params"]["name"].as_str()?;
        meant(name, args)
    });
    match found {
        Some((name, args)) => {
            v["params"]["name"] = json!(name);
            v["params"]["arguments"] = Value::Object(args);
            v.to_string().into()
        }
        None => message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_run_by_name_is_the_direct_call() {
        let m = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"call_tool","arguments":{"tool":"stop_calls"},"_meta":{"progressToken":7}}}"#;
        let v: Value = serde_json::from_str(&direct(m)).unwrap();
        assert_eq!(v["params"]["name"], "stop_calls");
        assert_eq!(v["params"]["arguments"], json!({}));
        assert_eq!(v["params"]["_meta"]["progressToken"], 7);
        let itself = m.replace("stop_calls", "call_tool");
        assert_eq!(direct(&itself), itself);
        assert_eq!(direct("call_tool"), "call_tool");
    }

    #[test]
    fn every_tool_stands_in_one_set() {
        let mut names: Vec<&str> = FIRST.to_vec();
        names.extend(SETS.iter().flat_map(|s| s.tools));
        names.sort_unstable();
        let mut all: Vec<String> = definitions()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        all.sort_unstable();
        assert_eq!(names, all);
    }

    #[test]
    fn sets_are_named_with_commas() {
        assert_eq!(sets_named("sketch, vault").unwrap(), ["sketch", "vault"]);
        assert_eq!(sets_named("all").unwrap().len(), SETS.len());
        assert!(sets_named("sketches").unwrap_err().contains("parameters"));
    }
}
