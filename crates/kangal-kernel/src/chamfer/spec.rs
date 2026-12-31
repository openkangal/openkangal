// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a chamfer may be asked for, and what comes back.

use super::held::Hold;
use crate::boolean::BooleanError;
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::check::Defect;
use crate::fillet::FilletLimit;
use crate::tol;
use std::f64::consts::PI;
use std::fmt;

/// How the chamfer is dimensioned ("Length1/Angle" and
/// "Length1/Length2").
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChamferMode {
    /// `length1` on the reference side, `length2` on the other face.
    TwoLengths { length1: f64, length2: f64 },
    /// `length` on the reference side; `angle` (radians) between the chamfer
    /// face and the face carrying `length`.
    LengthAngle { length: f64, angle: f64 },
    /// `chord` across the chamfer face, from face to face; `angle` as above.
    /// Along edges whose faces are curved the length is worked out from the
    /// faces as they stand at the edge.
    ChordAngle { chord: f64, angle: f64 },
    /// `height` from the edge straight down to the chamfer face; `angle` as
    /// above.
    HeightAngle { height: f64, angle: f64 },
}

impl ChamferMode {
    /// The mode as lengths on the faces, for an edge whose faces lie at the
    /// angle `between` to each other.
    pub(super) fn on_faces(self, between: f64) -> ChamferMode {
        match self {
            ChamferMode::ChordAngle { chord, angle } => ChamferMode::LengthAngle {
                length: chord * (between + angle).sin() / between.sin(),
                angle,
            },
            ChamferMode::HeightAngle { height, angle } => ChamferMode::LengthAngle {
                length: height / angle.sin(),
                angle,
            },
            mode => mode,
        }
    }
}

/// Which edges are chamfered besides the given ones (Propagation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Propagation {
    /// Edges that continue a given edge tangentially (and share a face with
    /// it) are added, repeatedly: the whole tangent chain is chamfered.
    #[default]
    Tangency,
    /// Only the given edges. Where a given edge is continued tangentially
    /// by an edge that is not given, its chamfer stops on the plane
    /// perpendicular to the edge there, leaving a step face
    /// ([`ChamferFace::End`]).
    Minimal,
}

/// A chamfer request.
#[derive(Clone, Debug, PartialEq)]
pub struct ChamferSpec {
    pub mode: ChamferMode,
    /// The face carrying length 1. It must be next to at least one edge of
    /// every chain. Without it, length 1 lies on the face that uses the first
    /// edge of each chain in its own direction; along a chain the side is
    /// kept.
    pub reference: Option<FaceId>,
    /// Whether tangent continuations are chamfered too.
    pub propagation: Propagation,
    /// Length 1 goes on the other face of every chain: the face opposite
    /// the one `reference` (or, without it, the first edge's direction)
    /// picks. Changes nothing when both lengths are equal.
    pub reversed: bool,
    /// Edges whose chain is reversed on its own, on top of `reversed`
    /// (the per-edge arrow): length 1 goes on the other face of every
    /// chain holding one of them.
    pub flipped: Vec<EdgeId>,
    /// Where the chamfer stops (limiting elements), as an edge
    /// fillet's.
    pub limits: Vec<FilletLimit>,
    /// On a face too narrow for it the chamfer ends at the far edge, with
    /// this kept. `None`: such a chamfer does not fit.
    pub hold: Option<Hold>,
}

impl ChamferSpec {
    /// Equal lengths on both faces.
    pub fn symmetric(length: f64) -> ChamferSpec {
        ChamferSpec::lengths(length, length)
    }

    pub fn lengths(length1: f64, length2: f64) -> ChamferSpec {
        ChamferSpec {
            mode: ChamferMode::TwoLengths { length1, length2 },
            reference: None,
            propagation: Propagation::Tangency,
            reversed: false,
            flipped: Vec::new(),
            limits: Vec::new(),
            hold: None,
        }
    }

    pub fn length_angle(length: f64, angle: f64) -> ChamferSpec {
        ChamferSpec {
            mode: ChamferMode::LengthAngle { length, angle },
            reference: None,
            propagation: Propagation::Tangency,
            reversed: false,
            flipped: Vec::new(),
            limits: Vec::new(),
            hold: None,
        }
    }

    // The builders take `&self` (the spec holds a list, so it is not
    // `Copy`): one spec can be varied many times.
    pub fn with_reference(&self, face: FaceId) -> ChamferSpec {
        ChamferSpec {
            reference: Some(face),
            ..self.clone()
        }
    }

    pub fn with_propagation(&self, propagation: Propagation) -> ChamferSpec {
        ChamferSpec {
            propagation,
            ..self.clone()
        }
    }

    pub fn with_reversed(&self, reversed: bool) -> ChamferSpec {
        ChamferSpec {
            reversed,
            ..self.clone()
        }
    }

    /// The chains through `flipped` have their sides swapped on their own.
    pub fn with_flipped(&self, flipped: Vec<EdgeId>) -> ChamferSpec {
        ChamferSpec {
            flipped,
            ..self.clone()
        }
    }

    /// The chamfer stops at `limits`.
    pub fn with_limits(&self, limits: Vec<FilletLimit>) -> ChamferSpec {
        ChamferSpec {
            limits,
            ..self.clone()
        }
    }

    /// What stays where a face is too narrow.
    pub fn with_hold(&self, hold: Option<Hold>) -> ChamferSpec {
        ChamferSpec {
            hold,
            ..self.clone()
        }
    }

    /// Whether the chain of `edges` puts length 1 on the other face.
    pub(super) fn swaps(&self, edges: impl IntoIterator<Item = EdgeId>) -> bool {
        let flipped = edges.into_iter().any(|e| self.flipped.contains(&e));
        self.reversed ^ flipped
    }

    pub(super) fn validate(&self) -> Result<(), ChamferError> {
        let length = |l: f64| {
            if !l.is_finite() || l <= 10.0 * tol::LINEAR || l >= tol::MODEL_SIZE {
                Err(ChamferError::BadValue("the length must be positive"))
            } else {
                Ok(())
            }
        };
        match self.mode {
            ChamferMode::TwoLengths { length1, length2 } => {
                length(length1)?;
                length(length2)
            }
            ChamferMode::LengthAngle { length: l, angle }
            | ChamferMode::ChordAngle { chord: l, angle }
            | ChamferMode::HeightAngle { height: l, angle } => {
                length(l)?;
                if !angle.is_finite() || angle <= 1e-6 || angle >= PI - 1e-6 {
                    Err(ChamferError::BadValue("the angle must be in (0°, 180°)"))
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Whether the side of length 1 matters.
    pub(super) fn symmetric_lengths(&self) -> bool {
        matches!(self.mode, ChamferMode::TwoLengths { length1, length2 } if length1 == length2)
    }
}

/// Where a face of the result comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChamferFace {
    /// A face of the input; `modified` when it was trimmed (or, at concave
    /// chamfers, extended).
    Input { face: FaceId, modified: bool },
    /// The chamfer face of input edge `edge`; `merged` lists further
    /// chamfered edges whose chamfer faces lie on the same surface and were
    /// joined into it (collinear pieces of one chain).
    Chamfer { edge: EdgeId, merged: Vec<EdgeId> },
    /// The triangular face at input vertex `vertex`, where three chamfered
    /// edges meet.
    Corner { vertex: VertexId },
    /// With [`Propagation::Minimal`]: the step face where the chamfer of
    /// input edge `edge` stops at its vertex `vertex`, because the edge that
    /// continues it tangentially there is not chamfered. A triangle in the
    /// plane perpendicular to the edge at the vertex.
    End { edge: EdgeId, vertex: VertexId },
    /// The end face where the chamfer of input edge `edge` stops at the
    /// limit `limit` of its request, at end `side` of the stretch.
    Stop {
        edge: EdgeId,
        limit: usize,
        side: usize,
    },
}

/// A chamfered solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Chamfered {
    /// Passes [`check_solid`].
    pub solid: Solid,
    /// For every face of `solid`, where it comes from.
    pub faces: Vec<ChamferFace>,
    /// The chamfered input edges: the requested ones and the tangent
    /// continuations added by propagation, in that order.
    pub edges: Vec<EdgeId>,
}

/// Why a chamfer cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum ChamferError {
    /// No edge was given.
    NoEdges,
    /// A length or angle out of range.
    BadValue(&'static str),
    /// The edge is not an edge of the solid.
    UnknownEdge(EdgeId),
    /// The input fails [`check_solid`].
    InvalidInput(Vec<Defect>),
    /// The edge (between `faces`) is of a kind that is not supported.
    Unsupported {
        edge: EdgeId,
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The chamfered edges meet at `vertex` (of `faces`) in a way not
    /// supported yet.
    UnsupportedVertex {
        vertex: VertexId,
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The reference face is not next to any edge of a chain.
    ReferenceNotAdjacent { face: FaceId, edge: EdgeId },
    /// The chamfer does not fit: it would consume, split or reach beyond
    /// these input faces.
    DoesNotFit { faces: Vec<FaceId> },
    /// A boolean of the tools failed.
    Boolean(BooleanError),
    /// The result failed the checker (a bug; never returned as a solid).
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ChamferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChamferError::NoEdges => write!(f, "no edge to chamfer"),
            ChamferError::BadValue(what) => write!(f, "{what}"),
            ChamferError::UnknownEdge(e) => write!(f, "edge {e} is not an edge of the solid"),
            ChamferError::InvalidInput(d) => {
                write!(f, "the input is not a valid solid ({} defects)", d.len())
            }
            ChamferError::Unsupported { edge, faces, what } => {
                write!(f, "edge {edge} between faces {faces:?}: {what}")
            }
            ChamferError::UnsupportedVertex {
                vertex,
                faces,
                what,
            } => write!(f, "vertex {vertex} of faces {faces:?}: {what}"),
            ChamferError::ReferenceNotAdjacent { face, edge } => write!(
                f,
                "the reference face {face} is not next to the chain of edge {edge}"
            ),
            ChamferError::DoesNotFit { faces } => {
                write!(f, "the chamfer does not fit on faces {faces:?}")
            }
            ChamferError::Boolean(e) => write!(f, "chamfer boolean: {e}"),
            ChamferError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for ChamferError {}
