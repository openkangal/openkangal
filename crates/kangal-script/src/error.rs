// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is wrong with a script, and where.

/// A message at a place of the script text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    /// From 1; 0 for what has no place in a text.
    pub line: u32,
    /// From 1, in characters.
    pub column: u32,
    /// In plain words, without the place.
    pub message: String,
}

impl ScriptError {
    pub(crate) fn at(pos: Pos, message: impl Into<String>) -> ScriptError {
        ScriptError {
            line: pos.line,
            column: pos.column,
            message: message.into(),
        }
    }

    /// The place is in another file than the script's own.
    pub(crate) fn in_file(mut self, file: &str) -> ScriptError {
        self.message = format!("in {file}: {}", self.message);
        self
    }
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line == 0 {
            return f.write_str(&self.message);
        }
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ScriptError {}

/// A place in the script text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pos {
    pub line: u32,
    pub column: u32,
}
