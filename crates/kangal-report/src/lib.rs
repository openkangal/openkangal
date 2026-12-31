// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reports of an analysis: sections, tables, charts and pictures as one HTML file.
//!
//! The layers of an analysis each give [`Section`]s made of [`Block`]s; [`Settings`] choose units,
//! digits, order and what is left out. [`to_html`], [`to_markdown`] and [`to_csv`] write the same
//! content. Nothing here knows a kind of study. Design note: docs/design/analysis-report.md.

mod base64;
mod chart;
mod check;
mod escape;
mod model;
mod number;
mod outline;
mod picture;
mod text;
mod units;
mod value;
mod write;

pub use chart::{Axis, BarChart, BarSeries, ColourScale, LineChart, LineSeries, Reference};
pub use check::{Problem, ReportError};
pub use model::{
    Block, Column, KeyValue, Level, Note, Report, ReportInfo, Section, SectionKind, Settings, Table,
};
pub use number::Numbers;
pub use picture::{Picture, PictureFormat, PictureLabel, PictureWidth};
pub use units::{Quantity, Unit, UnitSystem};
pub use value::Value;
pub use write::{to_csv, to_html, to_markdown, Markdown, ReportFile};

#[cfg(test)]
mod tests;
