// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a draft beyond one angle about a neutral element is made from:
//! angles at places of the neutral line, or a round the wall turns about
//! (docs/design/draft_angle.md §1.5, §1.6).

use super::{DraftAngle, FeatureId};
use crate::naming::Meet;
use serde::{Deserialize, Serialize};

/// The keys of the rows of the angles at places, in the order the places
/// were picked: a draft holds at most this many.
pub const DRAFT_POINT_ROWS: &[&str] = &[
    "f_draft_angle_point_1",
    "f_draft_angle_point_2",
    "f_draft_angle_point_3",
    "f_draft_angle_point_4",
    "f_draft_angle_point_5",
    "f_draft_angle_point_6",
    "f_draft_angle_point_7",
    "f_draft_angle_point_8",
];

/// A draft angle at a vertex, or at a point of an edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AngleAt {
    /// The vertex; with `at`, the edge the point lies on.
    pub vertex: Meet,
    /// The angle there, in radians.
    pub angle: f64,
    /// Where on the edge the point was picked; projected onto it at every
    /// update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<glam::DVec3>,
}

/// The kinds of draft a [`DraftAngle`] can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DraftKind {
    /// One angle about the neutral element.
    #[default]
    Constant,
    /// Angles at places of the neutral line.
    Variable,
    /// About a round, from the line where the round has the angle.
    Round,
}

impl DraftKind {
    pub const ALL: [DraftKind; 3] = [DraftKind::Constant, DraftKind::Variable, DraftKind::Round];
}

impl DraftAngle {
    pub fn kind(&self) -> DraftKind {
        match (self.from_round, self.points.is_empty()) {
            (true, _) => DraftKind::Round,
            (false, false) => DraftKind::Variable,
            (false, true) => DraftKind::Constant,
        }
    }

    /// Makes room for the data of `kind`: what it does not use goes.
    pub fn become_kind(&mut self, kind: DraftKind) {
        let round = kind == DraftKind::Round;
        if round != self.from_round {
            self.faces.clear();
        }
        self.from_round = round;
        if kind != DraftKind::Variable {
            self.points.clear();
        }
        if round {
            self.by_neutral = false;
            self.all_walls = false;
            self.neutral = None;
            self.parting_is_neutral = false;
            self.both_sides = false;
        }
    }

    /// The features whose faces the places of the angles name.
    pub(super) fn point_features(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let faces = self.points.iter().flat_map(|p| &p.vertex.faces);
        faces.map(|f| f.feature)
    }
}
