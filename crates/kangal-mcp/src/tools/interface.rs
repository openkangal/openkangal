// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tools of the user's own interface settings
//! (docs/design/interface-customize.md): `interface_settings` reads and
//! changes the rows of the Customize window, `customize_layout` the user's
//! toolbars, tabs, favourites and macros. They are preferences of the
//! window, not steps of a document.

use super::*;
use kangal_core::interface::rows::{Kind, Page, ROWS};

const ACTIONS: &[&str] = &[
    "add_toolbar",
    "add_tab",
    "rename",
    "delete",
    "add_command",
    "remove_command",
    "move_command",
    "set_favourite",
    "reset_toolbar",
    "set_in_tab",
    "set_everywhere",
    "standard_layout",
    "restore_layout",
    "import_layout",
    "add_macro",
    "rename_macro",
    "delete_macro",
];

pub(super) fn interface_definitions() -> Vec<Value> {
    vec![
        tool(
            "interface_settings",
            "The settings of the window (Tools > Customize): look, specification tree, documents and mouse. \
             Without arguments: every row with its key, page, kind, choices or range, default and value now. \
             values changes rows by key, all or none of them ({\"theme\": \"light\", \"scale\": 125}); \
             reset_page puts a page back to its defaults first. User preferences the window keeps across \
             runs; not a document step.",
            schema(
                json!({
                    "values": {"type": "object", "description": "New values by row key: a word of the list, a number or true / false"},
                    "reset_page": {"type": "string", "enum": ["look", "tree", "documents", "mouse"], "description": "The page to put back to its defaults"},
                }),
                &[],
            ),
        ),
        tool(
            "customize_layout",
            "The user's own toolbars, ribbon tabs, favourites and macros in the current workbench. Without an \
             action: what there is, and the names this build does not know. add_toolbar and add_tab take a \
             title and answer with the new key; rename and delete take that key as toolbar. add_command, \
             remove_command and move_command (by: -1 earlier, 1 later; own toolbars only) take toolbar and \
             command; any command works, with or without a button, also in the program's toolbars, which \
             reset_toolbar restores. set_in_tab puts toolbar into tab (on false: takes it out). \
             set_everywhere shows an own toolbar in every workbench (on false: in the current one only). \
             standard_layout goes back to the ribbon as delivered, restore_layout undoes that; import_layout \
             takes the text of an exported layout. add_macro stores a journal text (get_journal) under a \
             title as a command that run_command runs; the tool macros reads and changes its text. User preferences, not document steps.",
            schema(
                json!({
                    "action": {"type": "string", "enum": ACTIONS},
                    "title": {"type": "string", "description": "Name of the new or renamed toolbar, tab or macro"},
                    "toolbar": {"type": "string", "description": "A toolbar key (get_state toolbars, or an own one), or a tab key for rename and delete"},
                    "tab": {"type": "string", "description": "A ribbon tab key (get_state ribbon_tabs)"},
                    "command": {"type": "string", "description": "A command id; for the macro actions the id of the macro (user_macro_1)"},
                    "by": {"type": "integer", "description": "move_command: how many places, negative is earlier"},
                    "on": {"type": "boolean", "description": "set_favourite, set_in_tab and set_everywhere: default true"},
                    "everywhere": {"type": "boolean", "description": "add_toolbar: show it in every workbench (default false)"},
                    "text": {"type": "string", "description": "import_layout: the layout; add_macro: the journal"},
                }),
                &[],
            ),
        ),
    ]
}

fn rows_json(s: &Session) -> Value {
    let rows: Vec<Value> = ROWS
        .iter()
        .map(|row| {
            let mut v = json!({
                "key": row.key,
                "page": row.page.key(),
                "name": tr(Lang::En, row.label),
                "value": s.interface().value(row).to_value(),
                "default": row.default().to_value(),
            });
            match row.kind {
                Kind::Choice(words) => {
                    let words: Vec<&str> = words.iter().map(|w| w.0).collect();
                    v["choices"] = json!(words);
                }
                Kind::Number { min, max, .. } => {
                    v["min"] = json!(min);
                    v["max"] = json!(max);
                }
                _ => {}
            }
            v
        })
        .collect();
    json!({"settings": rows})
}

fn settings(s: &mut Workspace, args: &Args) -> Result<String, String> {
    let values = match args.get("values") {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) => Some(map),
        Some(_) => return Err("'values' is an object of row keys and values".into()),
    };
    // Checked on a copy, so that a wrong row changes nothing.
    let mut after = s.interface().clone();
    if let Some(word) = opt_string(args, "reset_page")? {
        let page = Page::from_key(word).ok_or_else(|| format!("there is no page '{word}'"))?;
        after.reset_page(page);
    }
    for (key, value) in values.into_iter().flatten() {
        if !after.set(key, value) {
            return Err(format!(
                "'{key}' cannot be {value}; interface_settings without arguments lists the rows"
            ));
        }
    }
    *s.interface_mut() = after;
    Ok(rows_json(s).to_string())
}

fn layout_json(s: &Session) -> Value {
    let custom = s.custom();
    let bars: Vec<Value> = (custom.toolbars().iter())
        .map(|b| {
            json!({
                "toolbar": b.key,
                "title": s.bar_title(b.key),
                "everywhere": b.workbench.is_none(),
                "commands": b.tools,
            })
        })
        .collect();
    let tabs: Vec<Value> = (custom.tabs().iter())
        .map(|t| json!({"tab": t.key, "title": s.bar_title(t.key)}))
        .collect();
    let macros: Vec<Value> = (s.interface().macros().iter())
        .map(|m| {
            json!({
                "command": kangal_core::interface::macros::SLOTS[m.slot],
                "title": m.name,
                "steps": m.steps(),
            })
        })
        .collect();
    json!({
        "toolbars": bars,
        "tabs": tabs,
        "macros": macros,
        "unknown_commands": custom.missing(),
        "layout": s.layout_text(),
    })
}

fn layout(s: &mut Workspace, args: &Args) -> Result<String, String> {
    let Some(action) = opt_string(args, "action")? else {
        return Ok(layout_json(s).to_string());
    };
    let on = match args.get("on") {
        None | Some(Value::Null) => true,
        Some(_) => flag(args, "on")?,
    };
    let refused = || format!("{action} was refused: a name is not known, or a limit is reached");
    let mut made = None;
    let done = match action {
        "add_toolbar" => {
            made = s.add_own_toolbar(string(args, "title")?, flag(args, "everywhere")?);
            made.is_some()
        }
        "add_tab" => {
            made = s.add_own_tab(string(args, "title")?);
            made.is_some()
        }
        "rename" => s.rename_own(string(args, "toolbar")?, string(args, "title")?),
        "delete" => s.delete_own(string(args, "toolbar")?),
        "add_command" => s.add_to_toolbar(string(args, "toolbar")?, string(args, "command")?),
        "remove_command" => {
            s.remove_from_toolbar(string(args, "toolbar")?, string(args, "command")?)
        }
        "move_command" => {
            let by = args.get("by").and_then(Value::as_i64);
            let by = by.and_then(|b| i32::try_from(b).ok());
            let by = by.ok_or("'by' must be an integer")?;
            s.move_own_tool(string(args, "toolbar")?, string(args, "command")?, by)
        }
        "set_favourite" => s.set_favourite(string(args, "command")?, on),
        "reset_toolbar" => {
            s.reset_toolbar_tools(string(args, "toolbar")?);
            true
        }
        "set_in_tab" => s.set_bar_in_tab(string(args, "tab")?, string(args, "toolbar")?, on),
        "set_everywhere" => s.set_own_everywhere(string(args, "toolbar")?, on),
        "standard_layout" => {
            s.standard_layout();
            true
        }
        "restore_layout" => s.restore_layout(),
        "import_layout" => s.import_layout(string(args, "text")?).is_ok(),
        "add_macro" => {
            let (title, text) = (string(args, "title")?, string(args, "text")?);
            made = s.interface_mut().add_macro(title, text);
            made.is_some()
        }
        "rename_macro" => {
            let (id, title) = (string(args, "command")?, string(args, "title")?);
            s.interface_mut().rename_macro(id, title)
        }
        "delete_macro" => s.interface_mut().delete_macro(string(args, "command")?),
        other => return Err(format!("there is no action '{other}'")),
    };
    if !done {
        return Err(refused());
    }
    let mut v = layout_json(s);
    if let Some(key) = made {
        v["added"] = json!(key);
    }
    Ok(v.to_string())
}

pub(super) fn interface_calls(s: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    let result = match name {
        "interface_settings" => settings(s, args),
        "customize_layout" => layout(s, args),
        _ => return None,
    };
    Some(match result {
        Ok(text) => Reply::ok(text),
        Err(e) => Reply::error(e),
    })
}
