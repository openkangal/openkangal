// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an Edge Fillet holds for single edges and for the corners where its
//! edges meet: radii of their own, and the patch that closes a corner with the
//! setbacks it begins at (docs/design/fillet-setback.md §1). All optional.

use super::FeatureId;
use crate::naming::{FaceName, Meet};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The dialog rows of the edges with a size of their own, in order: a fillet
/// holds at most this many.
pub const OWN_SIZE_ROWS: &[&str] = &[
    "f_fillet_own_1",
    "f_fillet_own_2",
    "f_fillet_own_3",
    "f_fillet_own_4",
    "f_fillet_own_5",
    "f_fillet_own_6",
    "f_fillet_own_7",
    "f_fillet_own_8",
    "f_fillet_own_9",
    "f_fillet_own_10",
    "f_fillet_own_11",
    "f_fillet_own_12",
];

/// The dialog rows of the edges with a setback of their own, in order.
pub const SETBACK_ROWS: &[&str] = &[
    "f_fillet_setback_1",
    "f_fillet_setback_2",
    "f_fillet_setback_3",
    "f_fillet_setback_4",
    "f_fillet_setback_5",
    "f_fillet_setback_6",
    "f_fillet_setback_7",
    "f_fillet_setback_8",
    "f_fillet_setback_9",
    "f_fillet_setback_10",
    "f_fillet_setback_11",
    "f_fillet_setback_12",
];

/// An edge with a size of its own; it holds along the edge's tangent chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnSize {
    pub edge: Meet,
    /// The radius, or the width where the fillet's size is one (mm).
    pub size: f64,
}

/// How the corners where filleted edges meet are closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CornerKind {
    /// The rolling ball where it closes the corner, else a tangent patch.
    #[default]
    Automatic,
    /// A patch tangent to the fillets and the faces, at every corner.
    Tangent,
    /// A patch that meets them with their curvature.
    Curvature,
}

impl CornerKind {
    /// In the order of the dialog's list.
    pub const ALL: [CornerKind; 3] = [
        CornerKind::Automatic,
        CornerKind::Tangent,
        CornerKind::Curvature,
    ];
}

/// The setback of one edge at one corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeSetback {
    pub edge: Meet,
    /// Where the edge was picked: the corner meant is the nearer one.
    pub at: DVec3,
    /// From the corner along the edge (mm).
    pub length: f64,
}

/// The corners of a fillet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilletCorners {
    #[serde(skip_serializing_if = "crate::doc::is_default")]
    pub kind: CornerKind,
    /// How far from a corner every fillet ends (mm); 0: as proposed for each
    /// edge.
    #[serde(skip_serializing_if = "crate::doc::is_default")]
    pub setback: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<EdgeSetback>,
}

impl FilletCorners {
    pub fn is_default(&self) -> bool {
        *self == FilletCorners::default()
    }

    /// Features the edges are named by.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.own.iter().flat_map(|s| features(&s.edge))
    }

    /// Drops the setbacks of edges named by a feature that is gone.
    pub fn drop_lost(&mut self, is_there: impl Fn(FeatureId) -> bool) {
        self.own.retain(|s| features(&s.edge).all(&is_there));
    }

    pub fn each_name(&mut self, face: &mut dyn FnMut(&mut FaceName)) {
        self.own
            .iter_mut()
            .for_each(|s| s.edge.each_face(&mut *face));
    }
}

pub(super) fn features(edge: &Meet) -> impl Iterator<Item = FeatureId> + '_ {
    edge.faces.iter().map(|f| f.feature)
}
