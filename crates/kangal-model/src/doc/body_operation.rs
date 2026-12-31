// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the boolean operations between bodies (docs/design/features.md §12).

use super::{FeatureId, FeatureKind};
use serde::{Deserialize, Serialize};

/// What a boolean feature (Add, Remove, Intersect, Assemble) does with the
/// body it operates (docs/design/features.md §12). The feature lies in the
/// target body; the operated body is shown under it in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyOperation {
    /// The operated body (a `FeatureKind::Body`, never the main body).
    pub body: FeatureId,
}

/// The four boolean features between bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanOp {
    Add,
    Remove,
    Intersect,
    /// Behaves as Add while bodies hold positive material only; a kind of
    /// its own so that the sign rule can come later.
    Assemble,
}

impl BooleanOp {
    pub const ALL: [BooleanOp; 4] = [
        BooleanOp::Add,
        BooleanOp::Remove,
        BooleanOp::Intersect,
        BooleanOp::Assemble,
    ];

    /// The base of feature names (`Add` -> `Add.1`).
    pub fn base(self) -> &'static str {
        match self {
            BooleanOp::Add => "Add",
            BooleanOp::Remove => "Remove",
            BooleanOp::Intersect => "Intersect",
            BooleanOp::Assemble => "Assemble",
        }
    }

    /// The command id.
    pub fn command(self) -> &'static str {
        match self {
            BooleanOp::Add => "boolean_add",
            BooleanOp::Remove => "boolean_remove",
            BooleanOp::Intersect => "boolean_intersect",
            BooleanOp::Assemble => "boolean_assemble",
        }
    }

    /// The feature kind of this operation on `body`.
    pub fn kind(self, body: FeatureId) -> FeatureKind {
        let op = BodyOperation { body };
        match self {
            BooleanOp::Add => FeatureKind::Add(op),
            BooleanOp::Remove => FeatureKind::Remove(op),
            BooleanOp::Intersect => FeatureKind::Intersect(op),
            BooleanOp::Assemble => FeatureKind::Assemble(op),
        }
    }
}
