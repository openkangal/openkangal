// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a study of particles gives no result.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum ParticleError {
    /// A value that cannot be used, in words.
    Input(String),
    /// More than can be followed or kept, in words.
    TooMuch(String),
    /// The numbers grew beyond all bounds at this time, s.
    Burst(f64),
    /// The user stopped it.
    Stopped,
}

impl ParticleError {
    pub(crate) fn input<T>(what: impl Into<String>) -> Result<T, ParticleError> {
        Err(ParticleError::Input(what.into()))
    }
}

impl fmt::Display for ParticleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParticleError::Input(what) | ParticleError::TooMuch(what) => f.write_str(what),
            ParticleError::Burst(at) => write!(
                f,
                "the motion grew beyond all bounds after {at:.4} s: use a smaller time step"
            ),
            ParticleError::Stopped => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for ParticleError {}
