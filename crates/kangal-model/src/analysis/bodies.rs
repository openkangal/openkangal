// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies an analysis is computed on (docs/design/analysis-bodies.md).
//! An analysis of one solid has no list; an assembly or a part of several
//! bodies has one entry for each. A body is named by its place in the
//! analysed document: the components that lead to its part, and its feature
//! in that part.

use super::{Analysis, Flaws, Grain, ItemId, Support, Varies};
use crate::doc::FeatureId;
use crate::product::ComponentId;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};

/// The bit of the ids solids of components are shown under in an analysis:
/// no feature of a part has it, and no row of the tree (`items.rs`). With
/// the bits below it the ids stay whole in the numbers of JSON readers,
/// which have 53.
const PLACED_BIT: u64 = 1 << 52;

/// The id the solid of `body` is shown and picked under in an analysis: the
/// feature itself in an analysed part; below components a number made from
/// the whole path, which is the same every time.
pub fn shown_id(component: &[ComponentId], body: FeatureId) -> FeatureId {
    if component.is_empty() {
        return body;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for word in component.iter().chain([&body.0]) {
        for byte in word.to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    FeatureId((h & (PLACED_BIT - 1)) | PLACED_BIT)
}

pub(super) fn yes() -> bool {
    true
}

pub(super) fn is_yes(v: &bool) -> bool {
    *v
}

/// A body of the analysed part or product and how it takes part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalysedBody {
    pub id: ItemId,
    /// What it was called when it was found: `Flange.1`.
    pub name: String,
    /// The components from the analysed product down to the part; empty when
    /// a part is analysed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component: Vec<ComponentId>,
    /// The body in its part.
    pub body: FeatureId,
    /// Off: left out.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub on: bool,
    /// A material of the analysis' own; absent: that of the study, else the
    /// one it has in its part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<ItemId>,
    /// A mesh of its own; absent: the settings of the study's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<ItemId>,
    /// The element size in place of that of its mesh, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Where its material points; absent: along the axes of the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<Grain>,
    /// How many times as stiff its material is at each place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stiffer: Option<Varies>,
    /// The stress in it before anything loads it, MPa, along the axes of its
    /// material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<[f64; 3]>,
    /// The small holes a scan shows in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flaws: Option<Flaws>,
}

impl AnalysedBody {
    /// The id its solid is shown under.
    pub fn shown(&self) -> FeatureId {
        shown_id(&self.component, self.body)
    }

    pub(super) fn is_usable(&self) -> bool {
        self.size.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.grain.is_none_or(|g| g.is_usable())
            && (self.stiffer.as_ref())
                .is_none_or(|v| v.is_usable(Quantity::Real) && v.sums.is_none())
            && self.locked.is_none_or(|s| s.iter().all(|v| v.is_finite()))
            && self.flaws.as_ref().is_none_or(Flaws::is_usable)
    }

    /// Does its material differ from place to place, or carry a stress of its
    /// own?
    pub fn has_own_state(&self) -> bool {
        self.stiffer.is_some() || self.locked.is_some() || self.flaws.is_some()
    }
}

impl Support {
    /// The id the solid it stands on is shown under.
    pub fn shown(&self) -> FeatureId {
        shown_id(&self.component, self.body)
    }
}

impl Analysis {
    /// The entry of the solid shown under `shown`.
    pub fn body_shown(&self, shown: FeatureId) -> Option<&AnalysedBody> {
        self.bodies.iter().find(|b| b.shown() == shown)
    }

    pub fn body(&self, id: ItemId) -> Option<&AnalysedBody> {
        self.bodies.iter().find(|b| b.id == id)
    }

    pub fn body_mut(&mut self, id: ItemId) -> Option<&mut AnalysedBody> {
        self.bodies.iter_mut().find(|b| b.id == id)
    }

    /// Lists a body, on, as it is in its part. Its id.
    #[doc(hidden)]
    pub fn add_body(
        &mut self,
        name: String,
        component: Vec<ComponentId>,
        body: FeatureId,
    ) -> ItemId {
        let id = self.take_id();
        self.bodies.push(AnalysedBody {
            id,
            name,
            component,
            body,
            on: true,
            material: None,
            mesh: None,
            size: None,
            grain: None,
            stiffer: None,
            locked: None,
            flaws: None,
        });
        id
    }
}
