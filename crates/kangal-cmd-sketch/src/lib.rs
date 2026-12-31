// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: the sketcher: profiles, constraints, changes of a sketch and its analysis
//! (docs/design/registry.md, ADR-0009). Its modules are registered by the
//! crate `kangal-commands`; nothing here knows of another workbench.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub mod auto_constraint;
pub mod commands;
pub mod edit_feature;
pub mod help;
pub mod modules;
