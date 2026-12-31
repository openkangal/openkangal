// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! What runs a model that was given out to other programs
//! (docs/design/exchanged-models.md, "Giving out"). This library is built once
//! for each system and goes into the package; the data beside it
//! (`resources/model.json`) says which model it is.
//!
//! `network.rs` is the model and its exact step, `text.rs` its data as a file,
//! `calls/` the functions of both versions of the standard. Every file here
//! carries the notice above, and the crate draws in no other: the permission
//! reaches no further than the notice.

#[cfg(not(target_arch = "wasm32"))]
mod calls;
mod folder;
mod hash;
mod network;
mod notice;
mod text;

pub use hash::token;
pub use network::{Network, Running, POWER, RISE, START, TEMPERATURE, TIME};
pub use notice::{MARK, NOTICE, SOURCE};

/// The file with the data, below `resources/`.
pub const DATA: &str = "model.json";

#[cfg(test)]
mod alone_tests;
