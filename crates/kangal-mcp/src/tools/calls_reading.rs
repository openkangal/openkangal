// SPDX-License-Identifier: AGPL-3.0-or-later
//! Calls that read the state and set up the ribbon, journal and shortcuts.

use super::*;

/// One tool call against the active document (or the workspace).
pub(super) fn reading_calls(
    h: &mut Handler,
    s: &mut Workspace,
    name: &str,
    args: &Args,
) -> Option<Reply> {
    Some(match name {
        // ---- reading
        "get_state" => {
            let mut v = state::state_json(s);
            // What a product, an analysis or a drawing shows is made in its
            // parts.
            if !s.cx.doc.is_part() {
                let (earlier, refused) = s.kept_by_part();
                v["update"]["parts_by_earlier_version"] = json!(earlier);
                v["update"]["parts_with_kept_geometry_refused"] = json!(refused);
            }
            // Served through a mailbox: what the session thread did last
            // (it is free now: it answers this, so it is not busy).
            if let Some(a) = &h.activity {
                v["activity"] = a.own_json();
            }
            v["last_volume_change"] = s
                .active_document()
                .and_then(|d| h.last_volumes.get(&d).cloned())
                .unwrap_or(Value::Null);
            Reply::ok(v.to_string())
        }
        "list_commands" => match command_list::call(s, args) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(e) => Reply::error(e),
        },
        "list_subs" if s.is_drawing() => {
            let found = feature(s, args.get("feature"));
            match found.and_then(|view| crate::find::drawn::list(s, view)) {
                Ok(v) => Reply::ok(v.to_string()),
                Err(e) => Reply::error(e),
            }
        }
        "find_subs" if s.is_drawing() => {
            let given = args.get("feature").filter(|v| !v.is_null());
            let view = given.map(|v| feature(s, Some(v))).transpose();
            match view.and_then(|view| crate::find::drawn::find(s, args, view)) {
                Ok(v) => Reply::ok(v.to_string()),
                Err(e) => Reply::error(e),
            }
        }
        "list_subs" => match feature(s, args.get("feature")).and_then(|f| {
            s.cx.build
                .shape(f)
                .map(|shape| state::subs_json(s, shape, f))
                .ok_or_else(|| format!("{} has no result shape", state::feature_name(s, f)))
        }) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(e) => Reply::error(e),
        },
        "find_subs" => match crate::find::find_subs(s, args, |v| feature(s, Some(v))) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(e) => Reply::error(e),
        },
        "get_document_text" => Reply::ok(s.document_text()),
        "get_format_spec" => match opt_string(args, "part") {
            Ok(None | Some("spec")) => Reply::ok(kangal_core::format::SPEC_MD.to_owned()),
            Ok(Some("schema")) => Reply::ok(kangal_core::format::SCHEMA_JSON.to_owned()),
            Ok(Some(other)) => Reply::error(format!("'part' is 'spec' or 'schema', not '{other}'")),
            Err(e) => Reply::error(e),
        },
        "get_tool_help" if args.get("command").is_none_or(Value::is_null) => {
            let section = opt_string(args, "section");
            match section.and_then(|section| crate::help_json::index_json(s.lang, section)) {
                Ok(v) => Reply::ok(v.to_string()),
                Err(e) => Reply::error(e),
            }
        }
        "get_tool_help" => match string(args, "command") {
            Ok(id) => match kangal_core::help::entry(id) {
                Some(e) => Reply::ok(crate::help_json::entry_json(e, s.lang).to_string()),
                None => Reply::error(format!(
                    "no tool library entry for '{id}'; list_commands with a query finds the ids"
                )),
            },
            Err(e) => Reply::error(e),
        },
        "set_ribbon_pin" => {
            let mut pin = || -> Result<String, String> {
                let id = string(args, "command")?;
                let group = kangal_core::ribbon::group_of(id)
                    .ok_or_else(|| format!("'{id}' is not in a ribbon group"))?;
                if flag(args, "reset")? {
                    s.reset_ribbon_group(group);
                } else {
                    let size = match args.get("size") {
                        None | Some(Value::Null) => None,
                        Some(_) => {
                            let word = string(args, "size")?;
                            Some(kangal_core::ribbon::Pin::from_key(word).ok_or_else(|| {
                                format!("size '{word}' is none of large, small, menu")
                            })?)
                        }
                    };
                    let pinned = match args.get("pinned") {
                        None | Some(Value::Null) => true,
                        Some(_) => flag(args, "pinned")?,
                    };
                    let done = match size {
                        Some(pin) => s.set_ribbon_size(group, id, pin),
                        None => s.set_ribbon_pin(group, id, pinned),
                    };
                    if !done {
                        return Err(format!(
                            "'{id}' was not changed: group {} shows at most {} large and {} \
                             small items (untick one first), or it is a compact palette",
                            group.name,
                            kangal_core::ribbon::MAX_LARGE,
                            kangal_core::ribbon::MAX_SMALL
                        ));
                    }
                }
                let keys = |items: Vec<kangal_core::workbench::Item>| -> Vec<&str> {
                    items
                        .iter()
                        .map(kangal_core::workbench::Item::key)
                        .collect()
                };
                Ok(json!({
                    "group": group.name,
                    "pinned": keys(s.ribbon.pinned(group)),
                    "small": keys(s.ribbon.small(group)),
                })
                .to_string())
            };
            match pin() {
                Ok(text) => Reply::ok(text),
                Err(e) => Reply::error(e),
            }
        }
        "set_toolbar_layout" => match set_toolbar_layout(s, args) {
            Ok(text) => Reply::ok(text),
            Err(e) => Reply::error(e),
        },
        "set_ribbon_visibility" => {
            let mut change = || -> Result<String, String> {
                if flag(args, "reset")? {
                    s.reset_ribbon();
                } else {
                    let name = string(args, "name")?;
                    let shown = match args.get("shown") {
                        None | Some(Value::Null) => true,
                        Some(_) => flag(args, "shown")?,
                    };
                    let is_family = kangal_core::workbench::family(name).is_some();
                    let done = if is_family {
                        s.set_ribbon_family(name, shown)
                    } else {
                        s.set_ribbon_group(name, shown)
                    };
                    if !done {
                        return Err(format!(
                            "'{name}' was not changed: it is not a group or family of the {} ribbon,                              or it cannot be hidden (it leaves a mode)",
                            crate::state::workbench_key(s.cx.workbench)
                        ));
                    }
                }
                Ok(crate::state::ribbon_json(s).to_string())
            };
            match change() {
                Ok(text) => Reply::ok(text),
                Err(e) => Reply::error(e),
            }
        }
        "switch_workbench" => mutate(h, s, |_, s| {
            let name = string(args, "name")?;
            let shown = |s: &Workspace| {
                let tab = s
                    .ribbon_tab()
                    .map_or(String::new(), |t| format!(", tab {t}"));
                format!("{}{tab}", state::workbench_key(s.cx.workbench))
            };
            let before = shown(s);
            if let Some(entry) = kangal_core::start_rows::start_entry(name) {
                if !s.start(entry) {
                    let why = s
                        .start_row(entry)
                        .note
                        .map_or("it cannot be chosen now", |k| tr(s.lang, k));
                    return Err(format!("'{name}' was not chosen: {why}"));
                }
            } else if !s.set_ribbon_tab(name) {
                let rows: Vec<&str> = kangal_core::start_rows::start_entries()
                    .map(|e| e.name)
                    .collect();
                return Err(format!(
                    "'{name}' is no Start menu row and no tab of the {} ribbon; rows: {}; tabs: {}",
                    state::workbench_key(s.cx.workbench),
                    rows.join(", "),
                    s.ribbon_tabs().join(", ")
                ));
            }
            let after = shown(s);
            Ok(if after == before {
                vec![]
            } else {
                vec![format!("shown: {before} -> {after}")]
            })
        }),
        "get_journal" => Reply::ok(s.journal().text()),
        "save_bug_report" => mutate(h, s, |h, s| {
            h.files_go_to(opt_string(args, "path")?);
            if !s.run("save_bug_report") {
                return Err(state::refusal(s, "save_bug_report"));
            }
            Ok(vec![])
        }),
        "run_journal" => mutate(h, s, |_, s| {
            let text = string(args, "text")?;
            let result = s.run_journal_of_others(text);
            let result = result.map_err(|e| e.text(s.lang))?;
            match &result.failure {
                None => Ok(vec![format!("ran {} steps", result.done)]),
                Some(f) => Err(format!(
                    "step {} stopped the journal: {} ({}); {} of {} steps were applied",
                    f.step, f.text, f.reason, result.done, result.total
                )),
            }
        }),
        "run_macro" => mutate(h, s, |_, s| super::run_macro::run_macro(s, args)),
        "get_shortcuts" => Reply::ok(crate::state::shortcuts_json(s).to_string()),
        "set_shortcut" => {
            use kangal_core::shortcuts::{Assign, Clash, Shortcut};
            let mut change = || -> Result<String, String> {
                let id = string(args, "command")?;
                let text = string(args, "shortcut")?;
                let shortcut = Shortcut::parse(text).ok_or_else(|| {
                    format!(
                        "'{text}' is no shortcut (write Ctrl+Shift+Z, F5, L, Del, or two keys with a space: S R)"
                    )
                })?;
                match s.set_shortcut(id, shortcut, flag(args, "add")?, flag(args, "reassign")?) {
                    Assign::Done | Assign::Unchanged => {
                        Ok(crate::state::shortcuts_json(s).to_string())
                    }
                    Assign::Conflict(with) => {
                        let has = |c: &Clash| format!("{} of '{}'", c.shortcut, c.command);
                        let with: Vec<String> = with.iter().map(has).collect();
                        Err(format!(
                            "conflict: {shortcut} cannot stand beside {} (the same keys, or a key that \
                             starts others and is a shortcut alone); nothing changed (repeat with \
                             reassign:true to take that away and give {shortcut} to '{id}')",
                            with.join(", ")
                        ))
                    }
                    Assign::Reserved(why) => Err(format!(
                        "{shortcut} is reserved: {}",
                        kangal_core::i18n::tr(kangal_core::i18n::Lang::En, why)
                    )),
                    Assign::Unknown => Err(format!(
                        "unknown command '{id}'; list_commands gives the valid ids"
                    )),
                }
            };
            match change() {
                Ok(text) => Reply::ok(text),
                Err(e) => Reply::error(e),
            }
        }
        "clear_shortcut" | "reset_shortcuts" => {
            let mut change = || -> Result<String, String> {
                if name == "reset_shortcuts" && flag(args, "all")? {
                    s.reset_all_shortcuts();
                } else {
                    let id = string(args, "command")?;
                    if kangal_core::workbench::command_info(id).is_none() {
                        return Err(format!(
                            "unknown command '{id}'; list_commands gives the valid ids"
                        ));
                    }
                    if name == "clear_shortcut" {
                        s.clear_shortcut(id);
                    } else {
                        s.reset_shortcut(id);
                    }
                }
                Ok(crate::state::shortcuts_json(s).to_string())
            };
            match change() {
                Ok(text) => Reply::ok(text),
                Err(e) => Reply::error(e),
            }
        }
        // Hosts with a window take the picture themselves (Handler::handle_message).
        crate::SCREENSHOT_TOOL => Reply::error(if h.screenshots {
            "screenshot must be called on its own, not in a batch".into()
        } else {
            "screenshot is not available headless (there is no window); use render_shaded for a picture"
                .into()
        }),
        "render" if s.is_drawing() => match s.drawing_sheet() {
            Some(sheet) => Reply::ok(kangal_core::export::svg::write(&sheet)),
            None => Reply::error("the drawing has no sheet to show".into()),
        },
        "render" => {
            let look = pictures::look_of(s, args);
            let size = match args.get("size") {
                None | Some(Value::Null) => Ok(400),
                Some(_) => integer(args, "size").map(|v| v.clamp(64, 4096) as u32),
            };
            match (look, size) {
                (Ok(look), Ok(size)) => match crate::render::svg(s, look, size) {
                    Ok(svg) => Reply::ok(svg),
                    Err(e) => Reply::error(e),
                },
                (Err(e), _) | (_, Err(e)) => Reply::error(e),
            }
        }
        _ => return None,
    })
}
