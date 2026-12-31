// SPDX-License-Identifier: AGPL-3.0-or-later
//! What does not hold together in a file that parses.

/// A flaw a check found: the text key that says it, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flaw {
    pub key: &'static str,
    pub detail: String,
}
