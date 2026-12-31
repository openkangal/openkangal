// SPDX-License-Identifier: AGPL-3.0-or-later
//! Charts: their data, and their drawing as SVG that stands alone.
//! Design note: docs/design/analysis-report.md.

mod axis;
mod bars;
mod colours;
mod legend;
mod lines;
mod svg;

pub use colours::ColourScale;

#[cfg(test)]
pub(crate) use axis::Scale;

use serde::{Deserialize, Serialize};

use crate::model::{Column, Table};
use crate::number::Numbers;
use crate::text;
use crate::units::Quantity;
use crate::value::Value;

/// Colours of series, always taken in this order. The order keeps neighbours apart for readers who
/// see colours differently; a ninth series is refused, not given a colour of its own.
pub(crate) const PALETTE: [&str; 8] = [
    "#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647",
];
/// Dashes of reference lines, by which they are told apart.
pub(crate) const DASHES: [&str; 3] = ["6 4", "2 3", "10 3 2 3"];
/// The most single bars of a chart with names, and of one along a scale.
pub(crate) const MAX_BARS: usize = 80;
pub(crate) const MAX_BINS: usize = 200;

/// What an axis measures.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub label: String,
    pub quantity: Quantity,
    /// Powers of ten at equal distances; every value must be above zero.
    #[serde(default)]
    pub log: bool,
}

impl Axis {
    pub fn new(label: impl Into<String>, quantity: Quantity) -> Axis {
        Axis {
            label: label.into(),
            quantity,
            log: false,
        }
    }

    pub fn log(mut self) -> Axis {
        self.log = true;
        self
    }
}

/// Points joined in the order given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineSeries {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

/// A level to compare with, such as a limit, drawn across the chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    pub name: String,
    pub value: f64,
}

/// One or several lines over a common axis: a path, a spectrum, a convergence, a time history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineChart {
    pub caption: String,
    pub x: Axis,
    pub y: Axis,
    pub series: Vec<LineSeries>,
    #[serde(default)]
    pub references: Vec<Reference>,
}

impl LineChart {
    pub fn new(caption: impl Into<String>, x: Axis, y: Axis) -> LineChart {
        LineChart {
            caption: caption.into(),
            x,
            y,
            series: Vec::new(),
            references: Vec::new(),
        }
    }

    pub fn series(mut self, name: impl Into<String>, points: Vec<[f64; 2]>) -> LineChart {
        let name = name.into();
        self.series.push(LineSeries { name, points });
        self
    }

    pub fn reference(mut self, name: impl Into<String>, value: f64) -> LineChart {
        let name = name.into();
        self.references.push(Reference { name, value });
        self
    }

    pub(crate) fn svg(&self, numbers: &Numbers) -> String {
        lines::draw(self, numbers)
    }

    /// The values behind the picture: one column per series when all share their places, else one
    /// row per point with the name of its series.
    pub(crate) fn table(&self) -> Table {
        let x = Column::new(&self.x.label, self.x.quantity.clone());
        let mut table = Table::new(&self.caption);
        let same_places = |s: &LineSeries| {
            let first = &self.series[0].points;
            s.points.len() == first.len() && s.points.iter().zip(first).all(|(a, b)| a[0] == b[0])
        };
        let cell = |v: f64, axis: &Axis| Value::Computed(v, axis.quantity.clone());
        if self.series.iter().all(same_places) {
            table.columns.push(x);
            for s in &self.series {
                let head = series_head(&self.y, &s.name, self.series.len());
                table
                    .columns
                    .push(Column::new(head, self.y.quantity.clone()));
            }
            let places = self.series.first().map_or(0, |s| s.points.len());
            for i in 0..places {
                let mut row = vec![cell(self.series[0].points[i][0], &self.x)];
                row.extend(self.series.iter().map(|s| cell(s.points[i][1], &self.y)));
                table.rows.push(row);
            }
        } else {
            table.columns.push(Column::text(text::SERIES));
            table.columns.push(x);
            let y = Column::new(&self.y.label, self.y.quantity.clone());
            table.columns.push(y);
            for s in &self.series {
                for p in &s.points {
                    let name = Value::text(&s.name);
                    table
                        .rows
                        .push(vec![name, cell(p[0], &self.x), cell(p[1], &self.y)]);
                }
            }
        }
        table
    }
}

/// The values of one series, one for each category; `None` where there is none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarSeries {
    pub name: String,
    pub values: Vec<Option<f64>>,
}

/// Bars from zero, side by side for several series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarChart {
    pub caption: String,
    /// What the categories are.
    pub category: String,
    pub categories: Vec<String>,
    /// The axis of the values. It always starts at zero, so it cannot be logarithmic.
    pub value: Axis,
    pub series: Vec<BarSeries>,
    #[serde(default)]
    pub references: Vec<Reference>,
    /// The categories are steps of a scale (a histogram): bars stand upright and labels between
    /// others may be left out.
    #[serde(default)]
    pub bins: bool,
}

impl BarChart {
    pub fn new(
        caption: impl Into<String>,
        category: impl Into<String>,
        categories: Vec<String>,
        value: Axis,
    ) -> BarChart {
        BarChart {
            caption: caption.into(),
            category: category.into(),
            categories,
            value,
            series: Vec::new(),
            references: Vec::new(),
            bins: false,
        }
    }

    pub fn series(mut self, name: impl Into<String>, values: Vec<Option<f64>>) -> BarChart {
        let name = name.into();
        self.series.push(BarSeries { name, values });
        self
    }

    pub fn reference(mut self, name: impl Into<String>, value: f64) -> BarChart {
        let name = name.into();
        self.references.push(Reference { name, value });
        self
    }

    /// Marks the categories as steps of a scale.
    pub fn bins(mut self) -> BarChart {
        self.bins = true;
        self
    }

    pub(crate) fn svg(&self, numbers: &Numbers) -> String {
        bars::draw(self, numbers)
    }

    /// The values behind the picture.
    pub(crate) fn table(&self) -> Table {
        let mut table = Table::new(&self.caption);
        table.columns.push(Column::text(&self.category));
        for s in &self.series {
            let head = series_head(&self.value, &s.name, self.series.len());
            let column = Column::new(head, self.value.quantity.clone());
            table.columns.push(column);
        }
        for (i, category) in self.categories.iter().enumerate() {
            let mut row = vec![Value::text(category)];
            row.extend(self.series.iter().map(|s| match s.values.get(i) {
                Some(Some(v)) => bar_value(*v, &self.value.quantity),
                _ => Value::Missing,
            }));
            table.rows.push(row);
        }
        table
    }
}

/// The head of a value column: the axis alone for one series, else the series too.
fn series_head(axis: &Axis, series: &str, count: usize) -> String {
    if count == 1 || series.is_empty() {
        axis.label.clone()
    } else {
        format!("{}, {}", axis.label, series)
    }
}

/// Numbers of things stay whole numbers.
fn bar_value(v: f64, quantity: &Quantity) -> Value {
    if *quantity == Quantity::None && v >= 0.0 && v.fract() == 0.0 && v < 1e15 {
        Value::Count(v as u64)
    } else {
        Value::Computed(v, quantity.clone())
    }
}
