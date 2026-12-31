// SPDX-License-Identifier: AGPL-3.0-or-later
//! A kept check of surfaces and curves
//! (docs/design/gsd-offset-extrapolate-blend.md §5): what is looked at and
//! how. It has no geometry; it is read anew from the model as it is, by its
//! dialog or, when it is `shown`, all the time (docs/design/judge-skins.md).

use crate::build::Build;
use crate::doc::{FeatureId, Reference};
use crate::skin_check::SkinCheck;
use serde::{Deserialize, Serialize};

/// Which analysis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckKind {
    #[default]
    Draft,
    Curvature,
    Connect,
    /// How far from another skin.
    Distance,
    /// Lines of light.
    Light,
    /// Plane cuts with their bend.
    Cuts,
    /// A list of rules.
    List,
    /// Lines of equal height.
    Heights,
}

/// A kept analysis. Values of the other kinds stay as they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCheck {
    pub kind: CheckKind,
    /// The results looked at: surfaces, curves, bodies.
    pub elements: Vec<FeatureId>,
    /// Draft: the pulling direction; absent: the z axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    #[serde(default)]
    pub reversed: bool,
    /// Draft: the angle a face needs, radians (parameter `Limit`).
    pub limit: f64,
    /// Curvature: what colours it, by its place in the dialog's list.
    #[serde(default)]
    pub colours: usize,
    /// Curvature: the smallest radius allowed, mm (parameter `Radius`).
    pub radius: f64,
    /// Curvature: the scale runs between `low` and `high`, not between the
    /// values met.
    #[serde(default)]
    pub own_range: bool,
    /// Parameters `Low` and `High`.
    #[serde(default)]
    pub low: f64,
    #[serde(default)]
    pub high: f64,
    /// Curvature of curves: the scale and density of the comb (parameters
    /// `CombScale`, `CombDensity`).
    pub comb_scale: f64,
    pub comb_density: u32,
    /// Connect: the largest gap a connection may have, mm (parameter
    /// `MaximumGap`).
    pub max_gap: f64,
    /// Connect: the edges faces of one element share, too.
    #[serde(default)]
    pub internal: bool,
    /// Connect: what colours it: distance, angle or jump of curvature.
    #[serde(default)]
    pub reading: usize,
    /// Connect: connections below these are not shown: mm, radians, percent
    /// (parameters `FromDistance`, `FromAngle`, `FromJump`).
    #[serde(default)]
    pub from_distance: f64,
    #[serde(default)]
    pub from_angle: f64,
    #[serde(default)]
    pub from_jump: f64,
    /// Connect: the joints are held against the three limits below.
    #[serde(default)]
    pub limited: bool,
    /// Connect: the most a joint may have: mm, radians, percent (parameters
    /// `LimitDistance`, `LimitAngle`, `LimitJump`).
    #[serde(default = "limit_distance")]
    pub limit_distance: f64,
    #[serde(default = "limit_angle")]
    pub limit_angle: f64,
    #[serde(default = "limit_jump")]
    pub limit_jump: f64,
    /// It is drawn over the model while no dialog shows it, too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// What the last four kinds look at.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub skin: SkinCheck,
}

fn limit_distance() -> f64 {
    0.01
}

fn limit_angle() -> f64 {
    0.5_f64.to_radians()
}

fn limit_jump() -> f64 {
    10.0
}

impl Default for SurfaceCheck {
    fn default() -> SurfaceCheck {
        SurfaceCheck {
            kind: CheckKind::Draft,
            elements: Vec::new(),
            direction: None,
            reversed: false,
            limit: 3f64.to_radians(),
            colours: 0,
            radius: 1.0,
            own_range: false,
            low: -0.1,
            high: 0.1,
            comb_scale: 100.0,
            comb_density: 40,
            max_gap: 0.1,
            internal: false,
            reading: 0,
            from_distance: 0.0,
            from_angle: 0.0,
            from_jump: 0.0,
            limited: false,
            limit_distance: limit_distance(),
            limit_angle: limit_angle(),
            limit_jump: limit_jump(),
            shown: false,
            skin: SkinCheck::default(),
        }
    }
}

impl SurfaceCheck {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let refs = self.direction.iter().chain(self.skin.references());
        let of = refs.flat_map(|r| r.features());
        let looked = self.elements.iter().chain(&self.skin.against);
        looked.copied().chain(of)
    }

    /// Is an element without a result to look at?
    pub fn lost(&self, built: &Build) -> bool {
        let mut looked = self.elements.iter().chain(&self.skin.against);
        looked.any(|&f| built.shape(f).is_none())
    }
}
