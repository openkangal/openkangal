// SPDX-License-Identifier: AGPL-3.0-or-later
//! The text of a macro: its first line, and whether it can be read.

use crate::host::functions;
use kangal_script::{Program, ScriptError};

/// The version of the functions a macro may use, in its first line. It goes
/// up when a macro written for the newer program would fail in the older
/// one; what version 1 has keeps its meaning.
pub const VERSION: u32 = 1;

/// The first line of a macro, before its version.
pub const HEADER: &str = concat!("// ", kangal_base::name::word!(), " macro ");

/// The version a text was written for; a text without the line is of the
/// first.
fn version_of(text: &str) -> Option<u32> {
    let first = text.trim_start_matches('\u{feff}').lines().next()?;
    first
        .trim()
        .strip_prefix(HEADER.trim_end())?
        .trim()
        .parse()
        .ok()
}

/// Compiles the text of a macro.
pub(crate) fn compile(text: &str) -> Result<Program, ScriptError> {
    compile_with(text, &[])
}

/// [`compile`] of a plugin's script with the files of functions it shares
/// with others (name and text).
pub(crate) fn compile_with(text: &str, shared: &[(&str, &str)]) -> Result<Program, ScriptError> {
    if let Some(version) = version_of(text).filter(|v| *v > VERSION) {
        return Err(ScriptError {
            line: 1,
            column: 1,
            message: format!(
                "this macro is of version {version}, written by a newer program; this one reads up to {VERSION}"
            ),
        });
    }
    let names: Vec<&str> = functions().collect();
    Program::compile_with(text, shared, &names)
}

/// What is wrong with the script of a plugin, and where.
pub fn check_shared(text: &str, shared: &[(&str, &str)]) -> Result<(), ScriptError> {
    compile_with(text, shared).map(drop)
}

/// The lines with statements, or what is wrong and where.
pub fn check(text: &str) -> Result<usize, ScriptError> {
    Ok(compile(text)?.lines().len())
}
