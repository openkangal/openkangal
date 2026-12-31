// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored data of Rolled Wall, Transition and Sheet from Solid
//! (docs/design/sheetmetal-rolled.md, docs/design/sheetmetal-from-solid.md).

use crate::doc::{is_default, FeatureId, SheetMetalParameters};
use crate::naming::{FaceName, Meet};
use serde::{Deserialize, Serialize};

/// Which face of a round sheet a drawn size is that of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmRollSize {
    Inner,
    Middle,
    #[default]
    Outer,
}

/// Rolled Wall: a tube, a part of one or a cone, standing on a circle or an arc.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmRolled {
    /// The sketch with one circle or one arc; `None` until one is picked.
    pub sketch: Option<FeatureId>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: SmRollSize,
    /// Along the normal of the sketch, mm (parameter `Length`); the height of a
    /// cone.
    pub length: f64,
    /// Of a tube, the other way, mm (parameter `SecondLength`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub back: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub reverse: bool,
    /// The diameter at the other end, mm (parameter `OtherDiameter`): a cone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<f64>,
    /// The ends of a cone are cut across its axis, not square to the sheet.
    #[serde(default, skip_serializing_if = "is_default")]
    pub level: bool,
    /// The width of the slit in a whole turn, mm (parameter `Slit`); 0: closed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub slit: f64,
    /// Where the seam of a whole turn is, radians from the first axis of the
    /// sketch (parameter `Seam`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub seam: f64,
    /// Straight pieces of a tube before and after the round, mm (parameters
    /// `StartStraight` and `EndStraight`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub straight: [f64; 2],
}

impl Default for SmRolled {
    fn default() -> Self {
        SmRolled {
            sketch: None,
            size: SmRollSize::Outer,
            length: 50.0,
            back: 0.0,
            reverse: false,
            other: None,
            level: false,
            slit: 0.0,
            seam: 0.0,
            straight: [0.0; 2],
        }
    }
}

impl SmRolled {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

/// Transition: the piece between two closed outlines on parallel planes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmTransition {
    /// The sketches of the two ends, each one convex outline of lines and arcs
    /// or a circle: the middle layer of the sheet.
    pub ends: [Option<FeatureId>; 2],
    /// Folds in a quarter of an arc; `None`: rolled smoothly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folds: Option<u32>,
    /// The inner radius of the folds, mm (parameter `BendRadius`); `None`: the
    /// part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// Which way the seam looks, radians from the first axis of the first sketch
    /// (parameter `Seam`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub seam: f64,
}

impl Default for SmTransition {
    fn default() -> Self {
        SmTransition {
            ends: [None; 2],
            folds: Some(4),
            radius: None,
            seam: 0.0,
        }
    }
}

impl SmTransition {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.ends.iter().copied().flatten()
    }
}

/// Sheet from Solid: the body before it read as a sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmFromSolid {
    /// The face that stays where it is when the sheet is laid flat; `None`: the
    /// largest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<FaceName>,
    /// Sharp edges to cut open; of the others so many are opened that the rest
    /// can be laid flat, the shortest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<Meet>,
    /// The inner radius of the bends at sharp edges, mm (parameter
    /// `BendRadius`); `None`: the part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// What stays open between walls at an opened edge, mm (parameter `Gap`);
    /// `None`: a tenth of the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
}

impl SmFromSolid {
    pub fn radius(&self, p: &SheetMetalParameters) -> f64 {
        self.radius.unwrap_or(p.bend_radius)
    }

    pub fn gap(&self, p: &SheetMetalParameters) -> f64 {
        self.gap.unwrap_or(0.1 * p.thickness)
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let edges = self.open.iter().flat_map(|m| &m.faces);
        self.base.iter().chain(edges).map(|f| f.feature)
    }
}
