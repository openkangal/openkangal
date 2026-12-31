// SPDX-License-Identifier: AGPL-3.0-or-later
//! The script language of macros and plugins (docs/adr/0010-scripts.md; for
//! people who write scripts: docs/guide/macros.md).
//!
//! A text is compiled ([`Program::compile`]) and carried out by a machine
//! ([`Machine`]) that knows nothing of the program round it: everything a
//! script can do beyond counting is a function of its [`Host`]. The machine
//! stops at limits of work and memory, can pause before every line and while
//! the host waits for an answer, and never panics on a script.

mod ast;
mod builtins;
mod code;
mod compile;
mod compile_places;
mod compile_shared;
mod error;
mod lexer;
mod machine;
mod mutate;
mod operators;
mod parse;
mod parse_expression;
mod value;

#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod pause_tests;
#[cfg(test)]
mod test_host;

pub use builtins::{names as builtin_names, signature};
pub use code::Program;
pub use error::ScriptError;
pub use machine::{Host, Limits, Machine, Reply, State};
pub use value::{number_text, quoted, List, Map, Object, Value};
