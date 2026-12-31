// SPDX-License-Identifier: AGPL-3.0-or-later
//! The writers: one HTML page, Markdown with its pictures, and CSV files.
//! Design note: docs/design/analysis-report.md.

mod csv;
mod html;
mod markdown;

pub use csv::to_csv;
pub use html::to_html;
pub use markdown::{to_markdown, Markdown};

use crate::model::{ReportInfo, Settings, Table};
use crate::number::Numbers;
use crate::outline::Outline;
use crate::text;

/// A file that belongs to a report, by its name relative to it, with `/` between folders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

fn numbers(settings: &Settings) -> Numbers {
    Numbers {
        system: settings.system,
        digits: settings.digits,
    }
}

fn title(info: &ReportInfo) -> &str {
    if info.title.trim().is_empty() {
        text::UNTITLED
    } else {
        &info.title
    }
}

/// The rows under the title: what the caller filled in, the number of warnings, and what was left
/// out, so that a shortened report says that it is one.
fn head_rows(info: &ReportInfo, outline: &Outline) -> Vec<(String, String)> {
    let fields = [
        (text::PROJECT, &info.project),
        (text::AUTHOR, &info.author),
        (text::DATE, &info.date),
    ];
    let mut rows: Vec<(String, String)> = fields
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.as_ref()?.clone())))
        .collect();
    rows.extend(info.more.iter().cloned());
    rows.retain(|(_, value)| !value.trim().is_empty());
    let count = match outline.warnings.len() {
        0 => text::NO_WARNINGS.to_string(),
        n => n.to_string(),
    };
    rows.push((text::WARNINGS.to_string(), count));
    if !outline.left_out.is_empty() {
        rows.push((text::LEFT_OUT.to_string(), outline.left_out.join(", ")));
    }
    rows
}

/// The heads of a table with their units.
fn heads(table: &Table, numbers: &Numbers) -> Vec<String> {
    let head = |c: &crate::model::Column| {
        let symbol = c.quantity.as_ref().map(|q| numbers.symbol(q));
        match symbol.filter(|s| !s.is_empty()) {
            Some(symbol) => format!("{} [{symbol}]", c.name),
            None => c.name.clone(),
        }
    };
    table.columns.iter().map(head).collect()
}

/// The text of a cell; its unit is left to the head of the column when that has one.
fn cell(
    table: &Table,
    column: usize,
    value: &crate::value::Value,
    numbers: &Numbers,
    style: crate::number::Style,
) -> String {
    value.write(numbers, table.columns[column].quantity.is_none(), style)
}
