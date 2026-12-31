// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value over two variables, such as a yield stress over strain and
//! temperature or over strain and speed, with its slopes for a law that needs
//! them (docs/design/material-data.md, "Values over two variables").

use crate::error::DataError;
use crate::table::line;
use serde::{Deserialize, Serialize};

/// What holds beside the grid. Values are never carried on in a straight line
/// there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Beside {
    /// No value: asking is an error.
    #[default]
    Refuse,
    /// The value at the nearest edge.
    Hold,
}

/// How a grid is given and stored; [`Grid`] is one that was checked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridData {
    /// Rising.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// For each `x` the values at every `y`.
    pub values: Vec<Vec<f64>>,
    #[serde(default)]
    pub beside: Beside,
    /// Between two `y` the value runs evenly over the logarithm, as a strength
    /// does over a speed; every `y` is then above zero.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_logarithm: bool,
}

/// Values at every pair of two rising rows of numbers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "GridData", into = "GridData")]
pub struct Grid(GridData);

/// A value of a grid and how it changes with both variables. At a point of the
/// grid the slopes are those of the cell after it, beside a grid that holds
/// they are 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridValue {
    pub value: f64,
    pub by_x: f64,
    pub by_y: f64,
}

impl TryFrom<GridData> for Grid {
    type Error = DataError;

    fn try_from(d: GridData) -> Result<Grid, DataError> {
        if d.x.is_empty() || d.y.is_empty() {
            return Err(DataError::EmptyTable);
        }
        let finite = |v: &[f64]| v.iter().all(|v| v.is_finite());
        if !(finite(&d.x) && finite(&d.y) && d.values.iter().all(|row| finite(row))) {
            return Err(DataError::NotANumber);
        }
        if d.values.len() != d.x.len() || d.values.iter().any(|row| row.len() != d.y.len()) {
            return Err(DataError::GridShape {
                x: d.x.len(),
                y: d.y.len(),
            });
        }
        let falls = |v: &[f64]| v.windows(2).any(|w| w[1] <= w[0]);
        if falls(&d.x) || falls(&d.y) {
            return Err(DataError::GridNotRising);
        }
        match d.by_logarithm && d.y[0] <= 0.0 {
            true => Err(DataError::NotPositive(d.y[0])),
            false => Ok(Grid(d)),
        }
    }
}

impl From<Grid> for GridData {
    fn from(grid: Grid) -> GridData {
        grid.0
    }
}

/// Where a number lies in a row: the point before it, the share of the way to
/// the next one, and whether it is beside the row.
struct Place {
    first: usize,
    share: f64,
    beside: bool,
}

fn place(row: &[f64], at: f64, beside: Beside) -> Result<Place, DataError> {
    let last = row.len() - 1;
    let (min, max) = (row[0], row[last]);
    if !(at >= min && at <= max) {
        if beside == Beside::Refuse || at.is_nan() {
            return Err(DataError::OutsideGrid { at, min, max });
        }
        let (first, share) = if at < min || last == 0 {
            (0, 0.0)
        } else {
            (last - 1, 1.0)
        };
        return Ok(Place {
            first,
            share,
            beside: true,
        });
    }
    let first = (row.partition_point(|v| *v <= at) - 1).min(last.saturating_sub(1));
    let share = match row.get(first + 1) {
        Some(next) => (at - row[first]) / (next - row[first]),
        None => 0.0,
    };
    Ok(Place {
        first,
        share,
        beside: false,
    })
}

impl Grid {
    pub fn data(&self) -> &GridData {
        &self.0
    }

    /// The value at `x` and `y`, linear along both in each cell.
    pub fn at(&self, x: f64, y: f64) -> Result<GridValue, DataError> {
        let d = &self.0;
        let along = place(&d.x, x, d.beside)?;
        let mut across = place(&d.y, y, d.beside)?;
        let next = |p: &Place, count: usize| (p.first + 1).min(count - 1);
        let (i, j) = (next(&along, d.x.len()), next(&across, d.y.len()));
        let mut wide = d.y[j] - d.y[across.first];
        let mut stretch = 1.0;
        if d.by_logarithm && !across.beside && wide > 0.0 {
            let from = d.y[across.first].ln();
            wide = d.y[j].ln() - from;
            across.share = (y.ln() - from) / wide;
            stretch = 1.0 / y;
        }
        let (rows, u, v) = (&d.values, along.share, across.share);
        let at_y = |row: &[f64]| line((0.0, row[across.first]), (1.0, row[j]), v);
        let (low, high) = (at_y(&rows[along.first]), at_y(&rows[i]));
        let rise = |row: &[f64]| row[j] - row[across.first];
        let slope = |change: f64, over: f64, beside: bool| match beside || over == 0.0 {
            true => 0.0,
            false => change / over,
        };
        let across_rise = line((0.0, rise(&rows[along.first])), (1.0, rise(&rows[i])), u);
        Ok(GridValue {
            value: line((0.0, low), (1.0, high), u),
            by_x: slope(high - low, d.x[i] - d.x[along.first], along.beside),
            by_y: slope(across_rise, wide, across.beside) * stretch,
        })
    }
}
