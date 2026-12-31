// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored data of the steps on a finished sheet (docs/design/
//! sheetmetal-steps.md): Sheet Corners, Wall Outline, and where a Cutout drawn
//! in the flat belongs.

use crate::doc::{is_default, FeatureId};
use crate::naming::{FaceName, Meet};
use serde::{Deserialize, Serialize};

/// What Sheet Corners makes of a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmCornerShape {
    /// An arc tangent to both edges.
    #[default]
    Round,
    /// A straight cut.
    Cut,
}

/// Sheet Corners: free corners of a sheet, rounded or cut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmCorners {
    #[serde(default, skip_serializing_if = "is_default")]
    pub shape: SmCornerShape,
    /// The radius, or what a cut takes off both edges, mm (parameter `Size`).
    pub size: f64,
    /// What a cut takes off the edge after the corner, when it is not `size`
    /// too, mm (parameter `SecondSize`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<f64>,
    /// All free corners there are at each update, but not `corners`; off: the
    /// `corners` alone.
    #[serde(default)]
    pub all: bool,
    /// With `all`: the corners of openings too.
    #[serde(default, skip_serializing_if = "is_default")]
    pub openings: bool,
    /// With `all`: also the corners where the outline goes inwards.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hollow: bool,
    /// With `all`: a corner beside an edge shorter than this, mm, is left alone
    /// (parameter `SkipBelow`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub skip_below: f64,
    /// Corners as edges through the thickness, by name in the body before the
    /// feature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<Meet>,
    /// A corner too large for its edges becomes as large as they allow;
    /// otherwise it is refused.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fit: bool,
}

impl SmCorners {
    /// The values a new dialog starts with, in a sheet of `thickness`.
    pub fn new(thickness: f64) -> SmCorners {
        SmCorners {
            shape: SmCornerShape::Round,
            size: thickness,
            second: None,
            all: true,
            openings: false,
            hollow: false,
            skip_below: 0.0,
            corners: Vec::new(),
            fit: false,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let faces = self.corners.iter().flat_map(|m| &m.faces);
        faces.map(|n| n.feature)
    }
}

/// Wall Outline: a wall takes the outline of a sketch.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmOutline {
    /// The sketch, on the wall or a plane parallel to it; `None` until one is
    /// picked.
    pub sketch: Option<FeatureId>,
}

impl SmOutline {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

/// Where the sketch of a Cutout that is drawn in the flat sheet belongs.
/// Worked out once, when the cutout is made; from then on the opening goes with
/// its wall or bend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmFlatHome {
    /// A face of the wall, or of the bend, by name in the body before.
    pub face: FaceName,
    /// In a bend: how far across it the middle of the first area lies, 0 at
    /// the side of the support, 1 at the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    /// The map from the flat sheet to the coordinates of the wall (of the
    /// support, for a bend): where the flat origin goes, mm, and the
    /// direction of the flat x axis.
    pub origin: [f64; 2],
    pub axis: [f64; 2],
}
