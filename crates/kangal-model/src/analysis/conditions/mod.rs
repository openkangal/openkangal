// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds and what loads the part (docs/design/analysis-options.md,
//! "Restraints", "Loads"). Units: mm, N, MPa; accelerations in m/s²,
//! moments in N·m, speeds in turns per minute.
//!
//! `restraints.rs`: the restraints, `point_hold.rs` those from a point. `loads.rs`: the loads; `load_names.rs`
//! what they are called, `load_nature.rs` which studies they belong to and
//! what they need, `load_values.rs` which values they can have.

mod load_names;
mod load_nature;
mod load_values;
mod loads;
mod point_hold;
mod restraints;

pub use loads::{Amount, FacesNeeded, Load};
pub use point_hold::{PointAxes, PointHold};
pub use restraints::{BearingAt, DownAxis, Restraint, SupportAxes, Uneven};
