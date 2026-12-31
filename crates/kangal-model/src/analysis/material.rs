// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material of a study (docs/design/study-kinds.md): one of the
//! analysis' own, or that of the part. A study computed from solutions
//! alone, such as a fatigue case, has no input for it: it takes that of the
//! study its first solution comes from.

use super::{Analysis, ItemId, OwnMaterial, Shared, Study, SOLUTION};
use crate::material::Material;

impl Analysis {
    /// The study whose result `study` is computed from first.
    fn source_of(&self, study: &Study) -> Option<&Study> {
        let first = study.inputs.iter().find(|i| i.what == SOLUTION);
        self.study(first.or(study.inputs.first())?.from)
    }

    /// The study that says which material `study` has: itself when it is
    /// computed from the bodies, or was given one of its own.
    fn material_giver<'a>(&'a self, study: &'a Study) -> &'a Study {
        let mut at = study;
        // No longer than there are studies, whatever a file says.
        for _ in 0..self.studies.len() {
            if at.needs_bodies() || at.material.is_some() {
                break;
            }
            match self.source_of(at) {
                Some(next) => at = next,
                None => break,
            }
        }
        at
    }

    /// The analysis' own material of `study`.
    pub fn material_of(&self, study: &Study) -> Option<&Material> {
        let id = self.material_giver(study).material?;
        (self.materials.iter().find(|m| m.id == id)).map(|m| &m.material)
    }

    /// Computes `study` and the studies that share its material with
    /// `material` of the analysis' own, or with the part's (`None`). A study
    /// without one is given it alone; for one computed from solutions the
    /// study they come from is given it.
    #[doc(hidden)]
    pub fn set_material(&mut self, study: ItemId, material: Option<Material>) {
        let Some(giver) = self.study(study).map(|s| self.material_giver(s)) else {
            return;
        };
        let (study, shared) = (giver.id, giver.material);
        let is_alone = !giver.needs_bodies() && shared.is_none();
        if is_alone || giver.is_open(Shared::Material) {
            return self.give_material(study, material);
        }
        let id = match (material, shared) {
            (None, _) => None,
            (Some(m), Some(id)) => {
                if let Some(old) = self.materials.iter_mut().find(|o| o.id == id) {
                    old.material = m;
                }
                return;
            }
            (Some(material), None) => {
                let id = self.take_id();
                self.materials.push(OwnMaterial { id, material });
                Some(id)
            }
        };
        // Without one of its own a study from solutions follows by itself.
        let follows = |s: &Study| shared.is_none() && !s.needs_bodies();
        let same =
            |s: &&mut Study| s.material == shared && !s.is_open(Shared::Material) && !follows(s);
        for s in self.studies.iter_mut().filter(same) {
            s.material = id;
        }
        self.rename_material(shared, id);
        self.drop_unused();
    }

    /// Closes the open input of `study` with `material`.
    fn give_material(&mut self, study: ItemId, material: Option<Material>) {
        let id = material.map(|material| {
            let id = self.take_id();
            self.materials.push(OwnMaterial { id, material });
            id
        });
        self.lead_material(study, id);
        if let Some(own) = self.study_mut(study) {
            own.close(Shared::Material);
        }
        self.forget_lead(Shared::Material, study);
        self.drop_unused();
    }

    /// `study` has material `id` from now on, and with it the studies that
    /// are computed from its solution and had the same: a file
    /// may name it in them too.
    pub(super) fn lead_material(&mut self, study: ItemId, id: Option<ItemId>) {
        let Some(old) = self.study(study).map(|s| s.material) else {
            return;
        };
        let mut from = vec![study];
        while let Some(giver) = from.pop() {
            let takes = |s: &&Study| {
                let is_led = self.source_of(s).is_some_and(|g| g.id == giver);
                is_led && !s.needs_bodies() && old.is_some() && s.material == old
            };
            let taking: Vec<ItemId> = self.studies.iter().filter(takes).map(|s| s.id).collect();
            for s in self.studies.iter_mut().filter(|s| taking.contains(&s.id)) {
                s.material = None;
            }
            from.extend(taking);
        }
        if let Some(own) = self.study_mut(study) {
            own.material = id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Base, StudyKind};
    use super::*;
    use crate::material::builtin;

    const STEEL: &str = "Steel";
    const OTHER: &str = "Aluminium 6061-T6";

    fn of(a: &Analysis, id: ItemId) -> Option<String> {
        a.material_of(a.study(id)?).map(|m| m.name.clone())
    }

    /// A static case, and a fatigue case of its solution.
    fn fatigue() -> (Analysis, ItemId, ItemId) {
        let mut a = Analysis::with_static_case();
        let first = a.studies[0].id;
        let mut all = StudyKind::all_new();
        let kind = all.find(|k| k.command() == "ana_case_fatigue").unwrap();
        let life = a.new_study(kind, None).unwrap();
        a.join(first, life, SOLUTION).unwrap();
        (a, first, life)
    }

    #[test]
    fn a_study_from_a_solution_has_the_material_of_that_solution() {
        let (mut a, first, life) = fatigue();
        assert_eq!(of(&a, life), None, "that of the part");
        a.set_material(first, builtin(STEEL));
        assert_eq!(of(&a, life).as_deref(), Some(STEEL));
        // A wire to another one is followed too.
        a.connect(Base::Material(None), first).unwrap();
        assert_eq!(of(&a, life), None);
        // Given to the fatigue case, the study it judges has it.
        a.set_material(life, builtin(OTHER));
        assert_eq!(of(&a, first).as_deref(), Some(OTHER));
        assert_eq!(of(&a, life).as_deref(), Some(OTHER));
    }

    /// A file may name the material in both.
    #[test]
    fn a_material_named_in_both_changes_in_both() {
        let (mut a, first, life) = fatigue();
        a.set_material(first, builtin(STEEL));
        let shared = a.study(first).unwrap().material;
        a.study_mut(life).unwrap().material = shared;
        a.connect(Base::Material(None), first).unwrap();
        assert_eq!(of(&a, life), None);
    }

    #[test]
    fn a_copy_of_its_own_stays_when_the_other_changes() {
        let (mut a, first, life) = fatigue();
        a.set_material(first, builtin(STEEL));
        a.own(Shared::Material, life).unwrap();
        a.set_material(first, builtin(OTHER));
        assert_eq!(of(&a, life).as_deref(), Some(STEEL));
    }
}
