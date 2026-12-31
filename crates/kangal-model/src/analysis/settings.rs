// SPDX-License-Identifier: AGPL-3.0-or-later
//! The finer settings of a mesh, and the refinement of a study
//! (docs/design/analysis-options.md, "Mesh", "Refinement").

use serde::{Deserialize, Serialize};

/// How fine a mesh is as a whole: it sets the usual values together. What is
/// given by itself counts before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fineness {
    VeryCoarse,
    Coarse,
    #[default]
    Medium,
    Fine,
    VeryFine,
}

impl Fineness {
    pub const ALL: [Fineness; 5] = [
        Fineness::VeryCoarse,
        Fineness::Coarse,
        Fineness::Medium,
        Fineness::Fine,
        Fineness::VeryFine,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_fine_very_coarse",
        "ana_fine_coarse",
        "ana_fine_medium",
        "ana_fine_fine",
        "ana_fine_very_fine",
    ];

    pub fn is_medium(&self) -> bool {
        *self == Fineness::Medium
    }

    fn pick<T: Copy>(self, of: [T; 5]) -> T {
        of[self as usize]
    }

    /// The element size over the one proposed for the part.
    pub fn size(self) -> f64 {
        self.pick([2.0, 1.4, 1.0, 0.7, 0.5])
    }

    /// Elements around a full circle.
    pub fn per_circle(self) -> u32 {
        self.pick([6, 8, MeshDetail::PER_CIRCLE, 12, 16])
    }

    /// How much larger the next element may be.
    pub fn growth(self) -> f64 {
        self.pick([1.8, 1.6, MeshDetail::GROWTH, 1.4, 1.3])
    }
}

/// What the mesher is told besides size, sag and order; what is absent
/// stays with the program's usual value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshDetail {
    #[serde(default, skip_serializing_if = "Fineness::is_medium")]
    pub fineness: Fineness,
    /// The smallest size curves and thin walls may ask for, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size: Option<f64>,
    /// Elements around a full circle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_circle: Option<u32>,
    /// How much larger the next element may be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growth: Option<f64>,
    /// Elements across walls and narrow gaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<u32>,
    /// Edges and faces smaller than this are left out of the mesh, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leave_out: Option<f64>,
    /// Slivers, short edges and thin ends of faces are joined with what lies beside
    /// them where the surface goes on smoothly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub join_slivers: bool,
    /// How the body is filled where no face says so.
    #[serde(default, skip_serializing_if = "Filling::is_usual")]
    pub filling: Filling,
    /// Where the part cannot be meshed so, a mesh that follows it only nearly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_any_case: bool,
    /// Gaps narrower than this are filled in that mesh, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_gaps: Option<f64>,
}

/// The kind of elements a body is filled with (docs/design/swept-mesh.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filling {
    #[default]
    Tetrahedra,
    /// Layers of bricks and wedges where the body can be swept, else tetrahedra.
    SweptWherePossible,
    /// Layers; a body that cannot be swept is refused.
    Swept,
}

impl Filling {
    pub const ALL: [Filling; 3] = [
        Filling::Tetrahedra,
        Filling::SweptWherePossible,
        Filling::Swept,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_fill_tetrahedra",
        "ana_fill_where_possible",
        "ana_fill_swept",
    ];

    fn is_usual(&self) -> bool {
        *self == Filling::default()
    }
}

impl MeshDetail {
    /// The usual values, as part of the size and as numbers.
    pub const MIN_OF_SIZE: f64 = 0.125;
    pub const PER_CIRCLE: u32 = 8;
    pub const GROWTH: f64 = 1.5;
    /// The limits a dialog offers.
    pub const CIRCLE_LIMITS: [u32; 2] = [3, 90];
    pub const GROWTH_LIMITS: [f64; 2] = [1.05, 5.0];
    pub const MOST_ACROSS: u32 = 10;

    /// Elements around a full circle: the number given, else the usual one.
    pub fn around(&self) -> u32 {
        self.per_circle.unwrap_or(self.fineness.per_circle())
    }

    /// The growth given, else the usual one.
    pub fn grows_by(&self) -> f64 {
        self.growth.unwrap_or(self.fineness.growth())
    }

    pub fn is_usual(&self) -> bool {
        *self == MeshDetail::default()
    }

    pub(super) fn is_usable(&self) -> bool {
        let [least, most] = Self::CIRCLE_LIMITS;
        let positive = |v: f64| v.is_finite() && v > 0.0;
        self.min_size.is_none_or(positive)
            && self.leave_out.is_none_or(positive)
            && self.close_gaps.is_none_or(positive)
            && self.per_circle.is_none_or(|n| (least..=most).contains(&n))
            && (self.growth)
                .is_none_or(|g| (Self::GROWTH_LIMITS[0]..=Self::GROWTH_LIMITS[1]).contains(&g))
            && (self.across).is_none_or(|n| (1..=Self::MOST_ACROSS).contains(&n))
    }
}

/// Meshes made finer where the solution is wrong, until its estimated error
/// is small enough, or until the numbers of a field stand still.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refinement {
    /// The error to reach, percent of the energy norm. Of a field it does not
    /// count: there `settles` alone ends it.
    pub target: f64,
    /// The most meshes, the first one included.
    pub passes: u32,
    /// The value the study is about may still change by so much from one mesh
    /// to the next, percent; absent: only the error counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settles: Option<f64>,
    /// Of a study with stresses: that value is the largest stress, not the
    /// largest displacement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_stress: bool,
    /// No mesh with more nodes is computed, all bodies together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_nodes: Option<u64>,
    /// Where nothing happens elements may become so many times as large as the
    /// mesh asks for; absent: never larger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coarser: Option<f64>,
}

impl Refinement {
    pub const USUAL: Refinement = Refinement {
        target: 5.0,
        passes: 4,
        settles: None,
        by_stress: false,
        most_nodes: None,
        coarser: None,
    };
    pub const PASSES: [u32; 2] = [2, 8];
    /// The most times larger an element may become.
    pub const COARSEST: f64 = 8.0;

    /// Does it say more than an error and a number of meshes?
    pub fn has_more(&self) -> bool {
        let usual = Refinement {
            target: self.target,
            passes: self.passes,
            ..Refinement::USUAL
        };
        *self != usual
    }

    pub(super) fn is_usable(&self) -> bool {
        let [least, most] = Self::PASSES;
        self.target > 0.0
            && self.target < 100.0
            && (least..=most).contains(&self.passes)
            && self.settles.is_none_or(|v| v > 0.0 && v < 100.0)
            && self.most_nodes.is_none_or(|n| n > 0)
            && (self.coarser).is_none_or(|v| v > 1.0 && v <= Refinement::COARSEST)
    }
}
