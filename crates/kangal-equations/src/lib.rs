// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models written as equations, not as steps, in the open equation language
//! (docs/design/equation-models.md). From text to numbers:
//!
//! * [`read`]: the text becomes [`tree`]s of classes.
//! * `flat/`: parts are copied with their full names, joints become equations.
//! * `order.rs`: each equation is matched with an unknown; what cannot be
//!   matched is differentiated (Pantelides 1988); then blocks are made.
//! * [`Model`]: the states, their slopes, the way back onto the equations that
//!   were differentiated, and what switches.
//!
//! A model is text of a stranger: nothing in it runs but its equations, and
//! classes, sizes and rounds have limits. No documents, no files, no window.

mod error;
mod expr;
mod flat;
mod model;
mod order;
mod read;
mod solve;
mod text;
mod tree;

pub use error::EquationError;
pub use flat::Changes;
pub use model::{Model, Seat};
pub use read::read;
pub use tree::{ports, Class};
