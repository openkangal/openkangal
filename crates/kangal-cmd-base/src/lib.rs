// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: what the commands of several workbenches share: the frame of a feature dialog and of a dress-up, picking a body, a material, an axis
//! (docs/design/registry.md, ADR-0009). Its modules are registered by the
//! crate `kangal-commands`; nothing here knows of another workbench.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub mod commands;
pub mod shop;
pub mod table;
