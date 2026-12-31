// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces with a name (docs/design/analysis-bodies.md, "Groups"): picked
//! once, used by several restraints, loads and connections. A change of the
//! group changes all of them.

use super::selection::{EntityKind, Rule};
use super::{Analysis, ItemId, Support};
use serde::{Deserialize, Serialize};

/// Which faces a group takes besides the picked ones, all of them of the
/// bodies of the picked ones. The faces found are stored, so a group does
/// not change by itself when its part does: the program tells what it would
/// find now, and the user takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillRule {
    /// None.
    #[default]
    Picked,
    /// Flat faces of the same area as a picked one, round ones of the same
    /// radius and area.
    SameSize,
    /// Cylinders of the same radius, whatever their length.
    SameRadius,
    /// The same face of every copy a pattern or mirror made.
    Pattern,
    /// What `FaceGroup::asks` finds, on all bodies.
    Asked,
}

impl FillRule {
    pub const ALL: [FillRule; 5] = [
        FillRule::Picked,
        FillRule::SameSize,
        FillRule::SameRadius,
        FillRule::Pattern,
        FillRule::Asked,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_fill_picked",
        "ana_fill_size",
        "ana_fill_radius",
        "ana_fill_pattern",
        "ana_fill_asked",
    ];

    fn is_usual(&self) -> bool {
        *self == FillRule::Picked
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceGroup {
    pub id: ItemId,
    /// `Face Group.1` or what the user calls it.
    pub name: String,
    /// The faces picked.
    pub picked: Vec<Support>,
    #[serde(default, skip_serializing_if = "FillRule::is_usual")]
    pub rule: FillRule,
    /// The faces the rule found besides.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<Support>,
    /// The conditions the faces found have to meet, with `FillRule::Asked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<Rule>,
    /// Faces the rule finds that are left out. What is picked is in whatever
    /// the rule says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<Support>,
    /// What the rule finds after a change of the part is taken when a study is
    /// computed, without a question.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_itself: bool,
}

impl FaceGroup {
    /// All its faces.
    pub fn faces(&self) -> impl Iterator<Item = &Support> {
        self.picked.iter().chain(&self.found)
    }

    pub(super) fn is_usable(&self) -> bool {
        let known = self
            .asks
            .as_ref()
            .is_none_or(|r| r.problem(EntityKind::Face).is_none());
        known && self.faces().chain(&self.dropped).all(|s| s.edge.is_none())
    }
}

impl Analysis {
    pub fn group(&self, id: ItemId) -> Option<&FaceGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// `picked` and the faces of `groups`, each once.
    pub fn with_groups(&self, picked: &[Support], groups: &[ItemId]) -> Vec<Support> {
        let mut out = picked.to_vec();
        let named = groups.iter().filter_map(|g| self.group(*g));
        for s in named.flat_map(FaceGroup::faces) {
            if !out.iter().any(|o| o.is_same(s)) {
                out.push(s.clone());
            }
        }
        out
    }

    /// Is group `id` used by a restraint, load, local size or connection?
    pub fn uses_group(&self, id: ItemId) -> bool {
        self.supported().any(|i| i.groups.contains(&id))
            || (self.connections.iter())
                .any(|c| c.first.groups.contains(&id) || c.second.groups.contains(&id))
    }

    /// Takes out the groups among `ids` that nothing uses.
    pub(super) fn remove_groups(&mut self, ids: &[ItemId]) {
        let gone: Vec<ItemId> = (self.groups.iter().map(|g| g.id))
            .filter(|g| ids.contains(g) && !self.uses_group(*g))
            .collect();
        self.groups.retain(|g| !gone.contains(&g.id));
    }
}
