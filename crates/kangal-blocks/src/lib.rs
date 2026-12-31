// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signals, controllers and machines as blocks over time
//! (docs/design/block-diagrams.md). SI units, no documents, no window.
//!
//! A block is a [`Part`]: `signals/` has those that only pass numbers on,
//! `joints/` those that push and turn each other or give heat. `system.rs`
//! makes one set of equations of a [`Diagram`], `step.rs` takes it over a
//! step, `run.rs` over time with its events, `gain.rs` tells the gain and
//! phase of a loop. `palette/` has the blocks as they are drawn, `look.rs`
//! goes from a drawing to its lines, and `worker.rs` does so in a process of
//! its own when there is a model from elsewhere in it.

mod dense;
mod diagram;
mod error;
mod gain;
mod look;
pub mod models;
mod part;
mod run;
mod step;
mod system;

pub mod joints;
pub mod outside;
pub mod palette;
pub mod signals;
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;

pub use kangal_artisan::GraphDoc;

pub use diagram::{Diagram, Feed, Placed};
pub use error::BlockError;
pub use gain::{Bode, Margins};
pub use kangal_twin::Found;
pub use look::{look, Looked, Task};
pub use part::{Domain, Now, Part, Store, Turned};
pub use run::{run, Moment, Ran, Times};
pub use system::Standing;
