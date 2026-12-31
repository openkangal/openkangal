// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: products: components, constraints, clash, section, exploded views and kinematics
//! (docs/design/registry.md, ADR-0009). Its modules are registered by the
//! crate `kangal-commands`; nothing here knows of another workbench.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub mod commands;
pub mod equal_gaps;
pub mod explode;
pub mod help;
pub mod modules;
pub mod settings;
