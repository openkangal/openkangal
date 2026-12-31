// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fmt;

/// Why a package cannot be used, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackedError {
    /// The file is no package, or a damaged or dangerous one.
    Archive(String),
    /// What it says of itself does not hold together.
    Description(String),
    /// It cannot be run here or not in this way.
    Unfit(String),
    /// The model gave up on the way.
    Run(String),
    /// Files could not be read or written.
    Files(String),
    Stopped,
}

impl fmt::Display for PackedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackedError::Archive(why) => write!(f, "the package cannot be read: {why}"),
            PackedError::Description(why) => {
                write!(f, "the description of the model is wrong: {why}")
            }
            PackedError::Unfit(why) => write!(f, "the model cannot be run: {why}"),
            PackedError::Run(why) => write!(f, "the model gave up: {why}"),
            PackedError::Files(why) => write!(f, "{why}"),
            PackedError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for PackedError {}
