// SPDX-License-Identifier: AGPL-3.0-or-later
//! Materials and curves as rows of text, for spreadsheets
//! (docs/design/material-data.md, "Rows of text").
//!
//! Separators are commas, semicolons or tabs. With semicolons and tabs a
//! comma is a decimal comma.

use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::unit::Unit;
use crate::value::{Quality, Value};
use crate::ROOM_TEMPERATURE;
use kangal_base::csv::{self, number};

/// The columns before the values.
const FIRST: [&str; 4] = ["name", "family", "group", "description"];

/// The values every file of rows has a column for.
const COLUMNS: [Slot; 8] = [
    Slot::Density,
    Slot::Young,
    Slot::Poisson,
    Slot::Expansion,
    Slot::Yield,
    Slot::Tensile,
    Slot::Conductivity,
    Slot::HeatCapacity,
];

/// What a file of rows gave: materials, and lines that say no material with
/// the reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub materials: Vec<Material>,
    pub refused: Vec<(usize, String)>,
}

/// What a spreadsheet would run instead of showing it.
fn is_formula(text: &str) -> bool {
    text.trim_start().starts_with(['=', '+', '-', '@'])
}

/// The text of a cell without the mark [`quoted`] puts before a formula.
fn unmarked(cell: &str) -> String {
    let own = cell.strip_prefix('\'').filter(|t| is_formula(t));
    own.unwrap_or(cell).to_owned()
}

fn quoted(text: &str) -> String {
    let marked = is_formula(text).then(|| format!("'{text}"));
    let text = marked.as_deref().unwrap_or(text);
    csv::quoted(text, ',')
}

/// The slots a file about `materials` holds: the usual ones, and every other
/// one that a material has a value for.
fn columns_for(materials: &[Material]) -> Vec<Slot> {
    let given = |s: &Slot| materials.iter().any(|m| m.slot(*s).is_some());
    let further = Slot::ALL.iter().copied().filter(|s| !COLUMNS.contains(s));
    COLUMNS.into_iter().chain(further.filter(given)).collect()
}

/// The single values at room temperature, one line for each material.
pub fn write_materials(materials: &[Material]) -> String {
    let columns = columns_for(materials);
    let head = columns.iter().map(|s| {
        let unit = s.usual_unit();
        match unit {
            Unit::One => s.code().to_owned(),
            _ => format!("{} [{}]", s.code(), unit.text()),
        }
    });
    let head: Vec<String> = FIRST.iter().map(|f| (*f).to_owned()).chain(head).collect();
    let mut out = head.join(",") + "\n";
    for m in materials {
        let first = [&m.name, m.family.label(), &m.group, &m.description].map(quoted);
        let values = columns.iter().map(|s| {
            let value = m
                .slot(*s)
                .and_then(|v| v.in_unit_at(ROOM_TEMPERATURE, s.usual_unit()).ok());
            value.map_or_else(String::new, |v| v.to_string())
        });
        let line: Vec<String> = first.into_iter().chain(values).collect();
        out += &(line.join(",") + "\n");
    }
    out
}

/// What a column holds.
enum Column {
    Text(usize),
    Slot(Slot, Unit),
    Unknown,
}

fn column(head: &str) -> Column {
    if let Some(i) = FIRST.iter().position(|f| f.eq_ignore_ascii_case(head)) {
        return Column::Text(i);
    }
    let (name, unit) = match head.split_once('[') {
        Some((name, unit)) => (name, Some(unit.trim_end().trim_end_matches(']'))),
        None => (head, None),
    };
    let Some(slot) = Slot::parse(name) else {
        return Column::Unknown;
    };
    match unit {
        None => Column::Slot(slot, slot.usual_unit()),
        Some(text) => match Unit::parse(text) {
            Some(unit) if unit.dimension() == slot.dimension() => Column::Slot(slot, unit),
            _ => Column::Unknown,
        },
    }
}

/// Reads a file of rows. The first line names the columns; those it does not
/// know are left out. `None`: no column is a name.
pub fn read_materials(text: &str, source: &str) -> Option<Rows> {
    let separator = csv::separator(text);
    let found = csv::rows(text, separator);
    let mut rows = found.rows.into_iter();
    let head: Vec<Column> = rows.next()?.cells.iter().map(|h| column(h)).collect();
    if !head.iter().any(|c| matches!(c, Column::Text(0))) {
        return None;
    }
    let mut out = Rows::default();
    for row in rows {
        match read_row(&head, &row.cells, separator, source) {
            Ok(m) => out.materials.push(m),
            Err(why) => out.refused.push((row.line, why)),
        }
    }
    if let Some(line) = found.open_quote {
        out.refused.push((line, "a quote is not closed".into()));
    }
    Some(out)
}

fn read_row(
    head: &[Column],
    cells: &[String],
    separator: char,
    source: &str,
) -> Result<Material, String> {
    let mut m = Material::new("", Family::Other);
    for (column, cell) in head.iter().zip(cells).filter(|(_, c)| !c.is_empty()) {
        match column {
            Column::Text(0) => m.name = unmarked(cell),
            Column::Text(1) => {
                let family = Family::ALL
                    .into_iter()
                    .find(|f| f.label().eq_ignore_ascii_case(cell));
                m.family = family.ok_or_else(|| format!("no family {cell}"))?;
            }
            Column::Text(2) => m.group = unmarked(cell),
            Column::Text(_) => m.description = unmarked(cell),
            Column::Slot(slot, unit) => {
                let v = number(cell, separator)
                    .ok_or_else(|| format!("{}: {cell} is no number", slot.label()))?;
                let value = Value::constant(v, *unit).sourced(Quality::User, source);
                m.set_slot(*slot, Some(value))
                    .map_err(|e| format!("{}: {e}", slot.label()))?;
            }
            Column::Unknown => {}
        }
    }
    match m.first_error() {
        Some(e) => Err(e.to_string()),
        None => Ok(m),
    }
}

/// Points as two columns under their names.
pub fn write_points(names: [&str; 2], points: &[[f64; 2]]) -> String {
    let mut out = names.map(quoted).join(",") + "\n";
    for [x, y] in points {
        out += &format!("{x},{y}\n");
    }
    out
}

/// Reads two columns of numbers; a first line without numbers is a heading.
/// Spaces separate too when nothing else does. The error is the number of the
/// line that says no point.
pub fn read_points(text: &str) -> Result<Vec<[f64; 2]>, usize> {
    let separator = csv::separator(text);
    let mut out = Vec::new();
    for csv::Row { line, mut cells } in csv::rows(text, separator).rows {
        if let [one] = cells.as_slice() {
            cells = one.split_whitespace().map(str::to_owned).collect();
        }
        let numbers: Vec<Option<f64>> = cells.iter().map(|c| number(c, separator)).collect();
        match numbers[..] {
            [Some(x), Some(y), ..] => out.push([x, y]),
            _ if out.is_empty() && numbers.iter().all(Option::is_none) => {}
            _ => return Err(line),
        }
    }
    Ok(out)
}
