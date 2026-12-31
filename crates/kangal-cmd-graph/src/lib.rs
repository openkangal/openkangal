// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal commands: design graphs (docs/design/design-loop.md). The blocks
//! that work on designs and their analyses, and the commands that run the
//! rounds and use what came out. Above the commands of analysis, which know
//! nothing of graphs.

#[allow(unused_imports)] // The core's modules, reached as `crate::...`.
use kangal_core::*;

pub(crate) use kangal_cmd_base::table;

pub mod blocks;
mod builder;
pub(crate) mod chain;
mod choices;
pub mod commands;
mod course;
pub(crate) mod designs;
mod documents;
mod give;
pub mod help;
pub mod modules;
pub(crate) mod put;
mod report;
pub mod run;
mod slopes;
pub(crate) mod templates;
mod way_round;
pub mod words;
