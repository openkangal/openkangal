// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a study cannot begin.

use kangal_fe::nonlinear::NonlinearError;
use kangal_fe::FeError;
use std::fmt;

#[derive(Debug)]
pub enum ImpactError {
    /// A mesh the engine does not take.
    Body { body: String, error: FeError },
    /// The material of a body.
    Material(NonlinearError),
    /// A value that cannot be used, in words.
    Input(&'static str),
    /// A closed room that is none, in words.
    Room { room: String, why: String },
    /// It would take more steps than can be waited for.
    TooManySteps(f64),
}

impl fmt::Display for ImpactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImpactError::Body { body, error } => {
                write!(f, "{body}: the mesh is not usable ({error})")
            }
            ImpactError::Material(e) => write!(f, "{e}"),
            ImpactError::Input(what) => write!(f, "{what}"),
            ImpactError::Room { room, why } => write!(f, "{room}: {why}"),
            ImpactError::TooManySteps(n) => write!(
                f,
                "it would take {n:.1e} steps: the event is too long or an element too small; look \
                 at a shorter time, use larger elements or a motion over time with equations"
            ),
        }
    }
}

impl std::error::Error for ImpactError {}

impl From<NonlinearError> for ImpactError {
    fn from(e: NonlinearError) -> Self {
        ImpactError::Material(e)
    }
}
