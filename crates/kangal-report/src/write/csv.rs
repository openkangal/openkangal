// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables, and the values behind charts, as CSV (RFC 4180, UTF-8, decimal point, comma between).
//! Design note: docs/design/analysis-report.md.

use super::{cell, heads, numbers, ReportFile};
use crate::check::{check, ReportError};
use crate::escape;
use crate::model::{Block, Report, Settings, Table};
use crate::number::{Numbers, Style};
use crate::outline::Outline;
use crate::value::Value;

/// One file for each table (`table-1.csv`) and chart (`figure-2.csv`), with the numbers they have
/// in the report. Numbers are in the units of the settings, with ten digits.
pub fn to_csv(report: &Report, settings: &Settings) -> Result<Vec<ReportFile>, ReportError> {
    check(report, settings)?;
    let numbers = numbers(settings);
    let outline = Outline::new(report, settings);
    let items = outline.sections.iter().flat_map(|s| &s.items);
    let files = items.filter_map(|item| {
        let (kind, text) = match item.block {
            Block::Table(t) => ("table", write(t, &numbers)),
            Block::LineChart(c) => ("figure", write(&c.table(), &numbers)),
            Block::BarChart(c) => ("figure", write(&c.table(), &numbers)),
            _ => return None,
        };
        Some(ReportFile {
            name: format!("{kind}-{}.csv", item.number),
            bytes: text.into_bytes(),
        })
    });
    Ok(files.collect())
}

fn write(table: &Table, numbers: &Numbers) -> String {
    let mut out = String::new();
    let mut line = |cells: Vec<String>| {
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    };
    line(
        heads(table, numbers)
            .iter()
            .map(|h| escape::csv(h))
            .collect(),
    );
    for row in table.rows.iter().chain(&table.totals) {
        let cells = row.iter().enumerate().map(|(i, value)| {
            let text = cell(table, i, value, numbers, Style::Plain);
            // Only texts from outside can hold a formula; a number keeps its minus.
            match value {
                Value::Text(_) => escape::csv(&text),
                _ => escape::csv_plain(&text.replace('\u{a0}', " ")),
            }
        });
        line(cells.collect());
    }
    out
}
