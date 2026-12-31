// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places of a pattern read from a table (docs/design/pattern-copies.md,
//! section "Places from a table"). The header names the columns: `x` and `y`
//! (or `u` and `v`), and if wanted `angle`, `name`, `on` and sizes, each named
//! as its parameter is (`Hole.1\Diameter (mm)`). A column that is none of
//! these is a remark.

use crate::doc::Document;
use crate::params::expr::BareUnits;
use crate::params::table::{cell_value, header_name, header_unit};
use crate::params::{ParamKind, ParamRef};
use glam::DVec2;
use kangal_base::csv;

/// Places nearer to each other than this, in mm, are one.
const SAME: f64 = 1e-6;

/// A row that gives a place.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// Counted from 1 without the header.
    pub number: usize,
    pub at: DVec2,
    pub angle: f64,
    pub sizes: Vec<(ParamRef, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Read {
    pub rows: Vec<Row>,
    /// The rows that cannot be read, by number and name.
    pub refused: Vec<String>,
    /// Rows at one place: the second of each two is not made.
    pub doubles: Vec<String>,
}

enum Column {
    X,
    Y,
    Angle,
    Name,
    On,
    Size(ParamRef, ParamKind),
    Remark,
}

fn column(doc: &Document, header: &str) -> Column {
    let name = header_name(header);
    match name.to_lowercase().as_str() {
        "x" | "u" => Column::X,
        "y" | "v" => Column::Y,
        "angle" => Column::Angle,
        "name" => Column::Name,
        "on" => Column::On,
        _ => doc
            .resolve_param(name)
            .and_then(|r| {
                let kind = doc.param_value(&r)?.1;
                Some(Column::Size(r, kind))
            })
            .unwrap_or(Column::Remark),
    }
}

/// The number in a cell; a comma may be the decimal one.
fn value(header: &str, cell: &str, kind: ParamKind, separator: char) -> Option<f64> {
    if let Some(v) = csv::number(cell, separator) {
        let usual = match kind {
            ParamKind::Length => BareUnits::FORMULA.length,
            ParamKind::Angle => BareUnits::FORMULA.angle,
            // Areas, volumes, masses and forces stand in the units they are kept in.
            _ => 1.0,
        };
        return Some(v * header_unit(header).map_or(usual, |u| u.factor()));
    }
    cell_value(header, cell, kind).ok()
}

/// Is the row to be made? An empty cell is a yes.
fn on(cell: &str) -> Option<bool> {
    match cell.trim().to_lowercase().as_str() {
        "" | "1" | "on" | "yes" | "true" | "x" => Some(true),
        "0" | "off" | "no" | "false" | "-" => Some(false),
        _ => None,
    }
}

/// The places `text` gives, or the i18n key of why it gives none.
pub(super) fn read(doc: &Document, text: &str) -> Result<Read, &'static str> {
    let separator = csv::separator(text);
    let mut lines = csv::rows(text, separator).rows.into_iter();
    let header = lines.next().ok_or("err_pattern_table_empty")?.cells;
    let columns: Vec<Column> = header.iter().map(|h| column(doc, h)).collect();
    let has = |what: fn(&Column) -> bool| columns.iter().filter(|c| what(c)).count() == 1;
    if !has(|c| matches!(c, Column::X)) || !has(|c| matches!(c, Column::Y)) {
        return Err("err_pattern_table_head");
    }
    let mut out = Read::default();
    for (k, line) in lines.enumerate() {
        let number = k + 1;
        let mut row = Row {
            number,
            at: DVec2::ZERO,
            angle: 0.0,
            sizes: Vec::new(),
        };
        let mut name = String::new();
        let mut wanted = true;
        let mut good = true;
        for (c, (column, head)) in columns.iter().zip(&header).enumerate() {
            let cell = line.cells.get(c).map_or("", String::as_str);
            let mut number_of = |kind| {
                let v = value(head, cell, kind, separator);
                good &= v.is_some();
                v.unwrap_or(0.0)
            };
            match column {
                Column::X => row.at.x = number_of(ParamKind::Length),
                Column::Y => row.at.y = number_of(ParamKind::Length),
                // An empty cell leaves the angle or the size as it is.
                Column::Angle if !cell.is_empty() => row.angle = number_of(ParamKind::Angle),
                Column::Size(r, kind) if !cell.is_empty() => {
                    let v = number_of(*kind);
                    row.sizes.push((r.clone(), v));
                }
                Column::Name => name = cell.to_owned(),
                Column::On => match on(cell) {
                    Some(yes) => wanted = yes,
                    None => good = false,
                },
                Column::Angle | Column::Size(..) | Column::Remark => {}
            }
        }
        let words = if name.is_empty() {
            number.to_string()
        } else {
            format!("{number} {name}")
        };
        if !good {
            out.refused.push(words);
        } else if wanted {
            match out.rows.iter().find(|r| r.at.distance(row.at) <= SAME) {
                Some(first) => out.doubles.push(format!("{words} = {}", first.number)),
                None => out.rows.push(row),
            }
        }
    }
    if out.rows.is_empty() {
        return Err("err_pattern_table_empty");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_that_cannot_be_read_is_named_and_the_others_stay() {
        let doc = Document::new();
        let five = "x,y,name\n0,0,\n10,0,\n20,0,\n30,0,\n40,0,\n";
        assert_eq!(read(&doc, five).unwrap().rows.len(), 5);
        let four = five.replace("20,0,", "abc,0,");
        let read = read(&doc, &four).unwrap();
        assert_eq!(read.rows.len(), 4);
        assert_eq!(read.refused, ["3"]);
        // The others keep their numbers.
        assert_eq!(read.rows[2].number, 4);
    }

    #[test]
    fn units_switches_and_doubles_are_read() {
        let doc = Document::new();
        let text = "x (cm);y;angle;on\n1,5;2;90;\n1,5;2;;yes\n3;0;;off\n";
        let read = read(&doc, text).unwrap();
        assert_eq!(read.rows.len(), 1);
        assert!(read.rows[0].at.distance(DVec2::new(15.0, 2.0)) < 1e-12);
        assert!((read.rows[0].angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(read.doubles, ["2 = 1"]);
    }

    #[test]
    fn a_table_without_places_says_why() {
        let doc = Document::new();
        assert_eq!(read(&doc, "a,b\n1,2\n"), Err("err_pattern_table_head"));
        assert_eq!(read(&doc, "x,y\n"), Err("err_pattern_table_empty"));
        assert_eq!(read(&doc, ""), Err("err_pattern_table_empty"));
    }
}
