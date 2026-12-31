// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a rotor gave no result.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum RotorError {
    /// A value that cannot be used, in words.
    BadValue(&'static str),
    /// A part stands at a station or a gap that is not there.
    NoSuchStation(usize),
    /// Between these two stations there is no shaft.
    Gap(usize),
    /// The bearings do not hold the rotor.
    NotHeld,
    /// The eigenvalues could not be found.
    NoConvergence,
    Stopped,
}

impl fmt::Display for RotorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RotorError::BadValue(what) => write!(f, "{what} cannot be used"),
            RotorError::NoSuchStation(n) => write!(f, "the rotor has no station {}", n + 1),
            RotorError::Gap(n) => write!(f, "no shaft between stations {} and {}", n + 1, n + 2),
            RotorError::NotHeld => write!(
                f,
                "the bearings do not hold the rotor: it needs two bearings, or one that also \
                 holds its direction"
            ),
            RotorError::NoConvergence => write!(f, "the whirling could not be computed"),
            RotorError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for RotorError {}
