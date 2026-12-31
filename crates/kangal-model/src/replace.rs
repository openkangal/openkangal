// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replace: another element in the place of one that features refer to
//! (docs/design/features.md §15).

use crate::body::Failure;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::{first_unlike, Swap};
use crate::tree_ops::{named, ReorderPlan};

impl Document {
    /// The features that refer to `old` and can refer to `new` instead, as
    /// they are afterwards. What `new` is made from keeps referring to
    /// `old`, and so does what cannot come after `new`.
    fn replaced(
        &self,
        old: &Reference,
        new: &Reference,
    ) -> Result<Vec<(FeatureId, FeatureKind)>, Failure> {
        if old == new {
            return Err("err_replace_same".into());
        }
        let behind = new.features();
        let pairs = [(old.clone(), new.clone())];
        let mut out = Vec::new();
        for f in &self.state.features {
            if self.brought_before(&behind, f.id).is_none() {
                continue;
            }
            let mut kind = f.kind.clone();
            let mut same = |id| id;
            let mut swap = Swap::new(&pairs, &mut same);
            kind.visit_links(&mut swap);
            if !swap.misfits.is_empty() {
                return Err(named(self, "err_replace_misfit", f.id));
            }
            if kind != f.kind {
                out.push((f.id, kind));
            }
        }
        self.keeps_curves(old, new, &out)?;
        Ok(out)
    }

    /// Refuses another sketch in the place of `old` when a feature names a
    /// curve of it by a number that may be another curve in the new one.
    fn keeps_curves(
        &self,
        old: &Reference,
        new: &Reference,
        changed: &[(FeatureId, FeatureKind)],
    ) -> Result<(), Failure> {
        let sketch_of = |r: &Reference| match r {
            Reference::Plane(id) => self.sketch(*id).map(|s| (*id, s)),
            _ => None,
        };
        let Some(old) = sketch_of(old) else {
            return Ok(());
        };
        let changed: Vec<FeatureId> = changed.iter().map(|(id, _)| *id).collect();
        let features = self.state.features.iter();
        let features: Vec<_> = features.map(|f| (f.id, &f.kind)).collect();
        match first_unlike(&features, &changed, old, sketch_of(new).map(|n| n.1)) {
            Some(id) => Err(named(self, "err_replace_curves", id)),
            None => Ok(()),
        }
    }

    /// What must move in front of `user` so that it can refer to `new`: a
    /// sketch or an element drawn later in its body, with those it is made
    /// from. `None`: it cannot, `new` is made from `user` or stands on a
    /// solid that comes after it.
    fn brought_before(&self, new: &[FeatureId], user: FeatureId) -> Option<Vec<FeatureId>> {
        let mut open = new.to_vec();
        let mut moved = Vec::new();
        while let Some(id) = open.pop() {
            if id == user {
                return None;
            }
            if moved.contains(&id) || !self.is_downstream(id, user) {
                continue;
            }
            let kind = &self.feature(id)?.kind;
            let drawn = matches!(kind, FeatureKind::Sketch(_)) || kind.is_reference_element();
            if !drawn || self.body_of(id) != self.body_of(user) {
                return None;
            }
            moved.push(id);
            open.extend(kind.depends_on());
        }
        moved.sort_by_key(|&id| self.index(id));
        Some(moved)
    }

    /// Moves what `new` is made from in front of the first of the features
    /// `users` that needs it there.
    fn bring_before(&mut self, new: &Reference, users: &[FeatureId]) {
        let new = new.features();
        for &user in users {
            let moved = self.brought_before(&new, user).unwrap_or_default();
            let before = self.index(user).and_then(|i| i.checked_sub(1));
            if let (false, Some(before)) = (moved.is_empty(), before) {
                let after = self.state.features[before].id;
                self.apply_reorder(&ReorderPlan { moved, after });
            }
        }
    }

    /// The features Replace changes: those that refer to `old`.
    pub fn replace_users(
        &self,
        old: &Reference,
        new: &Reference,
    ) -> Result<Vec<FeatureId>, Failure> {
        let changed = self.replaced(old, new)?;
        Ok(changed.into_iter().map(|(id, _)| id).collect())
    }

    /// Puts `new` in the place of `old` wherever features refer to it, and
    /// with `delete` takes the replaced feature away with what only it
    /// used. Nothing changes when it is refused.
    pub fn replace_element(
        &mut self,
        old: &Reference,
        new: &Reference,
        delete: bool,
    ) -> Result<(), Failure> {
        let changed = self.replaced(old, new)?;
        if changed.is_empty() {
            return Err("err_replace_unused".into());
        }
        let mut trial = self.without_history();
        let users: Vec<FeatureId> = changed.iter().map(|(id, _)| *id).collect();
        trial.bring_before(new, &users);
        for (id, kind) in changed {
            if let Some(f) = trial.feature_mut(id) {
                f.kind = kind;
            }
        }
        if !trial.update_order().1.is_empty() {
            return Err("err_replace_cycle".into());
        }
        if trial.check().is_err() {
            return Err("err_replace_body".into());
        }
        if let (true, Reference::Plane(id)) = (delete, old) {
            if trial.deletable(*id) && trial.users_of(*id).is_empty() {
                let parents = trial.exclusive_parents(&[*id], false);
                trial.delete_targets(&[*id], false);
                trial.delete_targets(&parents, false);
            }
        }
        self.state = trial.state;
        Ok(())
    }
}
