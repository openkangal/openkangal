// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models packed by the open standard for the exchange of models, versions 2.0
//! and 3.0 (docs/design/exchanged-models.md).
//!
//! `archive.rs` reads and writes the package without trusting it,
//! `description/` what it says of itself, `units.rs` its units. `alone.rs` runs
//! one model that brings its own solver over time and `worker.rs` does so in a
//! process of its own, for a library from elsewhere is never loaded into the
//! program; `library/` holds the calls. `together.rs` runs several models in
//! step: it knows no packages, only something that goes on by a step.
//! `giving/` makes a package of a model of ours.

pub mod alone;
pub mod archive;
pub mod description;
pub mod giving;
pub mod platform;
pub mod together;
pub mod units;

#[cfg(not(target_arch = "wasm32"))]
pub mod library;
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;

mod error;
mod package;

pub use error::PackedError;
pub use package::{pack, pack_with, Package};
