// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why faces could not be moved.

use crate::brep::FaceId;
use crate::check::Defect;
use std::fmt;

/// Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum MoveError {
    NoFaces,
    UnknownFace(FaceId),
    BadValue(&'static str),
    InvalidInput(Vec<Defect>),
    /// The motion runs along the flat faces: nothing would change.
    Nothing,
    /// A new radius was asked for a face that is no bore, pin or round.
    NotRound {
        face: FaceId,
    },
    /// The second face runs smoothly on from the first, which moves away
    /// from it.
    Smooth {
        faces: [FaceId; 2],
    },
    /// This round cannot be laid anew between its two faces.
    Round {
        face: FaceId,
    },
    /// The faces do not meet where they should.
    Unsupported {
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The motion fits up to the share `reached` (0 to 1) of the way.
    DoesNotFit {
        faces: Vec<FaceId>,
        reached: f64,
    },
    /// The moved faces are used up at the share `reached` of the way: their
    /// neighbours meet there.
    UsedUp {
        reached: f64,
    },
    /// The body falls into pieces at the share `reached` of the way.
    Apart {
        reached: f64,
    },
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoveError::NoFaces => write!(f, "no face to move"),
            MoveError::UnknownFace(face) => write!(f, "face {face} is not a face of the solid"),
            MoveError::BadValue(what) => write!(f, "{what}"),
            MoveError::InvalidInput(d) => write!(f, "invalid input ({} defects)", d.len()),
            MoveError::Nothing => write!(f, "the motion runs along the faces"),
            MoveError::NotRound { face } => write!(f, "face {face} is no bore, pin or round"),
            MoveError::Smooth { faces } => {
                write!(f, "face {} runs smoothly on from {}", faces[1], faces[0])
            }
            MoveError::Round { face } => write!(f, "round {face} cannot be made anew"),
            MoveError::Unsupported { faces, what } => write!(f, "faces {faces:?}: {what}"),
            MoveError::DoesNotFit { faces, reached } => {
                write!(f, "it fits up to {reached} of the way, at faces {faces:?}")
            }
            MoveError::UsedUp { reached } => {
                write!(f, "the faces are used up at {reached} of the way")
            }
            MoveError::Apart { reached } => {
                write!(f, "the body falls apart at {reached} of the way")
            }
            MoveError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for MoveError {}
