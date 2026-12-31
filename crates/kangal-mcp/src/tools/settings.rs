// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of Tools > Options for agents (docs/design/options.md): the
//! declared rows listed, one set or reset, all of them as a file.

use super::*;
use kangal_core::options::{self, table, Options, Row, RowKind, RowValue};

pub(super) const TOOLS: &[&str] = &[
    "get_settings",
    "set_setting",
    "export_settings",
    "import_settings",
];

pub(super) fn setting_definitions() -> Vec<Value> {
    vec![
        tool(
            "get_settings",
            "The user's settings (Tools > Options), the ones folded away as advanced too: for each its key, \
             name in the preferences, label, page, group, what it does, value, default, the values it takes, \
             whether it was changed, whether the administrator locked it and whether only the person at the window \
             changes it (person_only). Lengths are mm, angles degrees. Settings belong \
             to the user, never to a document.",
            schema(
                json!({
                    "query": {"type": "string", "description": "Only settings every word of which is in the label, help, page or choices"},
                    "changed": {"type": "boolean", "description": "Only settings that differ from their default"}
                }),
                &[],
            ),
        ),
        tool(
            "set_setting",
            "Sets one setting of Tools > Options at once (no dialog). A choice takes its name or label, a \
             colour \"#RRGGBB\", a length mm. Without a value the setting goes back to its default. The \
             window keeps the change for the next runs.",
            schema(
                json!({
                    "setting": {"type": "string", "description": "Key (\"o_length_unit\") or name (\"length_unit\") from get_settings"},
                    "value": {"type": ["string", "number", "boolean", "null"], "description": "The new value; absent or null: the default"}
                }),
                &["setting"],
            ),
        ),
        tool(
            "export_settings",
            "The user's own settings as the text of a settings file, for another computer (import_settings).",
            none(),
        ),
        tool(
            "import_settings",
            "Replaces the user's settings with those of a settings file (from export_settings). Settings the \
             administrator locked, and those only the person changes, stay. A text that is no settings file is an error and changes nothing.",
            schema(
                json!({"text": {"type": "string", "description": "The text of the file"}}),
                &["text"],
            ),
        ),
    ]
}

fn value_json(row: &Row, value: &RowValue) -> Value {
    row.write(value).unwrap_or(Value::Null)
}

fn row_json(o: &Options, row: &Row, lang: Lang) -> Value {
    let (value, default) = (o.value(row), o.default_of(row));
    let mut v = json!({
        "key": row.key,
        "setting": row.stored,
        "label": tr(lang, row.key),
        "page": tr(lang, row.page.key),
        "group": tr(lang, row.group),
        "help": table::help_text(row, lang),
        "value": value_json(row, &value),
        "text": table::value_text(o, row, &value, lang),
        "default": value_json(row, &default),
        "changed": value != default,
        "locked": o.is_locked(row),
        // Where the program connects is for the person at the window to say.
        "person_only": row.is_closed(),
        "advanced": row.advanced,
        // A setting of something that is off now (a colour not used).
        "in_use": (row.shown)(o),
    });
    match row.kind {
        RowKind::Choice { names, .. } => v["choices"] = json!(names),
        RowKind::Whole { min, max, .. } => v["range"] = json!([min, max]),
        RowKind::Length { min, max, .. }
        | RowKind::Angle { min, max, .. }
        | RowKind::Number { min, max, .. } => v["range"] = json!([min, max]),
        _ => {}
    }
    v
}

/// The value `raw` stands for: as stored, or a choice by its label.
fn read(row: &Row, raw: &Value, lang: Lang) -> Result<RowValue, String> {
    if let (RowKind::Choice { labels, .. }, Some(text)) = (row.kind, raw.as_str()) {
        let found = labels
            .iter()
            .position(|l| tr(lang, l).eq_ignore_ascii_case(text) || *l == text);
        if let Some(i) = found {
            return Ok(RowValue::Choice(i));
        }
    }
    let value = match (row.kind, raw) {
        // Out of range is an error here, not moved into the range.
        (RowKind::Whole { .. }, Value::Number(n)) => n.as_i64().map(RowValue::Whole),
        _ => row.read(raw),
    };
    let good = value.filter(|v| row.write(v).is_some());
    good.ok_or_else(|| match row.kind {
        RowKind::Choice { names, .. } => {
            format!("'{}' takes one of: {}", row.stored, names.join(", "))
        }
        RowKind::Whole { min, max, .. } => {
            format!("'{}' takes a whole number, {min} to {max}", row.stored)
        }
        RowKind::Length { min, max, .. } => {
            format!("'{}' takes a length in mm, {min} to {max}", row.stored)
        }
        RowKind::Angle { min, max, .. } => {
            format!("'{}' takes degrees, {min} to {max}", row.stored)
        }
        RowKind::Number { min, max, .. } => {
            format!("'{}' takes a number, {min} to {max}", row.stored)
        }
        RowKind::OwnColour(_) => {
            format!("'{}' takes a colour as \"#RRGGBB\", or \"own\"", row.stored)
        }
        RowKind::Colour(_) => format!("'{}' takes a colour as \"#RRGGBB\"", row.stored),
        RowKind::Text => format!("'{}' takes text", row.stored),
        RowKind::Flag(_) | RowKind::Pair { .. } => {
            format!("'{}' takes true or false", row.stored)
        }
    })
}

pub(super) fn setting_calls(s: &mut Workspace, name: &str, args: &Args) -> Option<Reply> {
    s.sync_view();
    let reply = |r: Result<Value, String>| match r {
        Ok(v) => Reply::ok(v.to_string()),
        Err(e) => Reply::error(e),
    };
    Some(reply(match name {
        "get_settings" => list(s, args),
        "set_setting" => set(s, args),
        "export_settings" => Ok(json!({"text": s.options().export()})),
        "import_settings" => string(args, "text").and_then(|text| {
            let new = s.options().import(text);
            let new = new.ok_or("the text is no settings file; nothing was changed")?;
            s.change_options(new);
            let mut out = list(s, &Args::from_iter([("changed".to_owned(), json!(true))]))?;
            out["note"] = json!("locked and person_only settings stay as they were");
            Ok(out)
        }),
        _ => return None,
    }))
}

fn list(s: &Workspace, args: &Args) -> Result<Value, String> {
    let query = opt_string(args, "query")?.unwrap_or_default();
    let changed = flag(args, "changed")?;
    let (o, lang) = (s.options(), s.lang);
    let rows: Vec<Value> = table::all()
        .into_iter()
        .filter(|r| table::matches(r, query, lang))
        .filter(|r| !changed || o.value(r) != o.default_of(r))
        .map(|r| row_json(o, r, lang))
        .collect();
    Ok(json!({ "settings": rows }))
}

fn set(s: &mut Workspace, args: &Args) -> Result<Value, String> {
    let name = string(args, "setting")?;
    let row =
        table::row(name).ok_or_else(|| format!("no setting '{name}'; get_settings lists them"))?;
    let mut o = s.options().clone();
    match args.get("value").filter(|v| !v.is_null()) {
        None if row.is_closed() => {
            return Err(tr(s.lang, options::Refused::Person.key()).to_owned())
        }
        None => o.reset_row(row),
        Some(raw) => {
            let value = read(row, raw, s.lang)?;
            o.set(row, &value)
                .map_err(|why| tr(s.lang, why.key()).to_owned())?;
        }
    }
    s.change_options(o);
    Ok(row_json(s.options(), row, s.lang))
}
