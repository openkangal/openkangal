// SPDX-License-Identifier: AGPL-3.0-or-later
//! Calls for products, files and messages.

use super::*;

/// `path` with the ending of the document's kind when its name has none, as
/// the window's file dialog adds it.
fn with_ending(s: &Workspace, path: &str) -> String {
    let named = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let id = s.active_document();
    let kind = s
        .documents()
        .iter()
        .find(|d| Some(d.id) == id)
        .map(|d| d.kind);
    match kind {
        Some(kind) if !named.is_empty() && !named.contains('.') => {
            format!("{path}.{}", kind.extension())
        }
        _ => path.to_owned(),
    }
}

pub(super) fn file_calls(
    h: &mut Handler,
    s: &mut Workspace,
    name: &str,
    args: &Args,
) -> Option<Reply> {
    Some(match name {
        // ---- files and messages
        "list_components" => {
            let Some(id) = s.active_document().filter(|_| s.is_product()) else {
                return Some(Reply::error(
                    "the document is not a product: list_components lists a product's components"
                        .into(),
                ));
            };
            let mut out = components_json(s, id);
            if let Some(of) = args.get("elements_of").filter(|v| !v.is_null()) {
                match tree_rows::element_names(s, of) {
                    Ok(names) => out["elements"] = json!(names),
                    Err(e) => return Some(Reply::error(e)),
                }
            }
            Reply::ok(out.to_string())
        }
        "list_constraints" => {
            let Some(id) = s.active_document().filter(|_| s.is_product()) else {
                return Some(Reply::error(
                    "the document is not a product: list_constraints lists a product's constraints"
                        .into(),
                ));
            };
            Reply::ok(constraints_json(s, id).to_string())
        }
        "insert_components" => mutate(h, s, |h, s| {
            let paths = args
                .get("paths")
                .and_then(Value::as_array)
                .ok_or("'paths' is a list of file locations")?
                .iter()
                .map(|p| p.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or("'paths' is a list of file locations")?;
            let at = match args.get("at") {
                None | Some(Value::Null) => None,
                Some(v) => {
                    let numbers = v.as_array().map(|a| a.iter().filter_map(Value::as_f64));
                    let numbers: Vec<f64> = numbers.into_iter().flatten().collect();
                    Some(<[f64; 3]>::try_from(numbers).map_err(|_| "'at' is [x, y, z] in mm")?)
                }
            };
            h.insert_components(s, paths, at)
        }),
        "replace_component" => mutate(h, s, |h, s| {
            let path = string(args, "path")?.to_owned();
            let all = args.get("all").and_then(Value::as_bool).unwrap_or(false);
            if !s.run("asm_replace_component") {
                return Err(state::refusal(s, "asm_replace_component"));
            }
            s.set_field("f_replace_all", FieldValue::Bool(all));
            s.ok();
            if let Some(key) = s.error {
                s.cancel();
                return Err(tr(s.lang, key).to_owned());
            }
            h.replace_with(path);
            Ok(vec![])
        }),
        "open_file" => mutate(h, s, |h, s| {
            let path = string(args, "path")?.to_owned();
            h.open(s, crate::OpenSource::Path(path))
        }),
        "load_document_text" => mutate(h, s, |h, s| {
            let text = string(args, "text")?.to_owned();
            let location = opt_string(args, "location")?.map(str::to_owned);
            if let Some(location) = &location {
                h.storage.takes_place(location)?;
            }
            h.open(s, crate::OpenSource::Text(text, location))
        }),
        "import_file" => mutate(h, s, |h, s| {
            let path = string(args, "path")?.to_owned();
            // A dialog that waits for a file, a drawing or a sketch takes it
            // as it is.
            if s.takes_file(&path) {
                let bytes = h.foreign_bytes(&path)?;
                if s.import_sent(&path, &bytes) {
                    return Ok(vec![format!("imported {path}")]);
                }
                let why = s.error.map(|key| tr(s.lang, key).to_owned());
                let why = why.or_else(|| s.notice_text());
                return Err(why.unwrap_or_else(|| format!("{path} was not imported")));
            }
            h.pending_import = Some(path);
            if s.run("import") {
                Ok(vec![])
            } else {
                h.pending_import = None;
                Err(state::refusal(s, "import"))
            }
        }),
        "save_file" => mutate(h, s, |h, s| {
            match opt_string(args, "path")? {
                Some(path) => {
                    h.pending_save = Some(with_ending(s, path));
                    s.run("save_as");
                }
                None => {
                    s.run("save");
                }
            }
            Ok(vec![])
        }),
        "export_file" => mutate(h, s, |h, s| exports::export(h, s, args)),
        "answer" => mutate(h, s, |h, s| {
            let reply = string(args, "reply")?;
            if s.confirm.is_none() {
                return Err("no question is pending".into());
            }
            if s.asks_the_person() {
                return Err("this question is for the person at the window".into());
            }
            let answers = s.answers().iter().map(|a| a.0);
            let Some(reply) = answers.clone().find(|a| a.name() == reply) else {
                let names: Vec<&str> = answers.map(Answer::name).collect();
                let names = names.join(", ");
                return Err(format!("this question does not take '{reply}' ({names})"));
            };
            let path = opt_string(args, "path")?;
            if reply == Answer::OtherName && path.is_none() {
                return Err("other_name needs the path to save to".into());
            }
            if let Some(path) = path {
                h.pending_save = Some(with_ending(s, path));
            }
            s.answer(reply);
            Ok(vec![])
        }),
        "dismiss_notice" => mutate(h, s, |_, s| {
            s.dismiss_notice();
            Ok(vec![])
        }),
        "set_language" => mutate(h, s, |_, s| {
            s.lang = match string(args, "language")? {
                "en" => Lang::En,
                "tr" => Lang::Tr,
                other => return Err(format!("unknown language '{other}' (en, tr)")),
            };
            Ok(vec![])
        }),
        _ => return None,
    })
}
