// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the analysis tree as a selection holds them: feature ids
//! with bits no feature of the part has, because the part's own features
//! are picked in the same session.

use super::{Analysis, ItemId};
use crate::doc::FeatureId;

const ITEM_BIT: u64 = 1 << 57;
/// With it, a row that is no item of its own: the solution of the study
/// with the id, or the material (id 0).
const PART_BIT: u64 = 1 << 56;
const BITS: u64 = ITEM_BIT | PART_BIT;

/// What a selection holds for item `id`: a mesh, study, restraint, load,
/// local size, sensor, body, connection or group.
pub fn item(id: ItemId) -> FeatureId {
    FeatureId(ITEM_BIT | id)
}

/// What a selection holds for the solution of study `id`.
pub fn solution_item(id: ItemId) -> FeatureId {
    FeatureId(BITS | id)
}

/// What a selection holds for the material.
pub fn material_item() -> FeatureId {
    FeatureId(BITS)
}

/// The item a selected id stands for.
pub fn item_of(f: FeatureId) -> Option<ItemId> {
    (f.0 & BITS == ITEM_BIT).then_some(f.0 & !BITS)
}

/// The study whose solution a selected id stands for.
pub fn solution_of(f: FeatureId) -> Option<ItemId> {
    (f.0 & BITS == BITS && f != material_item()).then_some(f.0 & !BITS)
}

/// The study row `f` belongs to: the study itself, its solution, or what it
/// holds.
pub fn owner_of(a: &Analysis, f: FeatureId) -> Option<ItemId> {
    if let Some(id) = solution_of(f) {
        return a.study(id).map(|s| s.id);
    }
    let id = item_of(f)?;
    let study = a.studies.iter().find(|s| s.id == id || s.holds(id));
    study.map(|s| s.id)
}

/// Is `f` a row of analysis `a`?
pub fn has_item(a: &Analysis, f: FeatureId) -> bool {
    f == material_item()
        || owner_of(a, f).is_some()
        || item_of(f).is_some_and(|id| {
            let mut meshes = a.meshes.iter();
            meshes.any(|m| m.id == id || m.local_sizes.iter().any(|l| l.id == id))
                || a.body(id).is_some()
                || a.connection(id).is_some()
                || a.group(id).is_some()
                || a.parameter_study(id).is_some()
                || a.hand_check(id).is_some()
        })
}
