// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value given as a table over time, place, temperature or frequency.
//! Design note: docs/design/analysis-conditions.md.

use super::Quantity;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What a table runs over. X, Y and Z are coordinates in the axis system of
/// the condition, or of the model when it has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variable {
    Time,
    X,
    Y,
    Z,
    Temperature,
    Frequency,
}

impl Variable {
    pub fn quantity(self) -> Quantity {
        match self {
            Variable::Time => Quantity::Time,
            Variable::X | Variable::Y | Variable::Z => Quantity::Length,
            Variable::Temperature => Quantity::Temperature,
            Variable::Frequency => Quantity::Frequency,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Variable::Time => "time",
            Variable::X => "X",
            Variable::Y => "Y",
            Variable::Z => "Z",
            Variable::Temperature => "temperature",
            Variable::Frequency => "frequency",
        }
    }
}

/// Between two rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    /// The value of the row before, up to the next row.
    Step,
    /// A smooth curve through the rows that never leaves the range of two
    /// neighbours (monotone cubic, Fritsch and Butland's slopes).
    Smooth,
}

/// Before the first row and after the last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outside {
    /// The value of the nearest row.
    #[default]
    Hold,
    /// Zero in the unit of the column.
    Zero,
    /// The table starts again: a cycle from the first to the last row.
    Repeat,
    /// No value: the computation is refused.
    Refuse,
}

/// Rows of (variable, value), in the units named beside them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub over: Variable,
    /// Unit of the first column.
    pub over_unit: String,
    /// Unit of the second column.
    pub unit: String,
    pub rows: Vec<[f64; 2]>,
    #[serde(default)]
    pub interpolation: Interpolation,
    #[serde(default)]
    pub outside: Outside,
}

/// Why a table gives no values. Rows count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableProblem {
    NoRows,
    NotFinite {
        row: usize,
    },
    /// The first column must rise from row to row.
    NotRising {
        row: usize,
    },
    /// A cycle needs two rows, not endlessly far apart.
    NoCycle,
}

impl fmt::Display for TableProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TableProblem::NoRows => write!(f, "the table has no rows"),
            TableProblem::NotFinite { row } => write!(f, "row {row} of the table is not a number"),
            TableProblem::NotRising { row } => {
                write!(f, "the first column must rise, but row {row} does not")
            }
            TableProblem::NoCycle => write!(f, "a table that repeats needs at least two rows"),
        }
    }
}

impl Table {
    pub fn problem(&self) -> Option<TableProblem> {
        if self.rows.is_empty() {
            return Some(TableProblem::NoRows);
        }
        if let Some(i) = self
            .rows
            .iter()
            .position(|r| !r[0].is_finite() || !r[1].is_finite())
        {
            return Some(TableProblem::NotFinite { row: i + 1 });
        }
        if let Some(i) = self.rows.windows(2).position(|w| w[0][0] >= w[1][0]) {
            return Some(TableProblem::NotRising { row: i + 2 });
        }
        let span = self.rows[self.rows.len() - 1][0] - self.rows[0][0];
        if self.outside == Outside::Repeat && !(span > 0.0 && span.is_finite()) {
            return Some(TableProblem::NoCycle);
        }
        None
    }

    /// Whether `x` lies between the first and the last row.
    pub fn covers(&self, x: f64) -> bool {
        matches!((self.rows.first(), self.rows.last()), (Some(a), Some(b)) if a[0] <= x && x <= b[0])
    }

    /// The value at `x`, both in the units of the columns. Nothing outside a
    /// table that refuses, or for a table with a problem.
    pub fn at(&self, x: f64) -> Option<f64> {
        if self.problem().is_some() || !x.is_finite() {
            return None;
        }
        let rows = &self.rows;
        let (first, last) = (rows[0], rows[rows.len() - 1]);
        let mut x = x;
        if !self.covers(x) {
            match self.outside {
                Outside::Hold => return Some(if x < first[0] { first[1] } else { last[1] }),
                Outside::Zero => return Some(0.0),
                Outside::Refuse => return None,
                Outside::Repeat => x = first[0] + (x - first[0]).rem_euclid(last[0] - first[0]),
            }
        }
        // The row at or before x; the last row stands alone.
        let i = rows.partition_point(|r| r[0] <= x).max(1) - 1;
        if i + 1 == rows.len() || rows[i][0] == x {
            return Some(rows[i][1]);
        }
        let ([x0, y0], [x1, y1]) = (rows[i], rows[i + 1]);
        let t = (x - x0) / (x1 - x0);
        Some(match self.interpolation {
            Interpolation::Step => y0,
            Interpolation::Linear => y0 + (y1 - y0) * t,
            Interpolation::Smooth => {
                let h = x1 - x0;
                let (m0, m1) = (self.slope(i) * h, self.slope(i + 1) * h);
                let s = 1.0 - t;
                y0 * (1.0 + 2.0 * t) * s * s + m0 * t * s * s + y1 * t * t * (3.0 - 2.0 * t)
                    - m1 * t * t * s
            }
        })
    }

    /// Slope of the smooth curve at a row: zero at a local extreme, else the
    /// weighted harmonic mean of the neighbouring chords.
    fn slope(&self, i: usize) -> f64 {
        let r = &self.rows;
        let step = |k: usize| r[k + 1][0] - r[k][0];
        let chord = |k: usize| (r[k + 1][1] - r[k][1]) / step(k);
        let end = |near: usize, far: usize| {
            let (h0, h1, d0, d1) = (step(near), step(far), chord(near), chord(far));
            let m = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
            if m * d0 <= 0.0 {
                0.0
            } else if d0 * d1 <= 0.0 && m.abs() > 3.0 * d0.abs() {
                3.0 * d0
            } else {
                m
            }
        };
        let n = r.len();
        if n == 2 {
            return chord(0);
        }
        if i == 0 {
            return end(0, 1);
        }
        if i == n - 1 {
            return end(n - 2, n - 3);
        }
        let (h0, h1, d0, d1) = (step(i - 1), step(i), chord(i - 1), chord(i));
        if d0 * d1 <= 0.0 {
            return 0.0;
        }
        let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
        (w0 + w1) / (w0 / d0 + w1 / d1)
    }
}
