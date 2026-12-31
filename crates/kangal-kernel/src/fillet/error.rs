// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a fillet is refused (docs/design/fillet.md §1).

use crate::boolean::BooleanError;
use crate::brep::{EdgeId, FaceId, VertexId};
use crate::check::Defect;
use std::fmt;

/// Why a fillet cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum FilletError {
    /// No edge was given.
    NoEdges,
    /// The radius (or the width) is not a positive length.
    BadRadius,
    /// The parameter of the section's shape is out of
    /// [`SectionShape::RANGE`].
    BadShape,
    /// A setback at a corner is not a positive length.
    BadSetback,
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
    /// The filleted edges meet at `vertex` (of `faces`) in a way not
    /// supported yet.
    UnsupportedVertex {
        vertex: VertexId,
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The setback of `edge` at the corner `vertex` is shorter than `least`
    /// (mm), where the fillets beside the edge have parted from its own.
    Setback {
        vertex: VertexId,
        edge: EdgeId,
        least: f64,
    },
    /// The fillet does not fit: it would consume, split or reach beyond
    /// these input faces.
    DoesNotFit { faces: Vec<FaceId> },
    /// A boolean of the tools failed.
    Boolean(BooleanError),
    /// The result failed the checker (a bug; never returned as a solid).
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for FilletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilletError::NoEdges => write!(f, "no edge to fillet"),
            FilletError::BadRadius => write!(f, "the radius must be positive"),
            FilletError::BadShape => write!(f, "the section's parameter is out of range"),
            FilletError::BadSetback => write!(f, "a setback must be positive"),
            FilletError::UnknownEdge(e) => write!(f, "edge {e} is not an edge of the solid"),
            FilletError::InvalidInput(d) => {
                write!(f, "the input is not a valid solid ({} defects)", d.len())
            }
            FilletError::Unsupported { edge, faces, what } => {
                write!(f, "edge {edge} between faces {faces:?}: {what}")
            }
            FilletError::UnsupportedVertex {
                vertex,
                faces,
                what,
            } => write!(f, "vertex {vertex} of faces {faces:?}: {what}"),
            FilletError::Setback {
                vertex,
                edge,
                least,
            } => write!(
                f,
                "vertex {vertex}: the setback of edge {edge} must be at least {least:.3} mm"
            ),
            FilletError::DoesNotFit { faces } => {
                write!(f, "the fillet does not fit on faces {faces:?}")
            }
            FilletError::Boolean(e) => write!(f, "fillet boolean: {e}"),
            FilletError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for FilletError {}
