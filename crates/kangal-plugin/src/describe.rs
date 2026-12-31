// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads and checks the description of a plugin. Everything that could
//! disturb the program's own tables is refused here, with words for the one
//! who writes the plugin.

use crate::loaded::Files;
use crate::manifest::{Block, Command, Manifest, May, PortKind, Row, RowKind, VERSION};
use kangal_core::name::key::PLUGIN as KEY;
use kangal_core::units::Quantity;
use serde_json::Value;

/// Reads `plugin.json`; the error says what is wrong.
pub(crate) fn read(text: &str) -> Result<Manifest, String> {
    let text = text.trim_start_matches('\u{feff}');
    let any: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let version = any.get(KEY).and_then(Value::as_u64);
    match version {
        None => return Err(format!("it has no entry {KEY} with a version")),
        Some(v) if v > u64::from(VERSION) => {
            return Err(format!(
                "its description is of version {v}; this program reads up to {VERSION}"
            ))
        }
        Some(_) => {}
    }
    let m: Manifest = serde_json::from_value(any).map_err(|e| e.to_string())?;
    word(&m.id, "the id of the plugin")?;
    filled(&m.name, "name")?;
    if !m.needs.is_empty() {
        let own = kangal_core::version::NUMBER;
        if !has(own, &m.needs).ok_or("needs is no version like 0.1.1")? {
            return Err(format!("it needs version {} of the program", m.needs));
        }
    }
    for file in m.files() {
        inside(file)?;
    }
    unlike(m.commands.iter().map(|c| c.id.as_str()), "commands")?;
    unlike(m.blocks.iter().map(|b| b.id.as_str()), "blocks")?;
    for c in &m.commands {
        command(&m, c).map_err(|e| format!("command {}: {e}", c.id))?;
    }
    for b in &m.blocks {
        block(b).map_err(|e| format!("block {}: {e}", b.id))?;
    }
    Ok(m)
}

/// Checks what needs the files: the scripts and the tables of choices.
pub(crate) fn check_files(m: &Manifest, files: &Files) -> Result<(), String> {
    let shared = shared(m, files)?;
    for c in &m.commands {
        if c.program.is_empty() {
            kangal_macro::check_shared(text_of(files, &c.script)?, &shared)
                .map_err(|e| format!("{}: {e}", c.script))?;
        }
        crate::when::check_options(&c.rows, files).map_err(|e| format!("command {}: {e}", c.id))?;
        for row in c.rows.iter().filter(|r| r.kind == RowKind::Choice) {
            if options(row, files)?.is_empty() {
                return Err(format!("command {}: {} has no options", c.id, row.key));
            }
        }
    }
    for b in &m.blocks {
        crate::block_script::check(text_of(files, &b.script)?, &shared)
            .map_err(|e| format!("{}: {e}", b.script))?;
    }
    Ok(())
}

/// The files of functions the scripts of the plugin share: name and text.
pub(crate) fn shared<'f>(
    m: &'f Manifest,
    files: &'f Files,
) -> Result<Vec<(&'f str, &'f str)>, String> {
    let names = m.shared.iter();
    names
        .map(|name| Ok((name.as_str(), text_of(files, name)?)))
        .collect()
}

pub(crate) fn text_of<'f>(files: &'f Files, name: &str) -> Result<&'f str, String> {
    let text = files.get(name).map(String::as_str);
    text.ok_or_else(|| format!("the file {name} is missing"))
}

/// The options of a choice: as they stand, or a column of a table.
pub(crate) fn options(row: &Row, files: &Files) -> Result<Vec<String>, String> {
    let Some((table, column)) = &row.from else {
        return Ok(row.options.clone());
    };
    let rows = kangal_macro::table_rows(text_of(files, table)?);
    let mut rows = rows.into_iter();
    let heads = rows.next().unwrap_or_default();
    let at = heads.iter().position(|h| h == column);
    let at = at.ok_or_else(|| format!("{table} has no column {column}"))?;
    Ok(rows.filter_map(|r| r.get(at).cloned()).collect())
}

fn command(m: &Manifest, c: &Command) -> Result<(), String> {
    word(&c.id, "its id")?;
    filled(&c.name, "name")?;
    filled(&c.help, "help")?;
    unlike(c.rows.iter().map(|r| r.key.as_str()), "rows")?;
    match (c.program.first(), c.script.is_empty()) {
        (None, false) => {}
        (Some(program), true) => {
            if !m.may.contains(&May::RunProgram) {
                return Err("a program needs \"run_program\" under \"may\"".into());
            }
            // A program by its name, or one in the folder: no path elsewhere.
            inside(program)?;
        }
        _ => return Err("it has a \"script\" or a \"program\", one of them".into()),
    }
    if c.computes && !c.program.is_empty() {
        return Err("a program makes shapes; only a script \"computes\"".into());
    }
    for r in &c.rows {
        word(&r.key, "the key of a row")?;
        filled(&r.label, "label")?;
        let wrong = |what: &str| Err(format!("row {}: {what}", r.key));
        let first = match r.kind {
            RowKind::Length | RowKind::Angle | RowKind::Number | RowKind::Whole => {
                r.value.is_number() || r.value.is_null()
            }
            RowKind::Check => r.value.is_boolean() || r.value.is_null(),
            RowKind::Choice | RowKind::Text => r.value.is_string() || r.value.is_null(),
            RowKind::Pick | RowKind::File | RowKind::Heading => r.value.is_null(),
        };
        if !first {
            return wrong("its value does not fit its kind");
        }
        if r.least
            .zip(r.most)
            .is_some_and(|(least, most)| least > most)
        {
            return wrong("least is more than most");
        }
        if let Err(why) = quantity(r) {
            return wrong(&why);
        }
        if r.many && r.kind != RowKind::Pick {
            return wrong("only a pick takes many");
        }
        match r.kind {
            RowKind::Pick if r.takes.is_none() => return wrong("a pick says what it takes"),
            RowKind::Choice => {
                if let Some((table, _)) = &r.from {
                    if !m.tables.contains(table) {
                        return wrong("its table is not one of the plugin's tables");
                    }
                }
            }
            _ => {}
        }
    }
    crate::when::check(&c.rows)
}

/// What a row for numbers measures; lengths and angles have kinds of their
/// own.
pub(crate) fn quantity(r: &Row) -> Result<Option<Quantity>, String> {
    let Some(key) = &r.quantity else {
        return Ok(None);
    };
    if r.kind != RowKind::Number {
        return Err("only a number has a quantity".into());
    }
    match Quantity::from_key(key) {
        Some(Quantity::Length | Quantity::Angle) => {
            Err(format!("write \"kind\": \"{key}\" without a quantity"))
        }
        Some(q) => Ok(Some(q)),
        None => {
            let all: Vec<&str> = Quantity::keys().collect();
            Err(format!(
                "there is no quantity {key}; there are {}",
                all.join(", ")
            ))
        }
    }
}

fn block(b: &Block) -> Result<(), String> {
    word(&b.id, "its id")?;
    filled(&b.title, "title")?;
    filled(&b.summary, "summary")?;
    if b.version == 0 {
        return Err("versions count from 1".into());
    }
    if b.outputs.is_empty() {
        return Err("it has no output".into());
    }
    unlike(b.inputs.iter().map(|p| p.name.as_str()), "inputs")?;
    unlike(b.outputs.iter().map(|p| p.name.as_str()), "outputs")?;
    for p in b.inputs.iter().chain(&b.outputs) {
        word(&p.name, "the name of a port")?;
        let fits = match p.kind {
            PortKind::Number => p.value.is_number(),
            PortKind::Integer => p.value.is_i64(),
            PortKind::Bool => p.value.is_boolean(),
            PortKind::Text => p.value.is_string(),
            PortKind::Point | PortKind::Vector => triple(&p.value).is_some(),
        };
        if !fits && !p.value.is_null() {
            return Err(format!("port {}: its value does not fit its kind", p.name));
        }
    }
    Ok(())
}

pub(crate) fn triple(value: &Value) -> Option<[f64; 3]> {
    let list = value.as_array().filter(|l| l.len() == 3)?;
    let mut out = [0.0; 3];
    for (to, from) in out.iter_mut().zip(list) {
        *to = from.as_f64()?;
    }
    Some(out)
}

/// An id that cannot be mixed up with another when both are joined.
fn word(id: &str, what: &str) -> Result<(), String> {
    let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    let good = (1..=40).contains(&id.len())
        && id.chars().all(letters)
        && !id.contains("__")
        && !id.starts_with('_')
        && !id.ends_with('_');
    if good {
        return Ok(());
    }
    Err(format!(
        "{what}, '{id}', is not made of small letters, digits and single _ between them"
    ))
}

fn filled(text: &str, what: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{what} is empty"));
    }
    Ok(())
}

fn unlike<'a>(names: impl Iterator<Item = &'a str>, what: &str) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!("{name} stands twice among the {what}"));
        }
    }
    Ok(())
}

/// A file name that stays in the plugin's folder.
pub(crate) fn inside(file: &str) -> Result<(), String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-/".contains(c);
    let parts = |p: &str| !p.is_empty() && !p.starts_with('.');
    if !file.is_empty() && file.chars().all(plain) && file.split('/').all(parts) {
        return Ok(());
    }
    Err(format!(
        "'{file}' is no name of a file in the plugin's folder"
    ))
}

/// Has the program of version `own` what came with version `needs`? A candidate
/// has what its release will have, unless a later candidate is asked for.
/// `None`: `needs` is no version. `0.2` is `0.2.0`.
fn has(own: &str, needs: &str) -> Option<bool> {
    let dots = needs.matches('.').count();
    let filled = match needs.contains('-') {
        true => needs.to_owned(),
        false => format!("{needs}{}", ".0".repeat(2usize.saturating_sub(dots))),
    };
    let needs = kangal_core::version::parse(&filled)?;
    // A program whose own version cannot be read has nothing new for sure.
    let Some(own) = kangal_core::version::parse(own) else {
        return Some(false);
    };
    let order = |p: &kangal_core::version::Parts| (p.major, p.minor, p.patch);
    let last = |rc: Option<u64>| rc.unwrap_or(u64::MAX);
    Some(match order(&own).cmp(&order(&needs)) {
        std::cmp::Ordering::Equal => needs.rc.is_none() || last(own.rc) >= last(needs.rc),
        other => other.is_gt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAST: &str = r#"{"openkangal_plugin": 1, "id": "a", "name": "A", "version": "1"}"#;

    #[test]
    fn the_least_description_is_read() {
        assert_eq!(read(LEAST).unwrap().name, "A");
    }

    #[test]
    fn what_does_not_fit_is_refused_in_words() {
        let with = |entry: &str| read(&LEAST.replace("\"version\": \"1\"", entry)).unwrap_err();
        assert!(read("{}").unwrap_err().contains("openkangal_plugin"));
        let newer = LEAST.replace("plugin\": 1", "plugin\": 9");
        assert!(read(&newer).unwrap_err().contains("version 9"));
        assert!(with(r#""version": "1", "needs": "99.0""#).contains("99.0"));
        assert!(with(r#""version": "1", "may": ["fly"]"#).contains("fly"));
        assert!(with(r#""version": "1", "wings": 2"#).contains("wings"));
        assert!(with(r#""version": "1", "tables": ["../x.csv"]"#).contains("../x.csv"));
        let id = LEAST.replace("\"id\": \"a\"", "\"id\": \"a__b\"");
        assert!(read(&id).is_err());
    }

    #[test]
    fn a_row_measures_what_the_program_knows() {
        let with = |row: &str| {
            let command = format!(
                r#""version": "1", "commands": [{{"id": "a", "name": "A", "help": "A.",
                "script": "a.txt", "computes": true,
                "rows": [{{"key": "a", "label": "A", {row}}}]}}]"#
            );
            read(&LEAST.replace("\"version\": \"1\"", &command))
        };
        let good = with(r#""kind": "number", "quantity": "pressure""#).unwrap();
        let row = &good.commands[0].rows[0];
        assert_eq!(quantity(row), Ok(Some(Quantity::Pressure)));
        for (row, why) in [
            (r#""kind": "number", "quantity": "furlong""#, "pressure"),
            (r#""kind": "number", "quantity": "length""#, "kind"),
            (r#""kind": "whole", "quantity": "power""#, "only a number"),
        ] {
            let said = with(row).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }

    #[test]
    fn a_plugin_for_a_later_version_is_refused_by_candidates_too() {
        for (own, needs, good) in [
            ("0.1.1", "0.1.1", true),
            ("0.1.1", "0.1", true),
            ("0.1.1", "0.2", false),
            ("0.1.1-rc.1", "99.0.0", false),
            ("0.1.1-rc.1", "0.1.1", true),
            ("0.1.1-rc.1", "0.1.0", true),
            ("0.1.1-rc.1", "0.1.1-rc.2", false),
            ("0.1.1-rc.3", "0.1.1-rc.2", true),
            ("0.1.1", "0.1.1-rc.2", true),
            ("1.0.0", "0.9.9", true),
            ("odd", "0.1.0", false),
        ] {
            assert_eq!(has(own, needs), Some(good), "{own} {needs}");
        }
        for odd in ["new", "1.2.3.4", "1.2-beta", "1..2", ""] {
            assert_eq!(has("0.1.1", odd), None, "{odd}");
        }
    }

    #[test]
    fn a_file_name_stays_in_the_folder() {
        for good in ["a.csv", "tables/a-b.csv"] {
            assert!(inside(good).is_ok(), "{good}");
        }
        for bad in [
            "", "/a", "a//b", "../a", "a/../b", "c:/a", "a\\b", ".hidden",
        ] {
            assert!(inside(bad).is_err(), "{bad}");
        }
    }
}
