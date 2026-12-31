// SPDX-License-Identifier: AGPL-3.0-or-later
//! A generator: a program beside OpenKangal that is given the values and the
//! picked geometry of a dialog and gives back shapes or steps
//! (docs/design/generators.md, docs/guide/generators.md).
//!
//! Both sides write one line of JSON for each message, over the program's
//! input and output. Files go through a folder made for the run, which is
//! gone when it ends.

mod answer;
#[cfg(not(target_arch = "wasm32"))]
mod process;
#[cfg(target_arch = "wasm32")]
#[path = "nowhere.rs"]
mod process;
mod send;

pub(crate) use answer::{Answer, Given};
pub(crate) use process::{Outside, Poll};

/// The version of the interface, the first entry of the first message.
pub const INTERFACE: u32 = 1;
