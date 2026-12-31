// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored data of walls that are told by their neighbours
//! (docs/design/sheetmetal-walls.md): where a bend lies on its edge, leaning
//! ends, up to a face, the angle by a face, the forms of a hem, and Close
//! Corner.

use crate::doc::{is_default, FeatureId, Reference};
use crate::naming::Meet;
use serde::{Deserialize, Serialize};

/// What lies at the edge a Wall On Edge is made on; the clearance and an
/// inverted material side are added to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmBendPlace {
    /// The outer mould line: the material lies inside the edge.
    #[default]
    Mould,
    /// The bend: the wall it stands on keeps its length.
    Bend,
    /// The outermost point of the bend and the wall.
    Outermost,
}

impl SmBendPlace {
    pub(super) fn kernel(self) -> kangal_kernel::sheet::BendStart {
        use kangal_kernel::sheet::BendStart;
        match self {
            SmBendPlace::Mould => BendStart::Mould,
            SmBendPlace::Bend => BendStart::Bend,
            SmBendPlace::Outermost => BendStart::Outermost,
        }
    }
}

/// How far the ends of a wall lean from square to its edge, radians: more than
/// 0 and the wall gets wider upwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmEnds {
    /// At the start of the edge (parameter `StartLean`).
    pub start: f64,
    /// At its end (parameter `EndLean`).
    pub end: f64,
}

/// The plane or flat face a wall goes up to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmUpTo {
    /// `None` until one is picked.
    #[serde(default)]
    pub face: Option<Reference>,
    /// How far before it the wall stops, mm (parameter `UpToOffset`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: f64,
}

/// The face or plane a wall takes its angle from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmAngleBy {
    /// `None` until one is picked.
    #[serde(default)]
    pub face: Option<Reference>,
    /// The wall stands square to it; otherwise parallel.
    #[serde(default, skip_serializing_if = "is_default")]
    pub square: bool,
}

/// How a hem is folded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmHemForm {
    /// By its bend radius.
    #[default]
    Radius,
    /// Open, by the gap between the two layers.
    Open,
    /// Pressed shut.
    Closed,
    /// Rolled round a wire.
    Rolled,
}

/// How Close Corner makes two walls meet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmCloseForm {
    /// Both end where their inner faces meet.
    #[default]
    Edges,
    /// One goes over the end of the other.
    Over,
}

/// Close Corner: walls on neighbouring edges drawn on, or cut back, until they
/// meet at their corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmClose {
    /// Edges at the ends of walls, by name in the body before the feature: one
    /// for each corner. With `Over` the wall that has the edge goes over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<Meet>,
    /// All corners there are at each update, but not `ends`; off: the `ends`
    /// alone.
    #[serde(default)]
    pub all: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub form: SmCloseForm,
    /// With `Over`: how much of the other wall's end is covered, 0 to 1
    /// (parameter `Cover`).
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub cover: f64,
    /// With `Over`: the other wall of every corner goes over.
    #[serde(default, skip_serializing_if = "is_default")]
    pub swap: bool,
    /// The gap that stays open, mm (parameter `Gap`).
    pub gap: f64,
}

fn whole() -> f64 {
    1.0
}

fn is_whole(v: &f64) -> bool {
    *v == whole()
}

impl SmClose {
    /// The values a new dialog starts with, in a sheet of `thickness`: a tenth
    /// of it stays open.
    pub fn new(thickness: f64) -> SmClose {
        SmClose {
            ends: Vec::new(),
            all: true,
            form: SmCloseForm::Edges,
            cover: 1.0,
            swap: false,
            gap: 0.1 * thickness,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let faces = self.ends.iter().flat_map(|m| &m.faces);
        faces.map(|n| n.feature)
    }
}

/// The angle of one line of a Bend From Flat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmLineAngle {
    /// The line in the sketch.
    pub line: crate::sketch::ElementId,
    /// The angle between the two walls after the bend, radians.
    pub angle: f64,
}
