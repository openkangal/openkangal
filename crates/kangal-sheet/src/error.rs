// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why values of a sheet are refused.

use std::fmt;

/// What was given cannot be, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetError(pub String);

impl SheetError {
    pub(crate) fn new(what: impl Into<String>) -> SheetError {
        SheetError(what.into())
    }
}

impl fmt::Display for SheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SheetError {}
