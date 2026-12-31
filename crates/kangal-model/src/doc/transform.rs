// SPDX-License-Identifier: AGPL-3.0-or-later
//! A reference to an element, and the data of the transformation features
//! (docs/design/features.md).

pub use kangal_sketch::refs::Reference;
use serde::{Deserialize, Serialize};

/// How a Translation gives its vector (the Vector Definition list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranslationMode {
    /// A direction element and a distance along it.
    #[default]
    Direction,
    /// The vector's X, Y and Z.
    Coordinates,
    /// From a start point to an end point.
    PointToPoint,
}

impl TranslationMode {
    /// In the list's order (Direction, distance; Point to point; Coordinates).
    pub const ALL: [TranslationMode; 3] = [
        TranslationMode::Direction,
        TranslationMode::PointToPoint,
        TranslationMode::Coordinates,
    ];
}

/// Moves the whole body along a vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Translation {
    pub mode: TranslationMode,
    /// `Direction`: a plane or planar face (its normal), a straight edge or
    /// a sketch line (start to end). Kept, but unused, in the other mode.
    pub direction: Option<Reference>,
    /// `Direction`: mm along the direction (negative goes the other way).
    pub distance: f64,
    /// `Coordinates`: the vector, mm.
    pub vector: glam::DVec3,
    /// `PointToPoint`: the start point and the end point (points, vertices,
    /// sketch points); the vector goes from the first to the second.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Reference>,
}

/// How a Rotation gives its axis and angle (Definition Mode).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotationMode {
    /// An axis and an angle.
    #[default]
    AxisAngle,
    /// An axis and two elements: the turn about the axis that takes the first
    /// element to the second.
    AxisTwoElements,
    /// Three points: about the axis through the second, normal to the plane of
    /// the three, by the angle from the first to the third.
    ThreePoints,
}

impl RotationMode {
    /// In the list's order.
    pub const ALL: [RotationMode; 3] = [
        RotationMode::AxisAngle,
        RotationMode::AxisTwoElements,
        RotationMode::ThreePoints,
    ];

    fn is_default(&self) -> bool {
        *self == RotationMode::AxisAngle
    }
}

/// Turns the whole body about an axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rotation {
    #[serde(default, skip_serializing_if = "RotationMode::is_default")]
    pub mode: RotationMode,
    /// A straight edge, a sketch line or a cylindrical / conical face (its
    /// axis). Unused (and usually `None`) in `ThreePoints`.
    #[serde(default)]
    pub axis: Option<Reference>,
    /// Radians, right-handed about the axis direction (`AxisAngle`).
    pub angle: f64,
    /// `AxisTwoElements`: the first and the second element (a point, vertex
    /// or sketch point; a straight edge or line; a plane or planar face).
    /// `ThreePoints`: the three points.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<Reference>,
}

impl Rotation {
    /// Every reference the rotation's mode uses.
    pub fn used(&self) -> Vec<&Reference> {
        let mut out: Vec<&Reference> = match self.mode {
            RotationMode::ThreePoints => Vec::new(),
            _ => self.axis.iter().collect(),
        };
        if self.mode != RotationMode::AxisAngle {
            out.extend(self.elements.iter());
        }
        out
    }

    /// Every reference it holds, for remapping.
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.axis.iter_mut().chain(self.elements.iter_mut())
    }
}

impl Translation {
    /// Every reference the translation's mode uses.
    pub fn used(&self) -> Vec<&Reference> {
        match self.mode {
            TranslationMode::Direction => self.direction.iter().collect(),
            TranslationMode::Coordinates => Vec::new(),
            TranslationMode::PointToPoint => self.points.iter().collect(),
        }
    }

    /// Every reference it holds, for remapping.
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.direction.iter_mut().chain(self.points.iter_mut())
    }
}

/// Replaces the whole body by its symmetric image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symmetry {
    /// A plane or planar face (mirror), a point or vertex (point symmetry),
    /// or a straight edge or sketch line (half turn about it).
    pub reference: Reference,
}

/// Scales the whole body about a point (uniformly) or a plane (along its
/// normal): Scaling (transform.md §8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scaling {
    /// A point or vertex (uniform about it), or a plane or planar face
    /// (along its normal, the plane fixed).
    pub reference: Reference,
    /// The factor, > 0.
    pub ratio: f64,
}

/// Moves the whole body from one axis system to another (Axis To Axis,
/// docs/design/axis-to-axis-affinity.md): the rigid motion that takes the
/// reference system onto the target system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisToAxis {
    /// The axis system the body is placed by now: an axis system feature,
    /// or a part of one (its origin, an axis or a plane stands for it), or
    /// a part of the part origin (the part's axes).
    pub reference: Reference,
    /// The axis system the body goes to, given as the reference is.
    pub target: Reference,
}

/// Stretches the whole body by its own ratio along each axis of an axis system
/// (Affinity, docs/design/axis-to-axis-affinity.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Affinity {
    /// The origin of the axis system: a point, vertex or sketch point;
    /// `None`: the part origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Reference>,
    /// The XY plane: a plane or planar face; `None`: the part's XY plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// The X axis, projected into the XY plane: a line, a straight edge
    /// or an axis; `None`: the part's X axis projected into the plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Reference>,
    /// The ratios along X, Y and Z, each > 0 (1: unchanged).
    pub ratios: [f64; 3],
}

impl Affinity {
    /// Every reference it holds.
    pub fn used(&self) -> Vec<&Reference> {
        self.origin
            .iter()
            .chain(self.plane.iter())
            .chain(self.axis.iter())
            .collect()
    }

    /// Every reference it holds, for remapping.
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.origin
            .iter_mut()
            .chain(self.plane.iter_mut())
            .chain(self.axis.iter_mut())
    }
}
