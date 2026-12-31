// SPDX-License-Identifier: AGPL-3.0-or-later
//! The materials of an analysis as something a study can vary
//! (docs/design/parameter-study.md, "Values of the analysis"): that of a
//! study, or of a body of a structure. The reference has the id of the study
//! or the body, and [`MATERIAL`] as its path.

use super::{Analysis, ItemId, OwnMaterial, Shared};
use crate::doc::FeatureId;
use crate::material::Material;
use crate::params::ParamRef;

/// The path of a material.
pub const MATERIAL: &str = "material";

fn item_of(at: &ParamRef) -> Option<ItemId> {
    match at {
        ParamRef::Feature { feature, path } if path == MATERIAL => Some(feature.0),
        _ => None,
    }
}

/// Is `at` a material and no number?
pub fn is_material(at: &ParamRef) -> bool {
    item_of(at).is_some()
}

impl Analysis {
    /// Where a material can be given, with a name. Studies that share theirs
    /// are one, under the first of them: a change reaches them all.
    pub fn material_places(&self) -> Vec<(ParamRef, String)> {
        let place = |id: ItemId, name: &str| {
            let at = ParamRef::feature(FeatureId(id), MATERIAL);
            (at, format!("{name}\\{MATERIAL}"))
        };
        let mut shared: Vec<Option<ItemId>> = Vec::new();
        let mut out = Vec::new();
        for s in self.studies.iter().filter(|s| s.needs_bodies()) {
            if s.is_open(Shared::Material) || shared.contains(&s.material) {
                continue;
            }
            shared.push(s.material);
            out.push(place(s.id, &s.name));
        }
        let bodies = self.bodies.iter().filter(|b| b.on);
        out.extend(bodies.map(|b| place(b.id, &b.name)));
        out
    }

    /// The analysis' own material at `at`; none: that of the part counts
    /// there, or of a body that of the study.
    pub fn material_at(&self, at: &ParamRef) -> Option<&Material> {
        let item = item_of(at)?;
        if let Some(s) = self.study(item) {
            return self.material_of(s);
        }
        let id = self.body(item)?.material?;
        (self.materials.iter().find(|m| m.id == id)).map(|m| &m.material)
    }

    /// Gives `material` to what `at` names. False: it is gone.
    pub fn set_material_at(&mut self, at: &ParamRef, material: Material) -> bool {
        let Some(item) = item_of(at) else {
            return false;
        };
        if self.study(item).is_some() {
            self.set_material(item, Some(material));
            return true;
        }
        if self.body(item).is_none() {
            return false;
        }
        let known = self.materials.iter().find(|m| m.material == material);
        let id = match known.map(|m| m.id) {
            Some(id) => id,
            None => {
                let id = self.take_id();
                self.materials.push(OwnMaterial { id, material });
                id
            }
        };
        if let Some(b) = self.body_mut(item) {
            b.material = Some(id);
        }
        self.drop_unused();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;

    #[test]
    fn a_material_is_given_where_it_was_the_part_s() {
        let mut a = Analysis::with_static_case();
        let (at, name) = a.material_places().remove(0);
        assert!(name.ends_with("material"));
        assert!(a.material_at(&at).is_none());
        assert!(a.set_material_at(&at, builtin("Steel").expect("steel")));
        assert_eq!(a.material_at(&at).map(|m| m.name.as_str()), Some("Steel"));
        let gone = ParamRef::feature(FeatureId(12_345), MATERIAL);
        assert!(!a.set_material_at(&gone, builtin("Steel").expect("steel")));
    }

    #[test]
    fn a_body_has_one_of_its_own() {
        let mut a = Analysis::with_static_case();
        let id = a.add_body("Body.1".into(), Vec::new(), FeatureId(3));
        let at = ParamRef::feature(FeatureId(id), MATERIAL);
        assert!(a.material_places().iter().any(|p| p.0 == at));
        assert!(a.set_material_at(&at, builtin("Steel").expect("steel")));
        assert_eq!(a.material_at(&at).map(|m| m.name.as_str()), Some("Steel"));
        let study = &a.studies[0];
        assert!(a.material_of(study).is_none());
    }
}
