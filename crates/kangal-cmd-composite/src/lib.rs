// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: composite parts (docs/design/composites.md, "In a
//! part"). Plies laid on a surface and what is read from them: the layers at a
//! point, the ply book with flat patterns, and the laminate calculator. The
//! feature is in `kangal_model::layup`.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub(crate) use kangal_cmd_base::table;

pub mod commands;
pub mod edit_feature;
pub mod help;
pub mod modules;
