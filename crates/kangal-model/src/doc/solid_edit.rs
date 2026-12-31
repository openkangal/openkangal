// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the features that change a finished solid: Convert to Solid, Remove
//! and Replace Face, Remove Lump, Solid Combine (docs/design/features.md).

use super::{yes, FeatureId, ProfileSource, Reference};
use crate::naming::FaceName;
use serde::{Deserialize, Serialize};

/// Convert to Solid: a Generative Texture result rebuilt as a B-rep solid,
/// added to its body like a Close Surface. Faces the expression takes from a
/// B-rep (a skin, a bore, a keep-out sleeve) are rebuilt on their source
/// surfaces; the rest are planar facets, reduced towards a face budget within
/// the tolerance (docs/design/implicit-core.md §14).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolidConversion {
    /// The Generative Texture result converted: an implicit body, a feature
    /// acting on one, a Convert to Mesh or a mesh; `None` until picked.
    pub source: Option<FeatureId>,
    /// The largest distance of the solid from the texture's surface, mm:
    /// the mesh it is made from has cells of twice it, and facets are
    /// reduced as long as they stay within it.
    pub tolerance: f64,
    /// The most faces the solid should have; when the tolerance needs more,
    /// the solid keeps the tolerance and says so.
    pub face_budget: u32,
    /// Rebuild faces on the B-rep surfaces they come from (on by default;
    /// off: every face is a facet).
    #[serde(default = "yes")]
    pub exact: bool,
}

impl SolidConversion {
    /// The values a new dialog starts with.
    pub fn new() -> SolidConversion {
        SolidConversion {
            source: None,
            tolerance: 0.25,
            face_budget: 20_000,
            exact: true,
        }
    }

    /// The feature it converts.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.source.iter().copied()
    }
}

impl Default for SolidConversion {
    fn default() -> Self {
        SolidConversion::new()
    }
}

/// Remove Face: faces of the body taken away and the gap
/// closed by extending their neighbours, as if the boss, rib or round they made
/// had never been modelled. Faces to keep stop the heal from spreading past
/// them (docs/design/remove-face.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemoveFace {
    /// The faces to remove, by name in the body before the feature, in
    /// the order they were selected.
    pub faces: Vec<FaceName>,
    /// Faces that must stay: the feature fails, naming them, when healing
    /// would take one of them away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<FaceName>,
}

impl RemoveFace {
    /// A new dialog: both lists empty.
    pub fn new() -> RemoveFace {
        RemoveFace {
            faces: Vec::new(),
            keep: Vec::new(),
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::empty::<FeatureId>()
            .chain(self.faces.iter().map(|n| n.feature))
            .chain(self.keep.iter().map(|n| n.feature))
    }
}

impl Default for RemoveFace {
    fn default() -> Self {
        RemoveFace::new()
    }
}
/// Replace Face: faces of the body replaced by a
/// surface; the neighbours are extended or trimmed to meet it, so material is
/// added or removed between the old faces and the surface
/// (docs/design/remove-face.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplaceFace {
    /// The faces to replace, by name in the body before the feature, in
    /// the order they were selected.
    pub faces: Vec<FaceName>,
    /// The replacing surface: a plane, a face or a surface result;
    /// `None` until one is picked.
    pub surface: Option<Reference>,
    /// Keep the material on the other side of the surface (the
    /// orange arrow turned round).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
}

impl ReplaceFace {
    /// A new dialog: nothing picked, the material side as the faces face.
    pub fn new() -> ReplaceFace {
        ReplaceFace {
            faces: Vec::new(),
            surface: None,
            reverse: false,
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::empty::<FeatureId>()
            .chain(self.faces.iter().map(|n| n.feature))
            .chain(self.surface.iter().flat_map(|r| r.features()))
    }
}

impl Default for ReplaceFace {
    fn default() -> Self {
        ReplaceFace::new()
    }
}
/// Remove Lump: the separate pieces (lumps) of a body
/// holding a face to remove are taken away; with faces to keep, every lump
/// holding none of them goes too. Faces keep their names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemoveLump {
    /// Faces of the lumps to remove, by name in the body before the
    /// feature.
    pub faces: Vec<FaceName>,
    /// Faces of the lumps to keep (the others are removed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<FaceName>,
}

impl RemoveLump {
    /// A new dialog: both lists empty.
    pub fn new() -> RemoveLump {
        RemoveLump {
            faces: Vec::new(),
            keep: Vec::new(),
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::empty::<FeatureId>()
            .chain(self.faces.iter().map(|n| n.feature))
            .chain(self.keep.iter().map(|n| n.feature))
    }
}

impl Default for RemoveLump {
    fn default() -> Self {
        RemoveLump::new()
    }
}
/// Solid Combine: the material common to the extrusions
/// of two profiles, each along its own direction through everything, added to
/// the body like a Pad (docs/design/solid-combine.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolidCombine {
    /// The first profile's sketch, or the feature that made the face or
    /// curve in `first_profile`; `None` until one is picked.
    pub first: Option<FeatureId>,
    /// The same for the second profile.
    pub second: Option<FeatureId>,
    /// What of `first` is the profile, as for an extrusion; `None`: the
    /// whole sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_profile: Option<ProfileSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_profile: Option<ProfileSource>,
    /// The direction the first profile is extruded along; `None`: normal to
    /// its plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_direction: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_direction: Option<Reference>,
}

impl SolidCombine {
    /// A new dialog: no profile picked.
    pub fn new() -> SolidCombine {
        SolidCombine {
            first: None,
            second: None,
            first_profile: None,
            second_profile: None,
            first_direction: None,
            second_direction: None,
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let profiles = [&self.first_profile, &self.second_profile];
        let directions = [&self.first_direction, &self.second_direction];
        (self.first.into_iter().chain(self.second))
            .chain(profiles.into_iter().flatten().flat_map(|p| p.features()))
            .chain(directions.into_iter().flatten().flat_map(|r| r.features()))
    }
}

impl Default for SolidCombine {
    fn default() -> Self {
        SolidCombine::new()
    }
}

// new-tool: data
