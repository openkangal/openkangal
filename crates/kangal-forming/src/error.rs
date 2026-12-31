// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a forming study gives no result.

use kangal_sheet::SheetError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FormingError {
    /// What was given cannot be, in words.
    Input(String),
    /// The user stopped it.
    Stopped,
    /// An element was crushed or turned inside out at this depth of the punch.
    Collapsed { depth: f64, at: [f64; 3] },
}

impl FormingError {
    pub(crate) fn input(what: impl Into<String>) -> FormingError {
        FormingError::Input(what.into())
    }
}

impl From<SheetError> for FormingError {
    fn from(e: SheetError) -> FormingError {
        FormingError::Input(e.0)
    }
}

impl fmt::Display for FormingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormingError::Input(what) => f.write_str(what),
            FormingError::Stopped => f.write_str("stopped"),
            FormingError::Collapsed { depth, at } => write!(
                f,
                "the sheet was crushed at a depth of {depth:.2} mm near ({:.1}, {:.1}, {:.1}): \
                 look at the gap between the tools, or take smaller elements",
                at[0], at[1], at[2]
            ),
        }
    }
}

impl std::error::Error for FormingError {}
