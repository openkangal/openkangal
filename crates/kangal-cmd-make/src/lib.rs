// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: manufacturability (docs/design/manufacturability.md).
//! The drawer Manufacturing: every way of making the part side by side, a
//! check for each process with its findings lit in the view and settled by a
//! click, and the values of the user's shop. The measures are in `kangal_make`.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub(crate) use kangal_cmd_base::table;

pub mod commands;
pub mod edit_feature;
pub mod help;
pub mod modules;
pub mod settings;
