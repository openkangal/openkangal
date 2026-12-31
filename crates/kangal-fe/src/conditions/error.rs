// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a load or a support is refused. Design:
//! `docs/design/fe-conditions.md`.

use super::Unsettled;
use crate::FeError;
use std::fmt;

/// A load, support or solution that is refused rather than guessed.
#[derive(Debug, PartialEq)]
pub enum ConditionError {
    Fe(FeError),
    /// This value is not finite, or has the wrong sign.
    BadValue(&'static str),
    /// Nothing is selected: no faces, nodes or edges.
    Empty(&'static str),
    WrongLength {
        expected: usize,
        got: usize,
    },
    /// The faces do not lie on one cylinder around the axis.
    NotACylinder,
    /// No part of the faces can carry the bearing force by pressing.
    NoBearing,
    /// A bearing force has a part along the axis of the cylinder.
    AxialBearing,
    /// The nodes do not form simple curves.
    NotACurve,
    /// The point is not in the mesh.
    PointOutside,
    /// Radial and tangential directions do not exist at this node.
    NodeOnAxis(u32),
    /// The node is not in the plane of symmetry.
    NodeOffPlane(u32),
    /// Two supports ask for different displacements of this node.
    Conflict(u32),
    /// The part can still move as a rigid body, in so many ways.
    FreeMotions(usize),
    /// The mesh has so many pieces that do not touch.
    SeparatePieces(usize),
    /// The node belongs to no element.
    LooseNode(u32),
    /// The loads lift the part off supports that only press.
    LiftsOff,
    /// What presses on such supports did not stand still in so many rounds.
    NotSettled(usize),
    /// The selection has no extent to carry a moment or a support.
    Degenerate,
}

impl From<FeError> for ConditionError {
    fn from(e: FeError) -> Self {
        ConditionError::Fe(e)
    }
}

impl From<Unsettled> for ConditionError {
    fn from(e: Unsettled) -> Self {
        match e {
            Unsettled::LiftsOff => ConditionError::LiftsOff,
            Unsettled::Rounds(n) => ConditionError::NotSettled(n),
        }
    }
}

impl fmt::Display for ConditionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ConditionError::*;
        match self {
            Fe(e) => write!(f, "{e}"),
            BadValue(what) => write!(f, "{what} is not a usable value"),
            Empty(what) => write!(f, "no {what} selected"),
            WrongLength { expected, got } => write!(f, "{expected} values needed, {got} given"),
            NotACylinder => write!(f, "the faces do not lie on one cylinder around the axis"),
            NoBearing => write!(f, "the faces cannot carry this force by pressing on them"),
            AxialBearing => write!(
                f,
                "a bearing load cannot act along the axis of the cylinder"
            ),
            NotACurve => write!(f, "the nodes do not form a curve"),
            PointOutside => write!(f, "the point is not in the part"),
            NodeOnAxis(n) => write!(f, "node {n} lies on the axis and has no radial direction"),
            NodeOffPlane(n) => write!(f, "node {n} is not in the plane of symmetry"),
            Conflict(_) => write!(
                f,
                "two restraints that stand on the same face, edge or corner move it by different \
                 amounts: change one of them, or take the shared place out of it"
            ),
            FreeMotions(n) => write!(f, "the part can still move freely in {n} ways"),
            SeparatePieces(n) => write!(f, "the mesh has {n} separate pieces"),
            LooseNode(n) => write!(f, "node {n} belongs to no element"),
            LiftsOff => write!(
                f,
                "the loads lift the part off the supports that only press, and nothing else \
                 holds it"
            ),
            NotSettled(n) => write!(
                f,
                "what presses on the supports that only press did not settle within {n} rounds"
            ),
            Degenerate => write!(f, "the selection is too small or flat for this"),
        }
    }
}

impl std::error::Error for ConditionError {}
