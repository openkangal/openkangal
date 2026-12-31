// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a draft could not be made (docs/design/draft_angle.md).

use crate::boolean::BooleanError;
use crate::brep::FaceId;
use crate::check::Defect;
use std::fmt;

/// Why a draft could not be made. Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum DraftError {
    NoFaces,
    BadValue(&'static str),
    UnknownFace(FaceId),
    InvalidInput(Vec<Defect>),
    /// The face's surface cannot be drafted exactly (a sphere, a torus, a
    /// spline face, a cylinder whose axis is not the pulling direction).
    UnsupportedSurface {
        face: FaceId,
        what: &'static str,
    },
    /// The face is parallel to the neutral plane: it has no neutral curve.
    ParallelToNeutral {
        face: FaceId,
    },
    /// The face cannot make the angle with the pulling direction by
    /// turning about its neutral line (the pulling direction runs along
    /// the line).
    Unreachable {
        face: FaceId,
    },
    /// A drafted face is tangent to a face that is not drafted, or two
    /// tangent drafted faces stop being tangent.
    TangentFaces {
        faces: [FaceId; 2],
    },
    /// The faces do not meet in a way the rebuild can follow.
    Unsupported {
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The draft changes the topology: a face would vanish or faces cross
    /// (an angle too large for the part).
    DoesNotFit {
        faces: Vec<FaceId>,
    },
    /// Cutting at the parting plane or joining the halves failed.
    Boolean(BooleanError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for DraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DraftError::NoFaces => write!(f, "no face to draft"),
            DraftError::BadValue(what) => write!(f, "{what}"),
            DraftError::UnknownFace(face) => write!(f, "face {face} is not a face of the solid"),
            DraftError::InvalidInput(d) => {
                write!(f, "the input is not a valid solid ({} defects)", d.len())
            }
            DraftError::UnsupportedSurface { face, what } => write!(f, "face {face}: {what}"),
            DraftError::ParallelToNeutral { face } => {
                write!(f, "face {face} is parallel to the neutral element")
            }
            DraftError::Unreachable { face } => write!(
                f,
                "face {face} cannot make the angle with the pulling direction"
            ),
            DraftError::TangentFaces { faces } => write!(
                f,
                "faces {} and {} are tangent and would no longer be",
                faces[0], faces[1]
            ),
            DraftError::Unsupported { faces, what } => write!(f, "faces {faces:?}: {what}"),
            DraftError::DoesNotFit { faces } => {
                write!(f, "the draft does not fit at faces {faces:?}")
            }
            DraftError::Boolean(e) => write!(f, "{e}"),
            DraftError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for DraftError {}

impl DraftError {
    /// The same error with its face ids passed through `map` (faces of a
    /// half back to faces of the input); faces without an input face are
    /// dropped.
    pub(super) fn mapped(self, map: &dyn Fn(FaceId) -> Option<FaceId>) -> DraftError {
        let list = |v: Vec<FaceId>| {
            let mut out: Vec<FaceId> = v.into_iter().filter_map(map).collect();
            out.sort_unstable();
            out.dedup();
            out
        };
        let one = |f: FaceId, e: DraftError| match map(f) {
            Some(_) => e,
            None => DraftError::DoesNotFit { faces: Vec::new() },
        };
        match self {
            DraftError::UnknownFace(f) => one(f, DraftError::UnknownFace(f)),
            DraftError::UnsupportedSurface { face, what } => match map(face) {
                Some(face) => DraftError::UnsupportedSurface { face, what },
                None => DraftError::DoesNotFit { faces: Vec::new() },
            },
            DraftError::ParallelToNeutral { face } => match map(face) {
                Some(face) => DraftError::ParallelToNeutral { face },
                None => DraftError::DoesNotFit { faces: Vec::new() },
            },
            DraftError::Unreachable { face } => match map(face) {
                Some(face) => DraftError::Unreachable { face },
                None => DraftError::DoesNotFit { faces: Vec::new() },
            },
            DraftError::TangentFaces { faces } => match (map(faces[0]), map(faces[1])) {
                (Some(a), Some(b)) => DraftError::TangentFaces { faces: [a, b] },
                _ => DraftError::DoesNotFit {
                    faces: list(faces.to_vec()),
                },
            },
            DraftError::Unsupported { faces, what } => DraftError::Unsupported {
                faces: list(faces),
                what,
            },
            DraftError::DoesNotFit { faces } => DraftError::DoesNotFit { faces: list(faces) },
            e => e,
        }
    }
}
