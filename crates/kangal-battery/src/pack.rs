// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells in rows beside each other, the rows behind each other.

use crate::cell::{Cell, Unlike};
use crate::error::BatteryError;

/// Where the current goes into a row and out of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feed {
    /// Both rails are joined at the first cell of the row.
    #[default]
    OneEnd,
    /// One rail at the first and the other at the last cell.
    BothEnds,
}

/// The resistances of what joins the cells, ohm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wiring {
    /// Of the two joints of a cell with the rails, together.
    pub joint: f64,
    /// Of a rail from one cell to the next in the row.
    pub rail: f64,
    /// From one row to the next.
    pub link: f64,
    pub feed: Feed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub cell: Cell,
    /// Of every cell, row by row; the length is `beside * rows`.
    pub cells: Vec<Unlike>,
    /// Cells beside each other in a row.
    pub beside: usize,
    pub wiring: Wiring,
}

impl Pack {
    /// All cells alike.
    pub fn even(cell: Cell, beside: usize, rows: usize, wiring: Wiring) -> Pack {
        Pack {
            cell,
            cells: vec![Unlike::NOT; beside * rows],
            beside,
            wiring,
        }
    }

    pub fn rows(&self) -> usize {
        self.cells.len() / self.beside.max(1)
    }

    pub(crate) fn check(&self) -> Result<(), BatteryError> {
        self.cell.check()?;
        let count = self.cells.len();
        if self.beside == 0 || count == 0 || count % self.beside != 0 {
            return BatteryError::input(format!(
                "{count} cells do not make whole rows of {}",
                self.beside
            ));
        }
        let above = |v: f64| v.is_finite() && v > 0.0;
        if !(self.cells.iter()).all(|c| above(c.capacity) && above(c.resistance)) {
            return BatteryError::input("a cell must have a capacity and a resistance above zero");
        }
        let w = &self.wiring;
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        if ![w.joint, w.rail, w.link].into_iter().all(sound) {
            return BatteryError::input("the resistances between the cells must not be below zero");
        }
        Ok(())
    }
}
