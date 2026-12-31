// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of OpenKangal and the modules that register them
//! (ADR-0009): the dialogs and drawing tools, their ribbon places, texts and
//! tool help, and the computations only they need.
//!
//! This crate stands above `kangal-core`, which holds the document, the session
//! and the registry and names nothing of what is here. A program calls
//! [`install`] once when it starts; from then on the core finds every command
//! by its id in the registry.
//!
//! Inside this crate the core's modules are reached as if they were its own
//! (`crate::doc`, `crate::session`): the root takes them all in.

#[allow(unused_imports)] // The names the crate uses as `crate::...`.
use kangal_core::*;

#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_body_meshes;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_connect;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_report;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_run;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_snapshot;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::analysis_structure;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::apart as analysis_apart;
#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::run_tables as analysis_run_tables;
pub use kangal_cmd_sketch::auto_constraint;
pub mod commands;
#[cfg(feature = "assembly")]
pub use kangal_cmd_assembly::explode;
#[cfg(feature = "drafting")]
pub use kangal_cmd_drafting::drawing_region;
pub mod help;
mod install;
pub use kangal_cmd_general::mass;
pub mod modules;
#[cfg(not(target_arch = "wasm32"))]
mod worker;

pub use install::install;
pub use kangal_cmd_base::commands::graph_text::graph_text;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::{computed_for, keep_computers_in, serve_if_asked, stop_computing_for_others};

#[cfg(test)]
install_for_tests!();

#[cfg(test)]
mod core_tests;
/// Helpers the tests of both crates use.
#[cfg(test)]
#[allow(dead_code, unused_imports)] // Each test program uses a part.
#[path = "../../kangal-model/src/test_support/mod.rs"]
mod test_support;
