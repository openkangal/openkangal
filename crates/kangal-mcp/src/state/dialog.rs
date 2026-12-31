// SPDX-License-Identifier: AGPL-3.0-or-later
//! The running command: its fields, parameters, tool settings and messages.

use super::*;
use kangal_core::command::readable;

/// A text to read, without the digits only a computer adds.
fn read(text: &str) -> String {
    readable(text).into_owned()
}

pub fn field_json(s: &Session, f: &Field) -> Value {
    let mut v = field_value_json(s, f);
    // What the window tells beside the row: its hover text, and how it
    // stands to its default (Options).
    let help = s.row_help(f.key);
    if !help.is_empty() {
        v["help"] = json!(help);
    }
    let note = s.row_note(f.key);
    if note.changed {
        v["changed"] = json!(true);
    }
    if note.locked {
        v["locked"] = json!(true);
    }
    // A row the dialog greys out: set_field refuses it.
    if !s.field_enabled(f.key) {
        v["enabled"] = json!(false);
    }
    // A value row: its text in the display units, and the formula that
    // drives it (parameters.md §4).
    if let Some(q) = s.field_quantity(f) {
        if let FieldValue::Length(x) | FieldValue::Angle(x) | FieldValue::Number(x) = f.value {
            v["text"] = json!(s.number_format().text(q, x));
        }
        if !matches!(f.value, FieldValue::Length(_) | FieldValue::Angle(_))
            && !q.held_in().is_empty()
        {
            v["unit"] = json!(q.held_in());
        }
        if let Some(formula) = s.field_formula(f.key) {
            v["formula"] = json!(formula);
        }
    }
    v
}

/// The parameters (user parameters with their values and formulas) and the
/// relations of the document (parameters.md).
pub fn parameters_json(s: &Session) -> Value {
    let doc = &s.cx.doc;
    let errors = doc.relation_errors();
    let error = |id: kangal_core::params::ParamId| {
        errors.iter().find(|e| e.0 == id).map(|e| e.1.text(s.lang))
    };
    let user: Vec<Value> = doc
        .state
        .parameters
        .user
        .iter()
        .map(|p| {
            let target = kangal_core::params::ParamRef::User(p.id);
            let mut row = json!({
                "id": p.id.0,
                "name": p.name,
                "kind": p.kind.base(),
                "value": param_number(p.kind, p.value),
                "text": s.held_text(&target),
            });
            put_words(&mut row, p);
            if let Some(rel) = doc.state.parameters.relation_of(&target) {
                row["formula"] = json!(doc.formula_text(&rel.formula));
                if let Some(e) = error(rel.id) {
                    row["error"] = json!(e);
                }
            }
            if !p.comment.is_empty() {
                row["comment"] = json!(p.comment);
            }
            row
        })
        .collect();
    let relations: Vec<Value> = doc
        .state
        .parameters
        .relations
        .iter()
        .map(|r| {
            let mut row = json!({
                "id": r.id.0,
                "name": r.name,
                "target": doc.param_label(&r.target),
                "formula": doc.formula_text(&r.formula),
            });
            if r.deactivated {
                row["deactivated"] = json!(true);
            }
            if let Some(e) = error(r.id) {
                row["error"] = json!(e);
            }
            row
        })
        .collect();
    json!({"user": user, "relations": relations})
}

/// What a user parameter has beside a number: the words of a text or a
/// choice as its value, the choices, whether it is important, its folder.
pub fn put_words(row: &mut Value, p: &kangal_core::params::UserParam) {
    if p.kind.is_words() {
        row["value"] = json!(p.text);
    }
    if !p.options.is_empty() {
        row["choices"] = json!(p.options);
    }
    if p.shown {
        row["important"] = json!(true);
    }
    if !p.folder.is_empty() {
        row["folder"] = json!(p.folder);
    }
}

/// A parameter's value as MCP gives numbers: mm, degrees, the number; yes or
/// no is true or false.
pub fn param_number(kind: kangal_core::params::ParamKind, v: f64) -> Value {
    match kind {
        kangal_core::params::ParamKind::Truth => json!(v != 0.0),
        kangal_core::params::ParamKind::Angle => num(v.to_degrees()),
        _ => num(v),
    }
}

/// The value of a parameter as an agent types it: mm, degrees, the number.
pub fn param_from_number(kind: kangal_core::params::ParamKind, v: f64) -> f64 {
    match kind {
        kangal_core::params::ParamKind::Angle => v.to_radians(),
        _ => v,
    }
}

fn field_value_json(s: &Session, f: &Field) -> Value {
    let label = tr(s.lang, f.key);
    match f.value {
        FieldValue::Length(v) => {
            json!({"key": f.key, "label": label, "type": "length", "value": num(v), "unit": "mm"})
        }
        FieldValue::Angle(v) => json!({
            "key": f.key, "label": label, "type": "angle", "value": num(v.to_degrees()), "unit": "deg"
        }),
        FieldValue::Bool(v) => json!({"key": f.key, "label": label, "type": "bool", "value": v}),
        // A colour (C9): "#RRGGBB"; `default` while inherited (set "default"
        // to go back where `can_default`), `mixed` when the selection differs.
        FieldValue::Colour {
            rgb,
            default,
            mixed,
            can_default,
        } => json!({
            "key": f.key, "label": label, "type": "colour",
            "value": kangal_core::options::hex(rgb), "default": default, "mixed": mixed,
            "can_default": can_default,
        }),
        // `value` repeats `filled`, so a reader that takes every row's
        // `value` sees a prefilled box too (audit T21-a).
        FieldValue::Slot { filled, active } => {
            let filled = filled.map(|p| s.pick_name(&p));
            json!({
                "key": f.key,
                "label": label,
                "type": "selection",
                "filled": filled,
                "value": filled,
                "active": active,
            })
        }
        // Read-only rows (reports such as Sketch Solving Status).
        FieldValue::Info(key) => {
            json!({"key": f.key, "label": label, "type": "info", "value": tr(s.lang, key)})
        }
        FieldValue::Count(n) => json!({"key": f.key, "label": label, "type": "count", "value": n}),
        FieldValue::Text => {
            // As stored, with a point, and not as the window turns it
            // (`Session::said`): an agent reads the same on every computer.
            let text = read(&s.field_text(f.key));
            json!({"key": f.key, "label": label, "type": "text", "value": text})
        }
        FieldValue::Number(v) => {
            json!({"key": f.key, "label": label, "type": "number", "value": num(v)})
        }
        FieldValue::Integer { value, min, max } => json!({
            "key": f.key, "label": label, "type": "integer",
            "value": value, "min": min, "max": max,
        }),
        // A value between limits (a simulation's command), mm or degrees.
        FieldValue::Slider {
            value,
            min,
            max,
            unit,
        } => {
            let shown = |v: f64| match unit {
                Unit::Angle => num(v.to_degrees()),
                _ => num(v),
            };
            json!({
                "key": f.key, "label": label, "type": "slider", "value": shown(value),
                "min": shown(min), "max": shown(max),
                "unit": if unit == Unit::Angle { "deg" } else { "mm" },
            })
        }
        // A choice from a list (a limit Type, a file format): labels in
        // `options`, their i18n keys in `keys`.
        FieldValue::Choice { options, selected } => {
            let labels: Vec<&str> = options.iter().map(|k| tr(s.lang, k)).collect();
            json!({
                "key": f.key, "label": label, "type": "choice",
                "value": labels.get(selected).copied().unwrap_or(""), "index": selected,
                "options": labels, "keys": options,
            })
        }
        // Read-only measured values, in mm / mm2 / mm3 / degrees / kg /
        // kg/m3 / kg*mm2.
        FieldValue::Reading {
            value,
            unit,
            approx,
        } => {
            let (v, unit_name) = match unit {
                Unit::Length => (value, "mm"),
                Unit::Area => (value, "mm2"),
                Unit::Volume => (value, "mm3"),
                Unit::Angle => (value.to_degrees(), "deg"),
                Unit::Mass => (value, "kg"),
                Unit::Density => (value, "kg/m3"),
                Unit::Inertia => (value, "kg*mm2"),
                Unit::Of(q) => (value, q.held_in()),
            };
            json!({
                "key": f.key, "label": label, "type": "reading", "value": num(v), "unit": unit_name,
                "approximate": approx, "text": f.value.reading_text_in(&s.options().reading_format()),
            })
        }
        FieldValue::ReadingPoint { v, approx } => json!({
            "key": f.key, "label": label, "type": "vector",
            "value": {"x": num(v[0]), "y": num(v[1]), "z": num(v[2])},
            "approximate": approx, "text": f.value.reading_text_in(&s.options().reading_format()),
        }),
        // A list to choose a row from (Sketch Analysis), and a button.
        FieldValue::List { rows, selected } => {
            let mut v = json!({
                "key": f.key,
                "label": label,
                "type": "list",
                // Of a table: the cells of its rows are parted by tabs.
                "columns": s.list_columns(f.key),
                "rows": s.list_rows(f.key).iter().map(|r| read(&s.list_row_text(r))).collect::<Vec<_>>(),
                // What the window draws before a row: chosen, good, warning, ...
                "signs": (0..rows).map(|i| s.list_sign(f.key, i).map(|m| m.key())).collect::<Vec<_>>(),
                "count": rows,
                "selected": selected,
            });
            // Rows that stand in a tree: how deep, and whether a branch is
            // open (choosing it opens or closes it).
            let levels = s.list_levels(f.key);
            if !levels.is_empty() {
                let level =
                    |l: &kangal_core::command::Level| json!({"depth": l.depth, "open": l.open});
                v["levels"] = levels.iter().map(level).collect();
            }
            v
        }
        // A table: `set_field` with the key `key[row, column]` types into a
        // cell (a row by its first cell), with the plain key it pastes rows.
        FieldValue::Table { selected, .. } => {
            let sheet = s.sheet(f.key);
            let row = |r: &kangal_core::command::SheetRow| -> Vec<String> {
                r.cells.iter().map(|c| c.text.clone()).collect()
            };
            json!({
                "key": f.key, "label": label, "type": "table", "columns": sheet.columns,
                "rows": sheet.rows.iter().map(row).collect::<Vec<_>>(), "selected": selected,
            })
        }
        FieldValue::Chart => {
            let c = s.chart(f.key);
            let line =
                |l: &kangal_core::command::Series| json!({"name": l.name, "points": l.points});
            let mut v = json!({
                "key": f.key, "label": label, "type": "chart",
                "x": c.x.title, "y": c.y.title,
                "series": c.series.iter().map(line).collect::<Vec<_>>(),
            });
            // The points that can be moved: set_field `key[#n]` with "x; y".
            let handles = s.chart_handles(f.key);
            if !handles.is_empty() {
                v["handles"] = json!(handles);
            }
            // Named points; one is clicked with set_field `key[#n]` and no text.
            let dots = s.chart_dots(f.key);
            if !dots.is_empty() {
                let dot = |d: &kangal_core::command::Dot| json!([d.name, d.at[0], d.at[1]]);
                v["dots"] = dots.iter().map(dot).collect();
            }
            v
        }
        FieldValue::Button { enabled } => {
            json!({"key": f.key, "label": label, "type": "button", "enabled": enabled})
        }
        FieldValue::Heading => json!({"key": f.key, "label": label, "type": "heading"}),
        // An editable text (a name): `set_field` takes the new text as `value`.
        FieldValue::Edit => {
            json!({"key": f.key, "label": label, "type": "edit", "value": s.field_text(f.key)})
        }
    }
}

/// The stored graphic properties of a body, feature or sketch (only what is
/// set; an absent member is inherited), or `null` when nothing is set.
pub(super) fn graphics_json(g: &kangal_core::graphics::Graphics) -> Value {
    if g.is_empty() {
        return Value::Null;
    }
    let mut out = serde_json::Map::new();
    if let Some([r, g, b]) = g.fill {
        out.insert("fill".into(), json!([r, g, b]));
    }
    if let Some(o) = g.opacity {
        out.insert("opacity".into(), json!(o));
    }
    if let Some([r, g, b]) = g.line_color {
        out.insert("line_color".into(), json!([r, g, b]));
    }
    if let Some(w) = g.line_width {
        out.insert("line_width".into(), json!(format!("{w:?}")));
    }
    if let Some(t) = g.line_type {
        out.insert("line_type".into(), json!(format!("{t:?}")));
    }
    Value::Object(out)
}

/// The value fields of the running sketch tool (what the value bar shows).
pub fn value_fields_json(s: &Session) -> Value {
    s.live_fields()
        .iter()
        .map(|f| {
            let mut v = field_json(
                s,
                &Field {
                    key: f.key,
                    value: f.value,
                },
            );
            v["locked"] = json!(f.locked);
            v
        })
        .collect()
}

/// Said of a dialog whose result is computed beside the window.
const COMPUTING: &str = "the result of these values is still being computed: can_ok and the notes \
     come with get_state, which waits for it; ok waits too";

pub fn dialog_json(s: &Session) -> Value {
    match (s.dialog(), s.active_id()) {
        (Some(fields), Some(id)) => {
            let mut v = json!({
                "command": id,
                "title": kangal_core::i18n::dialog_title(s.lang, id),
                "fields": fields.iter().map(|f| field_json(s, f)).collect::<Vec<_>>(),
                // Live preview off: the result of the values waits for `preview`.
                "live_preview": s.live_preview(),
                "preview_waiting": s.preview_waiting(),
            });
            // Would OK make the feature now (null: the command does not
            // tell before OK, or not yet), and if not, why.
            let ready = s.ok_ready().filter(|_| !s.verdict_waits());
            v["can_ok"] = json!(ready.map(|r| r.is_ok()));
            if let Some(Err(key)) = ready {
                v["why_not"] = json!(refused_text(s, key));
            }
            if s.verdict_waits() {
                v["computing"] = json!(COMPUTING);
            }
            v
        }
        _ => Value::Null,
    }
}

/// Is this the row in which a dialog says why it refuses its values, or what
/// is to be known of them? Such rows have the word in their key, one line of
/// text or a list; other rows of text are readings.
fn is_note(key: &str) -> bool {
    ["_state", "_note", "_notes", "_status"]
        .iter()
        .any(|e| key.ends_with(e))
}

/// Why the dialog refuses: the text of `e`, with what its note says beyond
/// that (which faces, what is missing).
pub fn refused_text(s: &Session, e: &'static str) -> String {
    let text = tr(s.lang, e).to_owned();
    if s.verdict_waits() {
        return text;
    }
    let mut said = Vec::new();
    for f in s.dialog().unwrap_or_default() {
        match f.value {
            _ if !is_note(f.key) => {}
            FieldValue::Text => said.push(read(&s.field_text(f.key))),
            FieldValue::List { .. } => {
                said.extend((s.list_rows(f.key).iter()).map(|r| read(&s.list_row_text(r))))
            }
            _ => {}
        }
    }
    said.retain(|t| !t.is_empty() && *t != text);
    match said.as_slice() {
        [] => text,
        // The same with the faces it is about.
        [one] if one.starts_with(&text) => one.clone(),
        _ => format!("{text}: {}", said.join("; ")),
    }
}

/// The short form of a dialog after a selection or a field change
/// (docs/design/mcp.md §4, "Short replies"): the rows that changed against
/// `before` (the dialog before the call), the note, whether OK can make the
/// feature, the active selection box and the empty ones. `None` when the
/// dialog is not the same one as before (it opened or another replaced it):
/// then the whole dialog is given.
pub fn short_dialog(before: &Value, after: &Value) -> Option<Value> {
    if before.is_null() || after.is_null() || before["command"] != after["command"] {
        return None;
    }
    let rows = |d: &Value| d["fields"].as_array().cloned().unwrap_or_default();
    let old = rows(before);
    let new = rows(after);
    let changed: Vec<&Value> = new.iter().filter(|r| !old.contains(r)).collect();
    let boxes = new.iter().filter(|r| r["type"] == "selection");
    let mut v = json!({
        "command": after["command"],
        "title": after["title"],
        "short": true,
        "changed": changed,
        "can_ok": after["can_ok"],
        "active_box": boxes.clone().find(|r| r["active"] == true).map(|r| r["key"].clone()),
        "empty_boxes": boxes.filter(|r| r["filled"].is_null()).map(|r| r["key"].clone()).collect::<Vec<_>>(),
    });
    if !after["why_not"].is_null() {
        v["why_not"] = after["why_not"].clone();
    }
    if !after["computing"].is_null() {
        v["computing"] = after["computing"].clone();
        return Some(v);
    }
    // The note row: why the values cannot make the feature, or what is odd
    // about the one they make.
    if let Some(note) = new
        .iter()
        .filter(|r| r["type"] == "text" && r["key"].as_str().is_some_and(is_note))
        .find(|r| r["value"].as_str().is_some_and(|t| !t.is_empty()))
    {
        v["note"] = note["value"].clone();
    }
    Some(v)
}

/// The settings window of the running tool (a family's modes, Profile's
/// segment type): rows like dialog fields, set with `set_field`; `more` are
/// the rows of its closed "More" section.
pub fn tool_settings_json(s: &Session) -> Value {
    match (s.tool_settings(), s.active_id()) {
        (Some(settings), Some(id)) => json!({
            "title": tr(s.lang, id),
            "fields": settings.rows.iter().map(|f| field_json(s, f)).collect::<Vec<_>>(),
            "more": settings.more.iter().map(|f| field_json(s, f)).collect::<Vec<_>>(),
            "cycle_key": kangal_core::workbench::MODE_CYCLE_KEY,
        }),
        _ => Value::Null,
    }
}

pub fn messages_json(s: &Session) -> Value {
    json!({
        "error": s.error.map(|k| tr(s.lang, k)),
        "notice": s.notice_text(),
        "question": s.question().map(|q| q.1),
        "answers": s.answers().iter().map(|a| a.0.name()).collect::<Vec<_>>(),
        "status_note": s.status_note.map(|k| tr(s.lang, k)),
        "status_text": s.status_text,
        "display_note": s.display_note.map(|k| tr(s.lang, k)),
        "macro": s.macro_message().map(|(text, ok)| json!({"text": text, "ok": ok})),
        // The signs beside the cursor of a sketch tool: what its next point
        // would be held to (after sketch_hover).
        "hints": s.hints().iter().map(|h| format!("{h:?}").to_lowercase()).collect::<Vec<_>>(),
    })
}
