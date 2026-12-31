// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refuses a report that would show a doubtful number or an unreadable chart, and says where.
//! Design note: docs/design/analysis-report.md.

use std::collections::BTreeSet;
use std::fmt;

use crate::chart::{
    Axis, BarChart, ColourScale, LineChart, Reference, DASHES, MAX_BARS, MAX_BINS, PALETTE,
};
use crate::escape::slug;
use crate::model::{Block, Report, Section, Settings, Table};
use crate::picture::PictureFormat;
use crate::text;
use crate::units::UnitSystem;
use crate::value::Value;

/// Beyond this a number is taken for the result of a failed computation.
const LARGEST: f64 = 1e100;

/// Why no report was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportError {
    Digits {
        given: usize,
    },
    /// Empty, or the same as that of another section.
    SectionId {
        id: String,
    },
    Block {
        section: String,
        problem: Problem,
    },
}

/// What is wrong with a block; `item` is its caption or name, rows count from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    BadNumber {
        item: String,
    },
    NoColumns {
        item: String,
    },
    RowLength {
        item: String,
        row: usize,
        cells: usize,
        columns: usize,
    },
    WrongQuantity {
        item: String,
        row: usize,
        column: String,
    },
    NoData {
        item: String,
    },
    TooManySeries {
        item: String,
        count: usize,
        most: usize,
    },
    TooManyReferences {
        item: String,
        count: usize,
        most: usize,
    },
    TooManyBars {
        item: String,
        count: usize,
        most: usize,
    },
    BarCount {
        item: String,
        series: String,
        values: usize,
        categories: usize,
    },
    LogNotPositive {
        item: String,
    },
    LogBars {
        item: String,
    },
    NotAPicture {
        item: String,
    },
    ScaleOrder {
        item: String,
    },
    ScaleColours {
        item: String,
    },
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ReportError::Digits { given } => f.write_str(&text::digits(*given)),
            ReportError::SectionId { id } => f.write_str(&text::section_id(id)),
            ReportError::Block { section, problem } => {
                f.write_str(&text::in_section(section, &text::problem(problem)))
            }
        }
    }
}

impl std::error::Error for ReportError {}

/// Checks the settings and every section, also those left out.
pub(crate) fn check(report: &Report, settings: &Settings) -> Result<(), ReportError> {
    if !(2..=9).contains(&settings.digits) {
        let given = settings.digits;
        return Err(ReportError::Digits { given });
    }
    let mut ids = BTreeSet::new();
    for section in &report.sections {
        let anchor = slug(&section.id);
        if anchor.is_empty() || !ids.insert(anchor) {
            let id = section.id.clone();
            return Err(ReportError::SectionId { id });
        }
        blocks(section, settings.system).map_err(|problem| ReportError::Block {
            section: section.title.clone(),
            problem,
        })?;
    }
    Ok(())
}

fn blocks(section: &Section, system: UnitSystem) -> Result<(), Problem> {
    for block in &section.blocks {
        match block {
            Block::Heading(_) | Block::Text(_) | Block::List(_) | Block::Note(_) => {}
            Block::KeyValues(rows) => {
                for row in rows {
                    value(&row.name, &row.value)?;
                }
            }
            Block::Table(t) => table(t)?,
            Block::LineChart(c) => line_chart(c, system)?,
            Block::BarChart(c) => bar_chart(c)?,
            Block::Picture(p) => {
                if PictureFormat::of(&p.bytes).is_none() {
                    let item = p.caption.clone();
                    return Err(Problem::NotAPicture { item });
                }
                if let Some(s) = &p.scale {
                    scale(s)?;
                }
                for x in p.labels.iter().flat_map(|l| l.at) {
                    number(&p.caption, x)?;
                }
            }
            Block::ColourScale(s) => scale(s)?,
        }
    }
    Ok(())
}

fn number(item: &str, x: f64) -> Result<(), Problem> {
    if x.is_finite() && x.abs() <= LARGEST {
        Ok(())
    } else {
        let item = item.to_string();
        Err(Problem::BadNumber { item })
    }
}

fn value(item: &str, value: &Value) -> Result<(), Problem> {
    value.numbers().iter().try_for_each(|x| number(item, *x))
}

fn table(t: &Table) -> Result<(), Problem> {
    let item = || t.caption.clone();
    if t.columns.is_empty() {
        return Err(Problem::NoColumns { item: item() });
    }
    for (i, row) in t.rows.iter().chain(&t.totals).enumerate() {
        if row.len() != t.columns.len() {
            return Err(Problem::RowLength {
                item: item(),
                row: i + 1,
                cells: row.len(),
                columns: t.columns.len(),
            });
        }
        for (cell, column) in row.iter().zip(&t.columns) {
            value(&t.caption, cell)?;
            // The head names one unit, so a number of another quantity would be misread.
            let fits = match (&column.quantity, cell) {
                (None, _) | (_, Value::Text(_) | Value::Missing) => true,
                (Some(q), _) => cell.quantity() == Some(q),
            };
            if !fits {
                return Err(Problem::WrongQuantity {
                    item: item(),
                    row: i + 1,
                    column: column.name.clone(),
                });
            }
        }
    }
    Ok(())
}

fn series_count(item: &str, count: usize, references: &[Reference]) -> Result<(), Problem> {
    let item = || item.to_string();
    if count == 0 {
        return Err(Problem::NoData { item: item() });
    }
    if count > PALETTE.len() {
        return Err(Problem::TooManySeries {
            item: item(),
            count,
            most: PALETTE.len(),
        });
    }
    if references.len() > DASHES.len() {
        return Err(Problem::TooManyReferences {
            item: item(),
            count: references.len(),
            most: DASHES.len(),
        });
    }
    Ok(())
}

/// `system`: a logarithmic axis shows the numbers of its unit, and 200 K are
/// below zero in °C.
fn on_axis(item: &str, axis: &Axis, system: UnitSystem, x: f64) -> Result<(), Problem> {
    number(item, x)?;
    let shown = axis.quantity.unit(system).show(x);
    if axis.log && (x <= 0.0 || shown <= 0.0) {
        let item = item.to_string();
        return Err(Problem::LogNotPositive { item });
    }
    Ok(())
}

fn line_chart(chart: &LineChart, system: UnitSystem) -> Result<(), Problem> {
    let item = &chart.caption;
    series_count(item, chart.series.len(), &chart.references)?;
    for s in &chart.series {
        if s.points.is_empty() {
            return Err(Problem::NoData { item: item.clone() });
        }
        for p in &s.points {
            on_axis(item, &chart.x, system, p[0])?;
            on_axis(item, &chart.y, system, p[1])?;
        }
    }
    let levels = &chart.references;
    levels
        .iter()
        .try_for_each(|r| on_axis(item, &chart.y, system, r.value))
}

fn bar_chart(chart: &BarChart) -> Result<(), Problem> {
    let item = || chart.caption.clone();
    if chart.value.log {
        return Err(Problem::LogBars { item: item() });
    }
    series_count(&chart.caption, chart.series.len(), &chart.references)?;
    let categories = chart.categories.len();
    if categories == 0 {
        return Err(Problem::NoData { item: item() });
    }
    let count = categories * chart.series.len();
    let most = if chart.bins { MAX_BINS } else { MAX_BARS };
    if count > most {
        let item = item();
        return Err(Problem::TooManyBars { item, count, most });
    }
    for s in &chart.series {
        if s.values.len() != categories {
            return Err(Problem::BarCount {
                item: item(),
                series: s.name.clone(),
                values: s.values.len(),
                categories,
            });
        }
        for v in s.values.iter().flatten() {
            number(&chart.caption, *v)?;
        }
    }
    let levels = &chart.references;
    levels
        .iter()
        .try_for_each(|r| number(&chart.caption, r.value))
}

fn scale(s: &ColourScale) -> Result<(), Problem> {
    number(&s.label, s.min)?;
    number(&s.label, s.max)?;
    let item = s.label.clone();
    if s.min > s.max {
        return Err(Problem::ScaleOrder { item });
    }
    if s.colours.len() < 2 || s.bands.is_some_and(|n| !(1..=256).contains(&n)) {
        return Err(Problem::ScaleColours { item });
    }
    Ok(())
}
