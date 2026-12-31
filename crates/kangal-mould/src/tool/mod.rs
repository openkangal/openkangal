// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool around the cavity by closed formulas (docs/design/mould-details.md):
//! how evenly a row of drilled holes cools a wall, what pushes a part off its
//! core, how thick the branches of a runner must be, and how drilled lines lie
//! to one another. What is not a number of the asked range gives nothing.

mod cooling;
mod eject;
mod lines;
mod runner;

pub use cooling::{Row, RowHeat};
pub use eject::{Pins, Pushed, Sleeve};
pub use lines::{between, network, Network, Way};
pub use runner::{balance, pressure, radius_for, Branches, PowerLaw};

/// All of them numbers above 0.
fn above_zero(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite() && *v > 0.0)
}
