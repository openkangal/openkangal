// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: surfaces and curves: Surface Design, free-form shapes, laws, and solids cut or closed by a surface
//! (docs/design/registry.md, ADR-0009). Its modules are registered by the
//! crate `kangal-commands`; nothing here knows of another workbench.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub mod commands;
pub mod edit_feature;
pub mod help;
pub mod modules;
