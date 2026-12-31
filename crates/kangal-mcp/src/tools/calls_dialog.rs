// SPDX-License-Identifier: AGPL-3.0-or-later
//! Calls of the command dialog: fields, OK, Cancel and Preview.

use super::list_row::list_row_named;
use super::*;
use kangal_core::command::FileRequest;
use kangal_core::plugin_script::{ERR_BY_HAND, REPLACE_ROW};

/// Presses button `key`. One that asks for a file gets `text` as what the
/// file holds, instead of the window's file dialog.
fn press(
    s: &mut Workspace,
    key: &str,
    text: Option<&str>,
    name: Option<&str>,
) -> Result<Vec<String>, String> {
    s.set_field(key, FieldValue::Button { enabled: true });
    let asked = |r: &mut FileRequest| matches!(r, FileRequest::Text { .. });
    let Some(text) = text.filter(|_| s.error.is_none()) else {
        return Ok(vec![]);
    };
    if let Some(FileRequest::Text { field, .. }) = s.cx.file_request.take_if(asked) {
        s.text_file(field, name.unwrap_or("text"), text);
        if let Some(e) = s.error {
            return Err(refused_text(s, e));
        }
    }
    Ok(vec![])
}

pub(super) fn dialog_calls(
    h: &mut Handler,
    s: &mut Workspace,
    name: &str,
    args: &Args,
) -> Option<Reply> {
    Some(match name {
        // ---- dialog
        "set_field" => short(h, s, args, |h, s| {
            let key = string(args, "key")?;
            h.files_go_to(opt_string(args, "path")?);
            // The open dialog's rows, or those of the running tool's settings
            // window (a drawing tool has no dialog).
            let fields = match (s.dialog(), s.tool_settings()) {
                (Some(fields), _) => fields,
                (None, Some(settings)) => settings.rows.into_iter().chain(settings.more).collect(),
                (None, None) => return Err("no dialog or tool settings window is open".into()),
            };
            // A row folded away on another page (Options) is set by its key.
            // A cell of a table is set through its row.
            let row = kangal_core::command::cell_name(key).map_or(key, |(row, _)| row);
            let folded = s.dialog_row(row);
            let Some(field) = fields.iter().find(|f| f.key == row).or(folded.as_ref()) else {
                let keys: Vec<&str> = fields.iter().map(|f| f.key).collect();
                return Err(format!(
                    "the dialog has no field '{key}'; fields: {}",
                    keys.join(", ")
                ));
            };
            let raw = args.get("value");
            // A formula (or a value with a unit) as text in a value row
            // (parameters.md §4).
            if let (Some(Value::String(text)), Some(_)) =
                (raw, kangal_core::params::ParamKind::of_field(&field.value))
            {
                let lang = s.lang;
                let typed = taken::typed(s, field, text);
                s.set_field_formula(key, text).map_err(|e| e.text(lang))?;
                return Ok(typed
                    .and_then(|v| taken::note(s, key, &v))
                    .into_iter()
                    .collect());
            }
            let value = match field.value {
                FieldValue::Length(_) => FieldValue::Length(number(args, "value")?),
                FieldValue::Angle(_) => FieldValue::Angle(number(args, "value")?.to_radians()),
                FieldValue::Number(_) => FieldValue::Number(number(args, "value")?),
                FieldValue::Slider { min, max, unit, .. } => {
                    let v = number(args, "value")?;
                    FieldValue::Slider {
                        value: if unit == kangal_core::command::Unit::Angle {
                            v.to_radians()
                        } else {
                            v
                        },
                        min,
                        max,
                        unit,
                    }
                }
                FieldValue::Integer { min, max, .. } => {
                    let v = number(args, "value")?;
                    if v.fract() != 0.0 || v.abs() > 1e15 {
                        return Err(format!("'{key}' takes a whole number ({min} to {max})"));
                    }
                    FieldValue::Integer {
                        value: v as i64,
                        min,
                        max,
                    }
                }
                FieldValue::Bool(_) => FieldValue::Bool(
                    raw.and_then(Value::as_bool)
                        .ok_or_else(|| format!("'{key}' takes true or false"))?,
                ),
                // A colour as text: "#RRGGBB", or "default" where offered.
                FieldValue::Colour {
                    rgb,
                    mixed,
                    can_default,
                    ..
                } => match raw.and_then(Value::as_str) {
                    Some("default") if can_default => FieldValue::Colour {
                        rgb,
                        default: true,
                        mixed,
                        can_default,
                    },
                    Some(text) if kangal_core::options::parse_hex(text).is_some() => {
                        FieldValue::Colour {
                            rgb: kangal_core::options::parse_hex(text).unwrap_or(rgb),
                            default: false,
                            mixed,
                            can_default,
                        }
                    }
                    _ => {
                        return Err(format!(
                            "'{key}' takes a colour as \"#RRGGBB\"{}",
                            if can_default { " or \"default\"" } else { "" }
                        ))
                    }
                },
                FieldValue::Slot { filled, .. } => match raw.and_then(Value::as_str) {
                    Some("activate") => FieldValue::Slot {
                        filled,
                        active: true,
                    },
                    Some("clear") => FieldValue::Slot {
                        filled: None,
                        active: true,
                    },
                    // The box's context menu: an absolute axis or an
                    // origin plane, without an axis system.
                    Some(text)
                        if kangal_core::reference::AbsoluteRef::from_name(text).is_some() =>
                    {
                        if let Some(what) = kangal_core::reference::AbsoluteRef::from_name(text) {
                            s.fill_slot(key, what);
                        }
                        return match s.error {
                            Some(e) => {
                                Err(format!("'{key}' did not take '{text}': {}", tr(s.lang, e)))
                            }
                            None => Ok(vec![]),
                        };
                    }
                    _ => return fill_box(s, key, raw, flag(args, "additive")?),
                },
                FieldValue::Choice { options, .. } => {
                    let found = match raw {
                        Some(Value::Number(n)) => n
                            .as_u64()
                            .map(|i| i as usize)
                            .filter(|i| *i < options.len()),
                        Some(Value::String(text)) => options
                            .iter()
                            .position(|k| *k == text || tr(s.lang, k).eq_ignore_ascii_case(text)),
                        _ => None,
                    };
                    let Some(index) = found else {
                        let names: Vec<&str> = options.iter().map(|k| tr(Lang::En, k)).collect();
                        return Err(format!(
                            "'{key}' takes one of: {} (or its index from 0)",
                            names.join(", ")
                        ));
                    };
                    FieldValue::Choice {
                        options,
                        selected: index,
                    }
                }
                // An editable text (Properties' Name): refused text is an error.
                FieldValue::Table { rows, .. }
                    if row == key && !matches!(raw, Some(Value::String(_))) =>
                {
                    let selected = match raw {
                        Some(Value::Null) => None,
                        _ => Some(integer(args, "value")? as usize),
                    };
                    FieldValue::Table { rows, selected }
                }
                // The point of a chart that is dragged: `key[#n]` = "x; y".
                FieldValue::Chart if row == key => {
                    return Err(format!(
                        "'{key}' is a chart; its handles, if it has any, are moved with \
                         '{key}[#n]' and the text \"x; y\", and one of its dots is clicked with an \
                         empty text"
                    ))
                }
                FieldValue::Edit | FieldValue::Table { .. } | FieldValue::Chart => {
                    let text = raw
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("'{key}' takes text"))?;
                    s.set_field_text(key, text);
                    return match s.error {
                        // The dialog's note says why in the reader's words
                        // (an implicit expression that does not read).
                        Some(e) => Err(refused_text(s, e)),
                        None => Ok(vec![]),
                    };
                }
                // To open or close it, as a person does, changes nothing here.
                FieldValue::Heading if matches!(raw, Some(Value::Bool(_))) => {
                    return Ok(vec![format!(
                        "'{key}' is a heading: the rows under it are set by their own keys, \
                         whether it is open or not"
                    )])
                }
                // Nothing was set, so it is an error, which names the way.
                FieldValue::Heading => {
                    return Err(format!(
                        "'{key}' is a heading: the rows under it are set by their own keys, \
                         whether it is open or not"
                    ))
                }
                FieldValue::Info(_)
                | FieldValue::Text
                | FieldValue::Count(_)
                | FieldValue::Reading { .. }
                | FieldValue::ReadingPoint { .. } => return Err(format!("'{key}' is read-only")),
                FieldValue::List { rows, .. } => match raw {
                    Some(Value::Null) => FieldValue::List {
                        rows,
                        selected: None,
                    },
                    Some(Value::String(text)) => FieldValue::List {
                        rows,
                        selected: Some(list_row_named(s, key, text)?),
                    },
                    _ => FieldValue::List {
                        rows,
                        selected: Some(integer(args, "value")? as usize),
                    },
                },
                FieldValue::Button { enabled } => {
                    if !enabled {
                        return Err(format!("the button '{key}' is not available now"));
                    }
                    let text = raw.and_then(Value::as_str).filter(|t| *t != "press");
                    let name = opt_string(args, "file_name")?;
                    return press(s, key, text, name);
                }
            };
            s.set_field(key, value);
            if s.error == Some("err_field_driven") {
                return Err(tr(s.lang, "err_field_driven").to_owned());
            }
            Ok(taken::note(s, key, &value).into_iter().collect())
        }),
        "ok" => mutate(h, s, |h, s| {
            h.files_go_to(opt_string(args, "path")?);
            if s.active_id().is_none() {
                return Err("no command is running".into());
            }
            s.ok();
            match s.error {
                // Which features, and the way for an agent.
                Some(ERR_BY_HAND) => Err(format!(
                    "{}; if the user agrees: set_field '{REPLACE_ROW}' to true, then ok",
                    refused_text(s, ERR_BY_HAND)
                )),
                Some(key) => Err(refused_text(s, key)),
                None => Ok(vec![]),
            }
        }),
        "cancel" => mutate(h, s, |_, s| {
            s.cancel();
            Ok(vec![])
        }),
        "preview" => mutate(h, s, |_, s| {
            if s.dialog().is_none() {
                return Err("no dialog is open".into());
            }
            s.preview_now();
            Ok(vec![])
        }),
        _ => return None,
    })
}
