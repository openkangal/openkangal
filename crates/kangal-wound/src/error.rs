// SPDX-License-Identifier: AGPL-3.0-or-later

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WoundError {
    /// What was asked cannot be; in words.
    Bad(String),
}

impl WoundError {
    pub(crate) fn bad(why: impl Into<String>) -> WoundError {
        WoundError::Bad(why.into())
    }
}

impl std::fmt::Display for WoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let WoundError::Bad(why) = self;
        f.write_str(why)
    }
}

impl std::error::Error for WoundError {}
