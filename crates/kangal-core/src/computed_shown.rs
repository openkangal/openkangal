// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a plugin computed, in the units and decimals of the user: the same
//! for its dialog, a file and the report of an analysis.

use crate::command::{Axis, Chart, Series};
use crate::computation::{Computed, Head, Shown, ShownCell, ShownChart, ShownTable};
use crate::plugin_result::{PluginResult, RowValue};
use crate::units::NumberFormat;
use serde_json::Value;

/// A table as people read it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    pub heads: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// `Name (mm)`.
pub fn head_text(head: &Head, f: &NumberFormat) -> String {
    match f.result_suffix(head.quantity()).trim_start() {
        "" => head.name.clone(),
        unit => format!("{} ({unit})", head.name),
    }
}

/// The value with its unit.
pub fn value_text(r: &Computed, f: &NumberFormat) -> String {
    f.result(r.head.quantity(), r.value)
}

/// What the rows of the dialog held, `key = value`, in the units of the
/// plugin; of a file its name. What was picked is of the part and left out.
pub fn given_text(of: &PluginResult) -> String {
    let value = |r: &RowValue| match (&r.file, &r.value) {
        (Some(file), _) => Some(file.clone()),
        (None, Some(Value::String(t))) => Some(t.clone()),
        (None, Some(v)) => Some(v.to_string()),
        (None, None) => None,
    };
    let rows = of.rows.iter();
    let all: Vec<String> = rows
        .filter_map(|r| Some(format!("{} = {}", r.row, value(r)?)))
        .collect();
    all.join(", ")
}

pub fn table(t: &ShownTable, f: &NumberFormat) -> Read {
    let cell = |(head, cell): (&Head, &ShownCell)| match cell {
        ShownCell::Number(v) => f.result_number(head.quantity(), *v),
        ShownCell::Text(t) => t.replace(['\t', '\n', '\r'], " "),
    };
    let row = |r: &Vec<ShownCell>| t.heads.iter().zip(r).map(cell).collect();
    Read {
        heads: t.heads.iter().map(|h| head_text(h, f)).collect(),
        rows: t.rows.iter().map(row).collect(),
    }
}

pub fn chart(c: &ShownChart, f: &NumberFormat) -> Chart {
    let axis = |a: &crate::computation::ShownAxis| Axis {
        title: head_text(&a.head, f),
        logarithmic: a.logarithmic,
    };
    let (x, y) = (c.x.head.quantity(), c.y.head.quantity());
    let line = |l: &crate::computation::ShownLine| Series {
        name: l.name.clone(),
        points: (l.points.iter())
            .map(|p| [f.to_display(x, p[0]), f.to_display(y, p[1])])
            .collect(),
    };
    Chart {
        x: axis(&c.x),
        y: axis(&c.y),
        series: c.lines.iter().map(line).collect(),
    }
}

/// All of it for a spreadsheet, in the units shown: the results, then each
/// table and each chart under its name, parted by empty lines.
pub fn csv(s: &Shown, f: &NumberFormat) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !s.results.is_empty() {
        let mut out = String::from("Result,Value,Unit\r\n");
        for r in &s.results {
            let q = r.head.quantity();
            let unit = f.result_suffix(q).trim_start();
            let value = plain(f.to_display(q, r.value));
            out += &format!("{},{value},{}\r\n", quoted(&r.head.name), quoted(unit));
        }
        parts.push(out);
    }
    for t in &s.tables {
        let heads: Vec<String> = t.heads.iter().map(|h| quoted(&head_text(h, f))).collect();
        let mut out = format!("{}\r\n{}\r\n", quoted(&t.name), heads.join(","));
        for r in &t.rows {
            let cell = |(head, cell): (&Head, &ShownCell)| match cell {
                ShownCell::Number(v) => plain(f.to_display(head.quantity(), *v)),
                ShownCell::Text(t) => quoted(t),
            };
            let cells: Vec<String> = t.heads.iter().zip(r).map(cell).collect();
            out += &format!("{}\r\n", cells.join(","));
        }
        parts.push(out);
    }
    for own in &s.charts {
        let c = chart(own, f);
        let mut out = format!("{}\r\n", quoted(&own.name));
        out += &format!("Line,{},{}\r\n", quoted(&c.x.title), quoted(&c.y.title));
        for l in &c.series {
            for p in &l.points {
                out += &format!("{},{},{}\r\n", quoted(&l.name), plain(p[0]), plain(p[1]));
            }
        }
        parts.push(out);
    }
    parts.join("\r\n")
}

/// Ten digits, a decimal point.
///
/// Decision: numbers in a file have a point, whatever sign the person chose
/// for the window. A file goes to other people and programs, and has to read
/// the same on every computer.
fn plain(v: f64) -> String {
    let digits = 9 - v.abs().max(1e-300).log10().floor() as i32;
    crate::command::number_text(v, digits.clamp(0, 15) as usize)
}

/// A text that a spreadsheet would run as a formula gets a quote mark in
/// front.
fn quoted(t: &str) -> String {
    let t = match t.starts_with(['=', '+', '-', '@']) && t.len() > 1 {
        true => format!("'{t}"),
        false => t.to_owned(),
    };
    match t.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", t.replace('"', "\"\"")),
        false => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computation::{ShownAxis, ShownLine};

    fn head(name: &str, quantity: &str) -> Head {
        Head {
            name: name.into(),
            quantity: quantity.into(),
        }
    }

    #[test]
    fn a_spreadsheet_gets_the_units_that_are_shown() {
        let f = NumberFormat::default();
        let shown = Shown {
            results: vec![Computed {
                head: head("Room", "temperature"),
                value: 293.15,
                parameter: None,
            }],
            tables: vec![ShownTable {
                name: "Walls".into(),
                heads: vec![head("Wall", ""), head("Turn", "angle")],
                rows: vec![vec![
                    ShownCell::Text("=a, b".into()),
                    ShownCell::Number(std::f64::consts::PI),
                ]],
            }],
            charts: vec![ShownChart {
                name: "Push".into(),
                x: ShownAxis {
                    head: head("Way", "length"),
                    logarithmic: false,
                },
                y: ShownAxis::default(),
                lines: vec![ShownLine {
                    name: "one".into(),
                    points: vec![[1.0, 2.5]],
                }],
            }],
        };
        let text = csv(&shown, &f);
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[1], "Room,20,\u{b0}C");
        assert_eq!(lines[3], "Walls");
        assert_eq!(lines[5], "\"'=a, b\",180");
        assert_eq!(lines[8], "Line,Way (mm),");
        assert_eq!(lines[9], "one,1,2.5");
        assert_eq!(table(&shown.tables[0], &f).rows[0][1], "180");
    }
}
