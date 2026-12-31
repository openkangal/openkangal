// SPDX-License-Identifier: AGPL-3.0-or-later
//! Safety of cells that get too hot (docs/design/batteries.md, "Heating that
//! feeds itself"): four reactions in a cell set heat free, the faster the
//! hotter it is, and that heat can bring the cells beside it as far. The
//! purpose is to see whether space or a barrier between them stops it.
//!
//! The gas a cell blows out, its fire and what it throws are not in it: they
//! carry heat past any barrier. So a "stops" here is needed, not enough.

mod reactions;
mod spread;

pub use reactions::{Contents, Progress};
pub use spread::{heat, stops_at, Fate, Group, Heating, Path, Told, HEAT_DOUBT, PATH_DOUBT};
