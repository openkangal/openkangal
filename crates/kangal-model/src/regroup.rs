// SPDX-License-Identifier: AGPL-3.0-or-later
//! Features moved between bodies: another body as the main body, and
//! features taken into a body of their own (docs/design/features.md §12).

use crate::body::Failure;
use crate::doc::{BooleanOp, Document, FeatureId, FeatureKind};
use crate::tree_ops::named;

impl Document {
    /// Makes `body` the main body of the part (the first one): bodies keep
    /// their names, features and results. A body operated by a boolean
    /// cannot be it.
    pub fn set_main_body(&mut self, body: FeatureId) -> Result<(), &'static str> {
        if !self.is_body(body) {
            return Err("err_main_body_none");
        }
        if self.operated_by(body).is_some() {
            return Err("err_main_body_used");
        }
        let main = self.main_body().and_then(|m| self.index(m));
        let (Some(to), Some(from), Some(end)) = (main, self.index(body), self.section_end(body))
        else {
            return Err("err_main_body_none");
        };
        if to != from {
            // The section goes in front of the main body's.
            self.state.features[to..end].rotate_left(from - to);
        }
        Ok(())
    }

    /// Moves `features` of one body into a new body, which an Assemble at
    /// the place of the last of them brings back into the old one (removed
    /// material when it begins with a pocket or a hole). The new body and
    /// the Assemble. Nothing changes when it is refused.
    pub fn insert_in_new_body(
        &mut self,
        features: &[FeatureId],
    ) -> Result<(FeatureId, FeatureId), Failure> {
        let (old, moved) = self.movable_to_new_body(features)?;
        let mut trial = self.without_history();
        let made = trial.regrouped(old, &moved);
        if !trial.update_order().1.is_empty() {
            return Err("err_new_body_cycle".into());
        }
        self.state = trial.state;
        Ok(made)
    }

    /// [`Document::insert_in_new_body`] for features that can go.
    fn regrouped(&mut self, old: FeatureId, moved: &[FeatureId]) -> (FeatureId, FeatureId) {
        let in_work = self.state.in_work;
        let body = self.add_body();
        let assemble = BooleanOp::Assemble;
        let feature = self.add_to(Some(old), assemble.base(), assemble.kind(body));
        // The Assemble stands where the last moved feature does.
        if let Some(last) = moved.last() {
            self.move_after(feature, *last);
        }
        let mut after = body;
        for &id in moved {
            self.move_after(id, after);
            after = id;
        }
        // What was in work stays in work, or the Assemble in its place.
        match in_work.filter(|id| moved.contains(id)) {
            Some(_) => self.set_in_work(feature),
            None => self.state.in_work = in_work,
        }
        (body, feature)
    }

    /// Moves feature `id` in the list to the place right after `other`.
    pub(crate) fn move_after(&mut self, id: FeatureId, other: FeatureId) {
        let Some(from) = self.index(id) else { return };
        let f = self.state.features.remove(from);
        let at = self.index(other).map_or(from, |i| i + 1);
        self.state.features.insert(at, f);
    }

    /// The body `features` are in and what moves with them (the sketches
    /// only they use), in list order; or why they cannot go into a body of
    /// their own.
    fn movable_to_new_body(
        &self,
        features: &[FeatureId],
    ) -> Result<(FeatureId, Vec<FeatureId>), Failure> {
        let first = features.first().ok_or("err_new_body_none")?;
        let old = self.body_of(*first).ok_or("err_new_body_none")?;
        let mut moved: Vec<FeatureId> = Vec::new();
        for &id in features {
            if self.is_body(id) || self.body_of(id) != Some(old) {
                return Err(named(self, "err_new_body_other", id));
            }
            moved.extend(self.absorbed_sketch(id));
            moved.push(id);
        }
        moved.sort_by_key(|&id| self.index(id));
        moved.dedup();
        let solid = |id: &FeatureId| self.feature(*id).is_some_and(|f| f.kind.is_solid_feature());
        if !moved.iter().any(solid) {
            return Err("err_new_body_no_solid".into());
        }
        self.check_group(old, &moved)?;
        Ok((old, moved))
    }

    /// Do the features `moved` of body `old` work without the others, and
    /// the others up to the last of them without these?
    fn check_group(&self, old: FeatureId, moved: &[FeatureId]) -> Result<(), Failure> {
        for &id in moved {
            let Some(f) = self.feature(id) else { continue };
            if let Some(missing) = works_on(&f.kind)
                .into_iter()
                .find(|w| *w != id && !moved.contains(w) && self.body_of(*w) == Some(old))
            {
                return Err(named(self, "err_new_body_works_on", missing));
            }
        }
        let last = moved.last().and_then(|&id| self.index(id));
        let between = self
            .members(old)
            .into_iter()
            .filter(|&id| !moved.contains(&id) && self.index(id) < last);
        for id in between {
            let Some(f) = self.feature(id) else { continue };
            if f.kind.depends_on().iter().any(|d| moved.contains(d)) {
                return Err(named(self, "err_new_body_between", id));
            }
        }
        Ok(())
    }
}

/// The features whose faces, edges or material a feature changes or copies:
/// it cannot be in another body than they are.
fn works_on(kind: &FeatureKind) -> Vec<FeatureId> {
    let mut out: Vec<FeatureId> = kind.pattern_objects().to_vec();
    out.extend(kind.dress_up_objects().iter().flat_map(|o| o.features()));
    out.extend(kind.dress_up_faces().iter().map(|n| n.feature));
    out
}
