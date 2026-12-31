// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a crack cannot be worked out.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CrackError {
    /// A value that cannot be used, by its name.
    Input(&'static str),
    /// The crack is as long as the wall is wide.
    TooLong,
    /// The crack is deeper than the wall is thick.
    TooDeep,
    /// The mesh, or the crack put into it, in words.
    Mesh(String),
    /// A formula or the mesh gave no number.
    NoNumber,
    Stopped,
}

impl fmt::Display for CrackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CrackError::Input(what) => write!(f, "{what} must be above zero and make a case"),
            CrackError::TooLong => write!(f, "the crack is longer than the wall is wide"),
            CrackError::TooDeep => write!(f, "the crack is deeper than the wall is thick"),
            CrackError::Mesh(why) => write!(f, "{why}"),
            CrackError::NoNumber => write!(
                f,
                "what pulls at the front of the crack comes out as no number: look at its size \
                 and at the stress"
            ),
            CrackError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for CrackError {}
