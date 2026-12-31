// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields over time: currents or voltages of any course, the currents they
//! drive in metal, and one body that moves along a line. Design:
//! `docs/design/moving-fields.md`.
//!
//! `curl (ν curl A) + σ dA/dt = J`. The edges of the metal move with it, so
//! `dA/dt` along them is all the moving metal feels: no term with the speed.
//! In air nothing is stored, so its elements may be stretched as they like.

mod model;
mod newton;
mod push;
mod run;
mod step;
mod stretch;
mod tables;

pub use model::{Fed, TimedCoil, TimedModel};
pub use run::{run, Asked, Body, Motion, Ran, Row, Steps};
pub use step::{Moment, Running, TimedField};
pub use stretch::Stretch;
pub use tables::{pull_table, PullTable};
