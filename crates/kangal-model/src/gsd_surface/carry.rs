// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the profile of an explicit sweep is turned and sized on its way
//! (docs/design/surface-options.md §4).

use super::SweepLaw;
use crate::doc::Reference;
use kangal_kernel::gsd_surface::Value;
use serde::{Deserialize, Serialize};

/// What holds the profile along the guide (the subtypes of an explicit
/// sweep).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldBy {
    /// The frame that turns least about the guide.
    #[default]
    Guide,
    /// The angle to the surface `support` the guide lies on.
    Surface,
    /// The second guide `guide2`.
    TwoGuides,
    /// The angle to `direction` (the pulling direction).
    Direction,
}

impl HoldBy {
    pub const ALL: [HoldBy; 4] = [
        HoldBy::Guide,
        HoldBy::Surface,
        HoldBy::TwoGuides,
        HoldBy::Direction,
    ];
    /// The dialog's Subtype list of an explicit profile.
    pub const LABELS: &'static [&'static str] = &[
        "opt_sweep_hold_guide",
        "opt_sweep_reference_surface",
        "opt_sweep_hold_two_guides",
        "opt_sweep_hold_direction",
    ];
}

/// The angle or the radius of a sweep at a place of its path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepPlace {
    /// A point; the place is where the path passes nearest it.
    pub at: Reference,
    /// Radians, for a sweep with an angle; parameter `Place.<n>\\Angle`.
    #[serde(default)]
    pub angle: f64,
    /// mm, for one with a radius; parameter `Place.<n>\\Radius`.
    #[serde(default)]
    pub radius: f64,
}

/// How the profile is carried. The default is the plain sweep.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileCarry {
    #[serde(default)]
    pub hold: HoldBy,
    /// With two guides: only the width follows the second guide, the height
    /// stays; else the profile keeps its proportions.
    #[serde(default)]
    pub width_only: bool,
    /// The size of the profile at the start, 1 as drawn (parameter
    /// `Scale`), and at the end (`EndScale`) for a Linear or S type law.
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default = "one")]
    pub scale_end: f64,
    #[serde(default)]
    pub scale_law: SweepLaw,
    /// A Law (a plain number) for the size in place of these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_by: Option<Reference>,
    /// The profile is drawn anywhere: it comes to the start of the guide by
    /// itself, square to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
    /// Its point that comes onto the guide, and with two guides the one that
    /// comes onto the second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor2: Option<Reference>,
    /// Where the profile folds over itself the sheet is left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leave_folds: bool,
}

fn one() -> f64 {
    1.0
}

impl Default for ProfileCarry {
    fn default() -> Self {
        ProfileCarry {
            hold: HoldBy::Guide,
            width_only: false,
            scale: 1.0,
            scale_end: 1.0,
            scale_law: SweepLaw::Constant,
            scale_by: None,
            moved: false,
            anchor: None,
            anchor2: None,
            leave_folds: false,
        }
    }
}

impl ProfileCarry {
    /// Nothing the plain sweep does not do.
    pub fn is_plain(&self) -> bool {
        self.hold == HoldBy::Guide
            && self.scale_by.is_none()
            && !self.leave_folds
            && self.scale == 1.0
            && (self.scale_law == SweepLaw::Constant || self.scale_end == 1.0)
    }

    pub(super) fn is_default(&self) -> bool {
        *self == ProfileCarry::default()
    }

    /// The size along the sweep, without a Law feature.
    pub(super) fn size(&self) -> Value {
        match self.scale_law {
            SweepLaw::Constant => Value::Constant(self.scale),
            SweepLaw::Linear => Value::Linear(self.scale, self.scale_end),
            SweepLaw::SType => Value::SType(self.scale, self.scale_end),
        }
    }
}
