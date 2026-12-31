// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result. Design: `docs/design/sound.md`.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum SoundError {
    /// A value cannot be used; in words, with the name of what it is of.
    BadValue(String),
    /// A face, a point or a node that is not there.
    BadReference(String),
    /// Only meshes of one block of Tet4 or Tet10 can be computed.
    BadMesh,
    /// An element with no or a negative volume.
    BadElement(usize),
    /// Without losses the sound grows without end at this frequency.
    AtResonance(f64),
    /// The skin of a swinging part has holes or stands in the wrong place.
    BadSkin(&'static str),
    /// The equations need more memory than there is.
    TooLarge,
    Solve(String),
    Stopped,
}

impl fmt::Display for SoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SoundError::BadValue(what) => write!(f, "{what} cannot be used"),
            SoundError::BadReference(what) => write!(f, "{what} does not exist"),
            SoundError::BadMesh => {
                write!(f, "only a mesh of tetrahedra of one kind can be computed")
            }
            SoundError::BadElement(e) => write!(f, "element {e} is degenerate"),
            SoundError::AtResonance(hz) => write!(
                f,
                "the space rings at {hz:.4} Hz and nothing takes the sound away: give a wall or \
                 the medium some loss, or choose another frequency"
            ),
            SoundError::BadSkin(why) => write!(f, "the skin that sends out the sound {why}"),
            SoundError::TooLarge => {
                write!(f, "the equations need too much memory; use larger elements")
            }
            SoundError::Solve(why) => write!(f, "solution: {why}"),
            SoundError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for SoundError {}

impl From<SolveError> for SoundError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => SoundError::Stopped,
            SolveError::TooLarge(_) => SoundError::TooLarge,
            SolveError::NoConvergence(left) => SoundError::Solve(format!(
                "it is not exact enough (an error of {left:.1e} is left)"
            )),
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                SoundError::Solve("the equations have no single solution".into())
            }
            e => SoundError::Solve(e.to_string()),
        }
    }
}
