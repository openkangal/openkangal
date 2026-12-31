// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables of a plugin: comma separated text whose first line names the
//! columns. A script gets a list of rows, each a map by those names.

use crate::names::map;
use kangal_base::csv;
use kangal_script::Value;

/// The rows of `text`; a cell that reads as a number is one.
pub(crate) fn read(text: &str) -> Result<Value, String> {
    let mut lines = rows(text).into_iter();
    let heads = lines.next().ok_or("the table is empty")?;
    let mut out = Vec::new();
    for cells in lines {
        let entries = heads.iter().zip(&cells);
        let entries = entries.map(|(head, cell)| (head.as_str(), value(cell)));
        out.push(map(entries.collect())?);
    }
    Value::list(out)
}

/// The cells of a table, line by line; empty lines and lines that begin
/// with # are left out. A cell in double quotes may hold commas.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    let lines = csv::unmarked(text).lines();
    let own: Vec<&str> = lines.filter(|l| !l.trim_start().starts_with('#')).collect();
    let found = csv::rows(&own.join("\n"), ',').rows;
    found.into_iter().map(|r| r.cells).collect()
}

fn value(cell: &str) -> Value {
    match cell.parse::<f64>() {
        Ok(n) if n.is_finite() => Value::Number(n),
        _ => Value::from(cell),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_read_by_its_heads() {
        let text = "# screws\nsize,pitch,note\nM6,1,\"plain, long\"\n\nM8,1.25,\"a \"\"b\"\"\"\n";
        let table = read(text).unwrap();
        let rows = table.as_list().unwrap();
        assert_eq!(rows.len(), 2);
        let second = rows[1].as_map().unwrap();
        assert_eq!(second["size"].as_text(), Some("M8"));
        assert_eq!(second["pitch"].as_number(), Some(1.25));
        assert_eq!(second["note"].as_text(), Some("a \"b\""));
    }
}
