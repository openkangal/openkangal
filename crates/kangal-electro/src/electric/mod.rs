// SPDX-License-Identifier: AGPL-3.0-or-later
//! Charges at rest: conductors with a voltage or a charge, insulators that
//! weaken the field, and the field between them.
//!
//! `div (ε grad φ) = -ρ` between the conductors, inside which there is no
//! field. Every conductor is solved for alone, at 1 V with all others at 0;
//! the charges of these fields are the capacitances (Maxwell), and any mix of
//! voltages and charges is a sum of them.
//!
//! [`solve_leaking`] does the same for insulators that let a little current
//! through, once a steady voltage has settled or while one alternates.

mod equations;
mod fields;
mod forces;
mod leaking;
mod lines;
mod mistakes;
mod model;
mod result;
mod solve;

pub use leaking::{solve_leaking, LeakingModel, LeakingState, Swings};
pub use lines::{FieldLines, Traced};
pub use mistakes::{electric_mistakes, leaking_mistakes};
pub use model::{Charge, ChargeOn, Conductor, ConductorOn, Drive, ElectricModel, Permittivity};
pub use result::{BodyForce, ElectricState};
pub use solve::solve;
