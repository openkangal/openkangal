// SPDX-License-Identifier: AGPL-3.0-or-later
//! Calls for commands, selection, Artisan and parameters.

use super::*;

pub(super) fn selection_calls(
    h: &mut Handler,
    s: &mut Workspace,
    name: &str,
    args: &Args,
) -> Option<Reply> {
    Some(match name {
        // ---- commands and selection
        "run_command" => mutate(h, s, |h, s| {
            let id = string(args, "command")?;
            h.files_go_to(opt_string(args, "path")?);
            if let Some(list) = args.get("on").filter(|v| !v.is_null()) {
                if id != "hide_show" {
                    return Err("'on' goes with hide_show; other commands use the selection".into());
                }
                let on = tree_rows::components(s, list)?;
                return match s.hide_or_show_all(&on) {
                    true => Ok(vec![]),
                    false => Err("nothing can be hidden or shown here".into()),
                };
            }
            let running = s.active_id();
            let ran = if flag(args, "sticky")? {
                s.run_sticky(id)
            } else {
                s.run(id)
            };
            if !ran {
                return Err(state::refusal(s, id));
            }
            // A new command ends the one running, its dialog
            // and values with it, also the same command started again; the
            // reply says so (trial T16-i: a Hole dialog showing an error was
            // replaced without a word). View, filter and option commands
            // leave it running.
            Ok(match running {
                Some(old)
                    if (id == old || s.active_id() != Some(old)) && s.parked_id() != Some(old) =>
                {
                    vec![format!(
                        "the running command '{old}' was cancelled: starting a command ends the one \
                         running, with its dialog and values"
                    )]
                }
                _ => vec![],
            })
        }),
        "click_feature" => short(h, s, args, |_, s| {
            let additive = flag(args, "additive")?;
            let f = match feature(s, args.get("feature")) {
                Ok(f) => f,
                Err(why) => {
                    let name = args.get("feature").and_then(Value::as_str);
                    return match name.is_some_and(|name| tree_rows::click(s, name, additive)) {
                        true => Ok(vec![]),
                        false => Err(tree_rows::refused(s, why, false)),
                    };
                }
            };
            let at = point_at(args)?;
            let what = state::feature_name(s, f);
            Ok(ignored::click(s, &what, |s| match at {
                Some(at) => s.click_at(f, at, additive),
                None => s.click(f, additive),
            }))
        }),
        "click_sub" if s.is_drawing() => {
            short(h, s, args, |_, s| super::calls_drawing::click_part(s, args))
        }
        "click_sub" => short(h, s, args, |_, s| {
            let given = match args.get("feature") {
                None | Some(Value::Null) => None,
                v => Some(feature(s, v)?),
            };
            let additive = flag(args, "additive")?;
            let (f, sub) = match opt_string(args, "name")? {
                Some(name) => crate::names::find_sub(s, given, name)?,
                None => {
                    let f = given.ok_or("give 'feature' with 'kind' and 'index', or 'name'")?;
                    let kind = string(args, "kind")
                        .map_err(|_| "give 'kind' and 'index', or 'name'".to_owned())?;
                    let index = integer(args, "index")? as usize;
                    (f, checked_sub(s, f, sub_ref(kind, index)?)?)
                }
            };
            let at = point_at(args)?;
            let what = match opt_string(args, "name")? {
                Some(name) => name.to_owned(),
                None => state::feature_name(s, f),
            };
            Ok(ignored::click(s, &what, |s| match at {
                Some(at) => s.click_sub_at(f, sub, at, additive),
                None => s.click_sub(f, sub, additive),
            }))
        }),
        "click_empty" => mutate(h, s, |_, s| {
            s.click_empty();
            Ok(vec![])
        }),
        "activate" => mutate(h, s, |_, s| {
            let f = match feature(s, args.get("feature")) {
                Ok(f) => f,
                Err(why) => {
                    let name = args.get("feature").and_then(Value::as_str);
                    let opened = name.and_then(|name| tree_rows::open(s, name));
                    return opened.unwrap_or_else(|| Err(tree_rows::refused(s, why, true)));
                }
            };
            s.open_item(f)
                .map(|()| vec![])
                .map_err(|r| match r.command {
                    Some(command) => state::refusal(s, command),
                    None => r.text(s.lang),
                })
        }),
        "parents_children" => mutate(h, s, |_, s| {
            let action = string(args, "action")?;
            match action {
                "open" => {
                    let f = feature(s, args.get("feature"))?;
                    s.click_empty();
                    s.click(f, false);
                    if s.run("parents_children") {
                        Ok(vec![])
                    } else {
                        Err(state::refusal(s, "parents_children"))
                    }
                }
                "center" => {
                    let f = feature(s, args.get("feature"))?;
                    if s.parents_children_center(f) {
                        Ok(vec![])
                    } else {
                        Err("the Parents/Children window is not open (action open opens it)".into())
                    }
                }
                "close" => {
                    s.parents_children_close();
                    Ok(vec![])
                }
                other => Err(format!("unknown action '{other}': open, center or close")),
            }
        }),
        // Through the command path, as the menu runs it: journaled (macro
        // replay), undone as one step, and refused where the menu greys it
        // out (drawings, products).
        "artisan_create" => mutate(h, s, |_, s| {
            let before: std::collections::HashSet<_> =
                s.cx.doc.state.features.iter().map(|f| f.id).collect();
            if !s.run("artisan_create") {
                return Err(state::refusal(s, "artisan_create"));
            }
            let made = s.cx.doc.state.features.iter().find(|f| {
                !before.contains(&f.id)
                    && matches!(f.kind, kangal_core::doc::FeatureKind::Artisan(_))
            });
            Ok(made
                .map(|f| f.id)
                .map(|id| vec![format!("added {}", state::feature_name(s, id))])
                .unwrap_or_default())
        }),
        "artisan_edit" => mutate(h, s, |h, s| {
            let id = feature(s, args.get("feature"))?;
            s.artisan(id)?;
            let edits = args
                .get("edits")
                .and_then(Value::as_array)
                .ok_or("'edits' is an array of edits")?;
            let mut notes = Vec::new();
            // One batch is one undo step, as one canvas session is.
            let canvas = s.begin_artisan_batch(id);
            let applied = (|| -> Result<(), String> {
                for (i, e) in edits.iter().enumerate() {
                    // Reference from Part by picks (AR2): what click_feature /
                    // click_sub selected becomes part geometry nodes.
                    if e.get("edit").and_then(Value::as_str) == Some("from_selection") {
                        let at = e
                            .get("at")
                            .and_then(Value::as_array)
                            .and_then(|a| {
                                Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                            })
                            .unwrap_or_default();
                        let count = s
                            .artisan_selection_fragment(id)
                            .map_err(|err| format!("edit {}: {err}", i + 1))?
                            .nodes
                            .len();
                        let first = s
                            .artisan_reference_selection(id, at)
                            .map_err(|err| format!("edit {}: {err}", i + 1))?;
                        let ids: Vec<String> = (first..first + count as u32)
                            .map(|n| n.to_string())
                            .collect();
                        notes.push(format!("edit {}: made {}", i + 1, ids.join(", ")));
                        continue;
                    }
                    if let Some(done) = super::block_library::edit(h, s, id, e) {
                        let said = done.map_err(|err| format!("edit {}: {err}", i + 1))?;
                        notes.push(format!("edit {}: {said}", i + 1));
                        continue;
                    }
                    let edit: kangal_core::artisan::ArtisanEdit = serde_json::from_value(e.clone())
                        .map_err(|err| format!("edit {}: {err}", i + 1))?;
                    let made = s
                        .artisan_edit(id, &edit)
                        .map_err(|err| format!("edit {}: {err}", i + 1))?;
                    if let Some(n) = made {
                        notes.push(format!("edit {}: made {n}", i + 1));
                    }
                }
                Ok(())
            })();
            s.end_artisan_batch(canvas);
            applied?;
            let a = s.artisan(id)?;
            for (node, st) in &a.results.states {
                use kangal_core::artisan::engine::NodeState;
                match st {
                    NodeState::Ok => {}
                    NodeState::Warning(w) => {
                        notes.push(format!("node {}: {}", node.0, w.join("; ")))
                    }
                    NodeState::Error(e) => notes.push(format!("node {} failed: {e}", node.0)),
                    NodeState::Stale => notes.push(format!("node {} is stale", node.0)),
                }
            }
            if let Some(e) = &a.results.error {
                notes.push(format!("error: {e}"));
            }
            Ok(notes)
        }),
        "artisan_read" => {
            let json = match args.get("feature") {
                Some(v) if !v.is_null() => match feature(s, Some(v)).and_then(|id| s.artisan(id)) {
                    Ok(a) => a.to_json(),
                    Err(e) => return Some(Reply::error(e)),
                },
                _ if args.get("library") == Some(&json!(true)) => super::block_library::list(h, s),
                _ => kangal_core::artisan::catalogue_json(),
            };
            Reply::ok(serde_json::to_string_pretty(&json).unwrap_or_default())
        }
        "list_parameters" => {
            let filter = opt_string(args, "filter")
                .ok()
                .flatten()
                .unwrap_or("")
                .to_lowercase();
            let user_only = args
                .get("user_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let switches = match filter.contains("active") {
                true => s.cx.doc.switch_rows(),
                false => Vec::new(),
            };
            let mut listed = s.param_rows();
            listed.retain(|r| switches.iter().all(|w| w.target != r.target));
            let rows: Vec<Value> = listed
                .into_iter()
                .chain(switches)
                .filter(|r| !user_only || r.user)
                .filter(|r| filter.is_empty() || r.name.to_lowercase().contains(&filter))
                .map(|r| {
                    let mut row = json!({
                        "name": r.name,
                        "kind": r.kind.base(),
                        "value": state::param_number(r.kind, r.value),
                        "text": s.held_text(&r.target),
                        "user": r.user,
                    });
                    if let Some((_, formula)) = &r.relation {
                        row["formula"] = json!(formula);
                    }
                    if let kangal_core::params::ParamRef::User(id) = r.target {
                        if let Some(p) = s.cx.doc.state.parameters.user(id) {
                            state::put_words(&mut row, p);
                            let number = |v: f64| state::param_number(p.kind, v);
                            if let Some(v) = p.limits.min {
                                row["min"] = json!(number(v));
                            }
                            if let Some(v) = p.limits.max {
                                row["max"] = json!(number(v));
                            }
                            if !p.limits.values.is_empty() {
                                let values = p.limits.values.iter();
                                row["allowed"] = values.map(|v| json!(number(*v))).collect();
                            }
                            if !p.comment.is_empty() {
                                row["comment"] = json!(p.comment);
                            }
                        }
                    }
                    row
                })
                .collect();
            Reply::ok(
                serde_json::to_string_pretty(&json!({"parameters": rows})).unwrap_or_default(),
            )
        }
        "add_parameter" => mutate(h, s, |_, s| {
            let kind = kangal_core::params::ParamKind::from_name(string(args, "kind")?)
                .ok_or("'kind' is Length, Angle, Real, Integer, Truth, Text, Choice, Area, Volume, Mass or Force")?;
            let name = opt_string(args, "name")?;
            let lang = s.lang;
            let choices = args.get("choices").and_then(Value::as_array);
            let choices: Vec<String> = choices
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect();
            if kind == kangal_core::params::ParamKind::Choice && choices.is_empty() {
                return Err("a Choice needs 'choices', the words it is out of".into());
            }
            let id = match args.get("value") {
                None | Some(Value::Null) => s.add_parameter_of(kind, name, None, &choices),
                Some(Value::String(text)) => s.add_parameter_of(kind, name, Some(text), &choices),
                Some(Value::Bool(yes)) => {
                    s.add_parameter(kind, name, Some(if *yes { "yes" } else { "no" }))
                }
                Some(v) => {
                    let v = v
                        .as_f64()
                        .filter(|v| v.is_finite())
                        .ok_or("'value' is a number or a formula")?;
                    s.add_parameter_value(kind, name, state::param_from_number(kind, v))
                }
            }
            .map_err(|e| e.text(lang))?;
            let name =
                s.cx.doc
                    .state
                    .parameters
                    .user(id)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
            Ok(vec![format!("added the parameter {name}")])
        }),
        "set_parameter" => mutate(h, s, |_, s| super::set_values::set_parameter(s, args)),
        "set_formula" => mutate(h, s, |_, s| {
            let target = parameter(s, string(args, "parameter")?)?;
            let formula = string(args, "formula")?;
            let label = s.cx.doc.param_label(&target);
            if formula.trim().is_empty() {
                if !s.remove_formula(&target) {
                    return Err("the parameter has no formula".into());
                }
                return Ok(vec![format!(
                    "removed the formula of {label}; it keeps {}",
                    state::param_text(s, &target)
                )]);
            }
            let lang = s.lang;
            let id = s.set_formula(&target, formula).map_err(|e| e.text(lang))?;
            let name =
                s.cx.doc
                    .state
                    .parameters
                    .relation(id)
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
            let shown = s.cx.doc.formula_of(&target).unwrap_or_default();
            let value = s.held_text(&target);
            Ok(vec![format!("{name}: {label} = {shown}, now {value}")])
        }),
        "rename_parameter" => mutate(h, s, |_, s| {
            let which = string(args, "parameter")?;
            let id = s
                .param_id(which)
                .ok_or_else(|| format!("no user parameter or relation is called '{which}'"))?;
            let lang = s.lang;
            s.rename_parameter(id, string(args, "name")?)
                .map_err(|e| e.text(lang))?;
            Ok(vec![])
        }),
        "delete_parameter" => mutate(h, s, |_, s| {
            let which = string(args, "parameter")?;
            let id = s
                .param_id(which)
                .ok_or_else(|| format!("no user parameter or relation is called '{which}'"))?;
            let lang = s.lang;
            use kangal_core::params::readers::Readers;
            let done = match opt_string(args, "readers")? {
                None => s.delete_parameter(id),
                Some("keep_value") => s.delete_parameter_with(id, Readers::KeepValue),
                Some("delete") => s.delete_parameter_with(id, Readers::Delete),
                Some(_) => return Err("'readers' is keep_value or delete".into()),
            };
            done.map_err(|e| e.text(lang))?;
            Ok(vec![])
        }),
        "update_diagnosis" => mutate(h, s, |_, s| {
            let action = string(args, "action")?;
            if action == "open" {
                return if s.run("update_diagnosis") {
                    Ok(vec![])
                } else {
                    Err(state::refusal(s, "update_diagnosis"))
                };
            }
            if s.update_diagnosis().is_none() {
                return Err(
                    "the Update Diagnosis window is not open (action open opens it)".into(),
                );
            }
            if let Some(v) = args.get("feature") {
                let f = feature(s, Some(v))?;
                if !s.diagnosis_select(f) {
                    return Err(format!(
                        "{} is not a row of the window",
                        state::feature_name(s, f)
                    ));
                }
            }
            let done = match action {
                "edit" => s.diagnosis_edit(),
                "delete" => s.diagnosis_delete(),
                "deactivate" => s.diagnosis_deactivate(),
                "isolate" => s.diagnosis_isolate(),
                "mend" => s.diagnosis_mend(),
                "close" => {
                    s.diagnosis_close();
                    true
                }
                other => {
                    return Err(format!(
                        "unknown action '{other}': open, edit, delete, deactivate, isolate, mend or close"
                    ))
                }
            };
            if done {
                Ok(vec![])
            } else {
                Err(format!("{action} is not possible for the selected feature"))
            }
        }),
        "select_trapped" => short(h, s, args, |_, s| {
            let items = args
                .get("items")
                .and_then(Value::as_array)
                .ok_or("'items' must be an array")?
                .iter()
                .map(|v| selection_item(s, v))
                .collect::<Result<Vec<_>, _>>()?;
            use kangal_core::selecting::SelectOp;
            let op = match args.get("op").and_then(Value::as_str) {
                None if flag(args, "additive")? => SelectOp::Add,
                None | Some("replace") => SelectOp::Replace,
                Some("add") => SelectOp::Add,
                Some("remove") => SelectOp::Remove,
                Some("toggle") => SelectOp::Toggle,
                Some(other) => {
                    return Err(format!("no op '{other}': replace, add, remove or toggle"))
                }
            };
            s.select_items(items, op);
            Ok(vec![])
        }),

        "drag_area" => mutate(h, s, |h, s| {
            let a = DVec2::new(number(args, "x0")?, number(args, "y0")?);
            let b = DVec2::new(number(args, "x1")?, number(args, "y1")?);
            if !s.wants_area() {
                return Err(
                    "no tool is waiting for a rectangle: run_command zoom_area first".into(),
                );
            }
            let zoomed = s.drag_area(a, b);
            Ok(match (zoomed, h.headless) {
                (false, _) => vec!["the rectangle was too small: no zoom".into()],
                (true, true) => vec!["headless: there is no camera to zoom".into()],
                (true, false) => vec![],
            })
        }),
        _ => return None,
    })
}
