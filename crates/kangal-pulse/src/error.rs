// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum PulseError {
    /// A value cannot be used; in words.
    BadValue(String),
    /// So many bricks are more than fit.
    TooMany(usize),
    /// The triangles of a body do not close.
    Open,
    Stopped,
}

impl fmt::Display for PulseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PulseError::BadValue(what) => write!(f, "{what} cannot be used"),
            PulseError::TooMany(n) => write!(
                f,
                "{:.1} million bricks are more than fit: take fewer in a wave, a lower highest \
                 frequency or smaller bodies",
                *n as f64 / 1e6
            ),
            PulseError::Open => write!(f, "a body does not close, so its inside is not known"),
            PulseError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for PulseError {}
