// SPDX-License-Identifier: AGPL-3.0-or-later
//! Macros (docs/design/macros.md): what was done in the program as a text
//! that people read and change, and the running of such texts.
//!
//! A macro is a script (`kangal-script`). Its functions are the steps of the
//! journal and reading the model; each step goes through the workspace as
//! those of the window do, so a macro can do nothing a user cannot.

mod again;
mod allowed;
mod edit;
mod help;
mod host;
mod json;
mod model;
mod module;
mod names;
mod outside;
mod questions;
mod rows;
mod run;
mod shown;
mod steps;
mod table;
mod text;
mod trial;
mod write;

pub use allowed::OPEN;
pub use edit::ask_instead;
pub use host::functions;
pub use module::register;
pub use outside::INTERFACE;
pub use questions::Question;
pub use run::{run_plugin, run_to_end, Progress, Run, Waits};
pub use steps::STEPS;
pub use table::rows as table_rows;
pub use text::{check, check_shared, HEADER, VERSION};
pub use trial::try_plugin;
pub use write::write;
