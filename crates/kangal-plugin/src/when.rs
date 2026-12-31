// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows that are there only while another row has a certain value
//! (`when` in docs/guide/plugins.md).

use crate::describe::options;
use crate::loaded::Files;
use crate::manifest::{Row, RowKind};
use crate::rows::{Described, Held};
use serde_json::Value;
use std::slice::from_ref;

/// The values of an entry of `when`: one, or a list of them.
fn values(of: &Value) -> &[Value] {
    of.as_array().map_or(from_ref(of), Vec::as_slice)
}

/// Checks `when` of every row. It names rows before it only, so no two wait
/// for each other.
pub(crate) fn check(rows: &[Row]) -> Result<(), String> {
    for (i, row) in rows.iter().enumerate() {
        for (key, wanted) in &row.when {
            let wrong = |what: String| Err(format!("row {}: {what}", row.key));
            let Some(other) = rows[..i].iter().find(|r| r.key == *key) else {
                return wrong(format!(
                    "when names {key}, and no row before it is called so"
                ));
            };
            let fits: fn(&Value) -> bool = match other.kind {
                RowKind::Check => Value::is_boolean,
                RowKind::Choice => Value::is_string,
                _ => return wrong(format!("when asks {key}, which is no check and no choice")),
            };
            let wanted = values(wanted);
            if wanted.is_empty() || !wanted.iter().all(fits) {
                return wrong(format!("when has no value that {key} can have"));
            }
        }
    }
    Ok(())
}

/// Checks the texts `when` waits for against the options, which may stand
/// in a table.
pub(crate) fn check_options(rows: &[Row], files: &Files) -> Result<(), String> {
    for row in rows {
        for (key, wanted) in &row.when {
            let choice = |r: &&Row| r.key == *key && r.kind == RowKind::Choice;
            let Some(other) = rows.iter().find(choice) else {
                continue;
            };
            let known = options(other, files)?;
            let mut texts = values(wanted).iter().filter_map(Value::as_str);
            if let Some(text) = texts.find(|t| !known.iter().any(|k| k == t)) {
                let own = &row.key;
                return Err(format!("row {own}: {key} has no option {text}"));
            }
        }
    }
    Ok(())
}

/// Which rows are there now. One that waits for a row that is not there is
/// not there either.
pub(crate) fn there(rows: &[Described], held: &[Held]) -> Vec<bool> {
    let mut out: Vec<bool> = Vec::with_capacity(rows.len());
    for d in rows {
        let holds = |(key, wanted): (&String, &Value)| {
            let Some(i) = rows[..out.len()].iter().position(|r| r.name == *key) else {
                return false;
            };
            out[i] && values(wanted).contains(&held[i].value(&rows[i]))
        };
        let there = d.row.when.iter().all(holds);
        out.push(there);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: &str = r#"[
      {"key": "holes", "label": "Holes", "kind": "check", "value": true},
      {"key": "head", "label": "Head", "kind": "choice", "options": ["flat", "sunk", "none"],
       "when": {"holes": true}},
      {"key": "deep", "label": "Depth", "kind": "length", "when": {"head": ["flat", "sunk"]}}
    ]"#;

    fn rows() -> Vec<Row> {
        serde_json::from_str(ROWS).unwrap()
    }

    #[test]
    fn a_row_is_there_while_the_other_has_its_value() {
        let rows = rows();
        check(&rows).unwrap();
        check_options(&rows, &Files::new()).unwrap();
        let described: Vec<Described> = rows
            .iter()
            .map(|r| Described::new("c", r, &Files::new()))
            .collect();
        let mut held: Vec<Held> = described.iter().map(Held::first).collect();
        assert_eq!(there(&described, &held), [true, true, true]);
        held[1] = Held::Choice(2);
        assert_eq!(there(&described, &held), [true, true, false]);
        held[1] = Held::Choice(1);
        held[0] = Held::Check(false);
        assert_eq!(there(&described, &held), [true, false, false]);
    }

    #[test]
    fn what_can_never_be_is_a_mistake() {
        let with = |from: &str, to: &str| -> String {
            let rows: Vec<Row> = serde_json::from_str(&ROWS.replace(from, to)).unwrap();
            let checked = check(&rows).and_then(|()| check_options(&rows, &Files::new()));
            checked.unwrap_err()
        };
        assert!(with("{\"holes\": true}", "{\"deep\": 1}").contains("before it"));
        assert!(with("{\"holes\": true}", "{\"holes\": \"yes\"}").contains("holes can have"));
        assert!(with("[\"flat\", \"sunk\"]}", "\"round\"}").contains("no option round"));
        assert!(with("[\"flat\", \"sunk\"]}", "[]}").contains("no value"));
    }
}
