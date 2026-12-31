// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a sheet metal operation is refused.

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum SheetError {
    BadValue(&'static str),
    /// The profile has no closed loop.
    NoProfile,
    /// The profile has several separate domains; a wall needs exactly one.
    SeveralDomains(usize),
    UnknownWall(usize),
    UnknownEdge(EdgeRef),
    /// The edge is an arc, a spline or a circle.
    NotStraight(EdgeRef),
    /// The edge already carries a bend.
    AlreadyBent(EdgeRef),
    /// A neighbouring edge is the edge the wall was bent up from: cutting
    /// this edge back would cut into that bend.
    NeighbourBent(EdgeRef),
    /// The bend does not fit: the support or the new wall is too short for
    /// it, or something lies where the support is cut back.
    DoesNotFit {
        edge: EdgeRef,
        what: &'static str,
    },
    Unsupported {
        edge: EdgeRef,
        what: &'static str,
    },
    /// A cutout or a bend line that cannot be made, and why.
    Refused(&'static str),
    /// Walls overlap in the flat pattern.
    FlatOverlap,
    Boolean(BooleanError),
    InvalidResult(Vec<Defect>),
}

impl std::fmt::Display for SheetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SheetError::BadValue(what) => write!(f, "{what}"),
            SheetError::NoProfile => write!(f, "the profile has no closed loop"),
            SheetError::SeveralDomains(n) => write!(
                f,
                "the profile has {n} separate areas; a wall needs exactly one"
            ),
            SheetError::UnknownWall(w) => write!(f, "there is no wall {w}"),
            SheetError::UnknownEdge(e) => write!(f, "wall {} has no edge {}", e.wall, e.edge),
            SheetError::NotStraight(e) => write!(
                f,
                "edge {} of wall {} is not straight; a bend needs a straight edge",
                e.edge, e.wall
            ),
            SheetError::AlreadyBent(e) => {
                write!(f, "edge {} of wall {} already has a bend", e.edge, e.wall)
            }
            SheetError::NeighbourBent(e) => write!(
                f,
                "edge {} of wall {} meets the bend this wall stands on; a wall cannot be bent there",
                e.edge, e.wall
            ),
            SheetError::DoesNotFit { edge, what } => {
                write!(f, "edge {} of wall {}: {what}", edge.edge, edge.wall)
            }
            SheetError::Unsupported { edge, what } => write!(
                f,
                "edge {} of wall {}: {what} is not supported yet",
                edge.edge, edge.wall
            ),
            SheetError::Refused(what) => write!(f, "{what}"),
            SheetError::FlatOverlap => write!(f, "walls overlap in the flat pattern"),
            SheetError::Boolean(e) => write!(f, "uniting walls and bends: {e}"),
            SheetError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for SheetError {}
