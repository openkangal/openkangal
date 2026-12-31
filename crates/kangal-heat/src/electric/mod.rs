// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady electric currents in solid conductors, and the heat they make.
//! The potential follows the same equation as the temperature, so the
//! elements, contacts and solvers of the heat are used for it, with volts for
//! kelvins and amperes for milliwatts. Charges at rest and magnetic fields are
//! not here.
//!
//! Units: mm, V, A, S/mm (a thousandth of the number in S/m), W; the heat is
//! in mW. Design: `docs/design/heat.md`, "Electric currents".

mod coupled;
mod joule;
mod model;
mod network;
mod shoes;
mod warm_side;

pub use coupled::{over_time, steady, HeatedHistory, HeatedState};
pub use model::{Circuit, Drive, ElectricContact, ElectricState, Joint, Terminal};
pub use network::solve;
