// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every English text this crate writes by itself, in one place.
//! Design note: docs/design/analysis-report.md.

use crate::check::Problem;
use crate::model::{Level, SectionKind};

/// Language of the texts here, for the head of the page.
pub(crate) const LANGUAGE: &str = "en";
pub(crate) const GENERATOR: &str = kangal_name::SHOWN;
pub(crate) const UNTITLED: &str = "Analysis report";
pub(crate) const CONTENTS: &str = "Contents";
pub(crate) const PROJECT: &str = "Project";
pub(crate) const AUTHOR: &str = "Author";
pub(crate) const DATE: &str = "Date";
pub(crate) const WARNINGS: &str = "Warnings";
pub(crate) const NO_WARNINGS: &str = "none";
pub(crate) const LEFT_OUT: &str = "Sections left out";
pub(crate) const EMPTY_SECTION: &str = "Nothing to report.";
pub(crate) const MISSING: &str = "–";
pub(crate) const SERIES: &str = "Series";
pub(crate) const VALUES: &str = "Values";
pub(crate) const TABLE: &str = "Table";
pub(crate) const FIGURE: &str = "Figure";
/// Heads of the name and value columns, which Markdown demands.
pub(crate) const NAME: &str = "Name";
pub(crate) const VALUE: &str = "Value";
pub(crate) const NOTE: &str = "Note";

pub(crate) fn section_title(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Summary => "Summary",
        SectionKind::Geometry => "Geometry",
        SectionKind::Materials => "Materials",
        SectionKind::Mesh => "Mesh",
        SectionKind::Connections => "Connections",
        SectionKind::Conditions => "Loads and conditions",
        SectionKind::Results => "Results",
        SectionKind::Reactions => "Reactions and balance",
        SectionKind::Other => "Other",
        SectionKind::Warnings => WARNINGS,
        SectionKind::Appendix => "Appendix",
    }
}

pub(crate) fn level(level: Level) -> &'static str {
    match level {
        Level::Note => "Note",
        Level::Warning => "Warning",
        Level::Critical => "Critical",
    }
}

/// Where a gathered warning was given.
pub(crate) fn from_section(number: Option<usize>, title: &str) -> String {
    match number {
        Some(n) => format!("Section {n}, {title}"),
        None => format!("{title} (section left out)"),
    }
}

pub(crate) fn problem(p: &Problem) -> String {
    match p {
        Problem::BadNumber { item } => {
            format!("\"{item}\" holds a value that is not a usable number")
        }
        Problem::NoColumns { item } => format!("table \"{item}\" has no columns"),
        Problem::RowLength {
            item,
            row,
            cells,
            columns,
        } => format!("row {row} of table \"{item}\" has {cells} cells for {columns} columns"),
        Problem::WrongQuantity { item, row, column } => format!(
            "row {row} of table \"{item}\" has a value in column \"{column}\" that is not of the \
             quantity of the column"
        ),
        Problem::NoData { item } => format!("chart \"{item}\" has no values"),
        Problem::TooManySeries { item, count, most } => format!(
            "chart \"{item}\" has {count} series and at most {most} can be told apart; split it"
        ),
        Problem::TooManyReferences { item, count, most } => format!(
            "chart \"{item}\" has {count} reference lines and at most {most} can be told apart"
        ),
        Problem::TooManyBars { item, count, most } => {
            format!("chart \"{item}\" has {count} bars and at most {most} fit; use a table")
        }
        Problem::BarCount {
            item,
            series,
            values,
            categories,
        } => format!(
            "series \"{series}\" of chart \"{item}\" has {values} values for {categories} \
             categories"
        ),
        Problem::LogNotPositive { item } => {
            format!("chart \"{item}\" has a logarithmic axis and a value that is not above zero")
        }
        Problem::LogBars { item } => {
            format!("chart \"{item}\" has bars, which start at zero, on a logarithmic axis")
        }
        Problem::NotAPicture { item } => {
            format!("picture \"{item}\" is neither a PNG nor a JPEG file")
        }
        Problem::ScaleOrder { item } => {
            format!("colour scale \"{item}\" has its lowest value above its highest")
        }
        Problem::ScaleColours { item } => {
            format!("colour scale \"{item}\" needs two colours or more and 1 to 256 bands")
        }
    }
}

pub(crate) fn digits(given: usize) -> String {
    format!("{given} significant digits were asked for; 2 to 9 are possible")
}

pub(crate) fn section_id(id: &str) -> String {
    format!("the section id \"{id}\" is empty or used twice")
}

pub(crate) fn in_section(title: &str, problem: &str) -> String {
    format!("section \"{title}\": {problem}")
}
