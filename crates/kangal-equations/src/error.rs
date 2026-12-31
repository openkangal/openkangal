// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquationError {
    /// The text is not what the language allows, or not what is read here.
    Text { line: usize, why: String },
    /// The text is good and the model is not.
    Model(String),
    /// No numbers fit it.
    Unsolved(String),
}

impl EquationError {
    pub(crate) fn text<T>(line: usize, why: impl Into<String>) -> Result<T, EquationError> {
        let why = why.into();
        Err(EquationError::Text { line, why })
    }

    pub(crate) fn model<T>(why: impl Into<String>) -> Result<T, EquationError> {
        Err(EquationError::Model(why.into()))
    }

    pub(crate) fn unsolved<T>(why: impl Into<String>) -> Result<T, EquationError> {
        Err(EquationError::Unsolved(why.into()))
    }
}

impl fmt::Display for EquationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EquationError::Text { line, why } => write!(f, "line {line}: {why}"),
            EquationError::Model(why) | EquationError::Unsolved(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for EquationError {}
