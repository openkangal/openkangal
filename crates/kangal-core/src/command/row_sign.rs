// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signs before the rows of a dialog list ([`super::Command::list_sign`]).
//! The front end draws them, so no font has to have them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSign {
    /// One of several rows chosen.
    Chosen,
    /// Nothing speaks against it.
    Good,
    /// It should be looked at.
    Warning,
    /// It must not be used.
    Bad,
    /// The best of all rows.
    Best,
}

impl RowSign {
    /// Its name for those who do not see it; it never changes.
    pub fn key(self) -> &'static str {
        match self {
            RowSign::Chosen => "chosen",
            RowSign::Good => "good",
            RowSign::Warning => "warning",
            RowSign::Bad => "bad",
            RowSign::Best => "best",
        }
    }
}
