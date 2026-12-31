// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the Shell, Thickness and Draft Angle features
//! (docs/design/features.md).

use super::{AngleAt, FeatureId, Reference};
use crate::naming::FaceName;
use serde::{Deserialize, Serialize};

/// A shell: the body hollowed into walls, the removed
/// faces left open (docs/design/shell.md). Kept faces move into the
/// material by the inside thickness (or their own) and out of it by the
/// outside thickness; the walls meet at sharp edges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shell {
    /// Default inside thickness (mm).
    pub inside: f64,
    /// Default outside thickness (mm).
    pub outside: f64,
    /// Faces to remove, by name in the body before the shell, in the order
    /// they were selected. Empty: a closed hollow body.
    pub removed: Vec<FaceName>,
    /// Faces with an inside thickness of their own, in the order they were
    /// selected (each a parameter, `OtherThickness.<n>`).
    pub others: Vec<OtherThickness>,
    /// Faces to ignore: left out of the walls, their neighbours extended over
    /// them, for a round thinner than the wall. The outer side keeps them while
    /// there is no outside thickness.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<FaceName>,
}

/// A face of a shell with its own inside thickness.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OtherThickness {
    pub face: FaceName,
    /// Its inside thickness (mm).
    pub thickness: f64,
    /// Shell only: its outside thickness (mm). Absent: the shell's default
    /// outside thickness. Thickness ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<f64>,
}

impl Shell {
    /// The defaults: 1 mm inside, 0 outside, nothing removed.
    pub fn new() -> Shell {
        Shell {
            inside: 1.0,
            outside: 0.0,
            removed: Vec::new(),
            others: Vec::new(),
            ignored: Vec::new(),
        }
    }

    /// Features whose faces the shell names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.removed
            .iter()
            .chain(self.others.iter().map(|o| &o.face))
            .chain(&self.ignored)
            .map(|f| f.feature)
    }
}

impl Default for Shell {
    fn default() -> Self {
        Shell::new()
    }
}

/// A thickness: chosen faces of the body moved along
/// their normal, adding material (positive) or removing it (negative); the
/// neighbouring faces are extended or trimmed to meet them
/// (docs/design/thickness.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thickness {
    /// Default thickness (mm), negative to remove material.
    pub thickness: f64,
    /// Faces that take the default thickness, by name in the body before
    /// the thickness, in the order they were selected.
    pub faces: Vec<FaceName>,
    /// Faces with a thickness of their own, in the order they were selected
    /// (each a parameter, `OtherThickness.<n>`).
    pub others: Vec<OtherThickness>,
    /// Faces left out before the others move, their neighbours carried on over
    /// them, in the order they were selected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<FaceName>,
}

impl Thickness {
    /// The default: 1 mm, no face yet.
    pub fn new() -> Thickness {
        Thickness {
            thickness: 1.0,
            faces: Vec::new(),
            others: Vec::new(),
            ignored: Vec::new(),
        }
    }

    /// Features whose faces the thickness names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.faces
            .iter()
            .chain(self.others.iter().map(|o| &o.face))
            .chain(&self.ignored)
            .map(|f| f.feature)
    }
}

impl Default for Thickness {
    fn default() -> Self {
        Thickness::new()
    }
}

/// Draft Angle (constant draft): faces of the body as
/// it is before the draft turn about their curve on the neutral element so
/// that they make the draft angle with the pulling direction; a cylinder
/// or cone about the pulling direction becomes a cone. The neighbouring
/// faces are extended or trimmed; every face keeps its name. A parting
/// element limits the draft to the side the pulling direction points to,
/// or drafts both sides away from it (docs/design/draft_angle.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftAngle {
    /// The draft angle in radians, not 0, between -90 and 90 degrees
    /// (parameter `Angle`). Positive: the part gets thinner along the
    /// pulling direction.
    pub angle: f64,
    /// The faces to draft, by name in the body before the feature, in the
    /// order they were selected. With `by_neutral` they are found from the
    /// neutral face at each update instead, and this list is empty.
    pub faces: Vec<FaceName>,
    /// Selection by neutral face: the faces to draft are the faces around
    /// the neutral face (along its boundary, with tangent faces).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_neutral: bool,
    /// The faces to draft are all walls that lean less than `angle` to the
    /// pulling direction, found at every update; `faces` is empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_walls: bool,
    /// The neutral element: a plane or a planar face; the drafted faces
    /// keep their curve on it. `None` until one is picked.
    pub neutral: Option<Reference>,
    /// Neutral propagation Smooth: faces tangent to the neutral face count
    /// as neutral faces when the faces around it are found (`by_neutral`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub propagation: bool,
    /// The pulling direction: a plane or planar face (its normal), a
    /// straight edge or a line. `None`: the neutral element's normal
    /// (controlled by reference).
    pub pulling: Option<Reference>,
    /// The pulling direction reversed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Parting = Neutral: the neutral element is also the parting element.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parting_is_neutral: bool,
    /// Draft both sides (only with Parting = Neutral): the side below the
    /// neutral is drafted with the opposite pulling direction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_sides: bool,
    /// A parting element of its own (a plane or planar face): only the
    /// side the pulling direction points to is drafted. Not used with
    /// Parting = Neutral.
    pub parting: Option<Reference>,
    /// A limiting element (Limiting element(s)): a plane or planar
    /// face; the faces are drafted only on the side its normal points to (the
    /// other side with `limit_reversed`), and keep their shape beyond it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Reference>,
    /// The limiting element's side turned over.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub limit_reversed: bool,
    /// A second limiting element: the faces are drafted on the side of both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_limit: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second_limit_reversed: bool,
    /// Draft both sides: the angle (radians) of the side the pulling
    /// direction points away from (parameter `OtherAngle`).
    /// `None`: `angle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_angle: Option<f64>,
    /// `faces` are rounds: the walls that run into them turn about them, and
    /// no neutral element is used.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_round: bool,
    /// Angles at places of the neutral line, in the order they were picked
    /// (parameters `PointAngle.<n>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<AngleAt>,
}

impl DraftAngle {
    /// The values a new dialog starts with: 5 degrees, nothing
    /// selected, the pulling direction from the neutral element.
    pub fn new() -> DraftAngle {
        DraftAngle {
            angle: 5.0_f64.to_radians(),
            faces: Vec::new(),
            by_neutral: false,
            all_walls: false,
            neutral: None,
            propagation: false,
            pulling: None,
            reverse: false,
            parting_is_neutral: false,
            both_sides: false,
            parting: None,
            limit: None,
            limit_reversed: false,
            second_limit: None,
            second_limit_reversed: false,
            other_angle: None,
            from_round: false,
            points: Vec::new(),
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::empty::<FeatureId>()
            .chain(self.faces.iter().map(|n| n.feature))
            .chain(self.neutral.iter().flat_map(|r| r.features()))
            .chain(self.pulling.iter().flat_map(|r| r.features()))
            .chain(self.parting.iter().flat_map(|r| r.features()))
            .chain(self.limit.iter().flat_map(|r| r.features()))
            .chain(self.second_limit.iter().flat_map(|r| r.features()))
            .chain(self.point_features())
    }
}

impl Default for DraftAngle {
    fn default() -> Self {
        DraftAngle::new()
    }
}
