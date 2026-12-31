// SPDX-License-Identifier: AGPL-3.0-or-later
//! Isolate and the commands that hide or show many objects at once
//! (docs/design/selection.md). Isolate is a state of the view and leaves the
//! document's Hide/Show alone; the others change it, one undo step each.

use super::Session;
use crate::doc::{FeatureId, FeatureKind};
use crate::product;

/// What Isolate shows: these, and what was made since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Isolated {
    pub shown: Vec<FeatureId>,
    /// Ids from this one on are newer than the isolation: a feature made
    /// while it is on is seen.
    pub newer: u64,
}

impl Session {
    /// Whether Isolate keeps `id` (a feature, a body, or a solid of a
    /// product) out of the view.
    pub fn isolated_away(&self, id: FeatureId) -> bool {
        let Some(isolated) = &self.cx.selecting.isolated else {
            return false;
        };
        let id = if self.cx.doc.is_product() {
            FeatureId(product::component_of(id))
        } else {
            id
        };
        id.0 < isolated.newer && !isolated.shown.contains(&id)
    }

    /// Isolate: only the selected objects are shown; run again, everything
    /// is as it was. False when there is nothing to isolate.
    pub(super) fn isolate(&mut self) -> bool {
        if self.cx.selecting.isolated.take().is_some() {
            self.generation += 1;
            return true;
        }
        let selected: Vec<FeatureId> = self.cx.selected_features().collect();
        let doc = &self.cx.doc;
        let mut shown = Vec::new();
        let newer = if let Some(p) = doc.product() {
            shown.extend(
                selected
                    .iter()
                    .filter_map(|f| product::component_at(p, *f))
                    .map(|c| FeatureId(c.id)),
            );
            p.components.iter().map(|c| c.id + 1).max().unwrap_or(0)
        } else {
            for id in selected {
                self.with_contents(id, &mut shown);
            }
            doc.state.next_id
        };
        if shown.is_empty() {
            return false;
        }
        self.cx.selecting.isolated = Some(Isolated { shown, newer });
        self.generation += 1;
        true
    }

    /// `id` with what shows it: the body a solid feature is part of, the
    /// members of a set, at any depth.
    fn with_contents(&self, id: FeatureId, out: &mut Vec<FeatureId>) {
        if out.contains(&id) {
            return;
        }
        out.push(id);
        let doc = &self.cx.doc;
        let Some(f) = doc.feature(id) else {
            return;
        };
        if doc.is_set(id) {
            for m in doc.members(id).into_iter().chain(doc.child_sets(id)) {
                self.with_contents(m, out);
            }
        } else if f.kind.is_solid_feature() || f.kind == FeatureKind::Body {
            if let Some(body) = doc.body_of(id) {
                out.push(self.cx.build.home(body));
            }
        }
    }

    /// The objects of the part a user hides and shows: the standalone
    /// bodies, the sketches no feature took as its profile, the reference
    /// elements and what geometrical sets hold.
    fn hideable(&self) -> Vec<FeatureId> {
        let doc = &self.cx.doc;
        doc.state
            .features
            .iter()
            .filter(|f| match &f.kind {
                FeatureKind::Body => doc.operated_by(f.id).is_none(),
                FeatureKind::Sketch(_) => !doc
                    .users_of(f.id)
                    .into_iter()
                    .any(|u| doc.feature(u).and_then(|u| u.kind.profile_sketch()) == Some(f.id)),
                FeatureKind::Plane(_) | FeatureKind::AxisSystems => false,
                k if k.is_container() => false,
                k if k.is_reference_element() => true,
                _ => doc.container_of(f.id).is_some_and(|c| doc.is_set(c)),
            })
            .map(|f| f.id)
            .collect()
    }

    /// Whether `id` ("hide_others", "show_all", "swap_hidden") would change
    /// something.
    pub(super) fn visibility_enabled(&self, id: &str) -> bool {
        if self.cx.active_sketch.is_some()
            || self.cx.doc.is_drawing()
            || self.cx.doc.is_analysis()
            || self.cx.doc.is_design_loop()
        {
            return false;
        }
        id != "hide_others" || self.cx.selected_features().next().is_some()
    }

    /// Carries out `id` as one undo step.
    pub(super) fn change_visibility(&mut self, id: &str) {
        let selected: Vec<FeatureId> = self.cx.selected_features().collect();
        // What each object's flag becomes.
        let flag = |kept: bool, hidden: bool| match id {
            "hide_others" => hidden || !kept,
            "show_all" => false,
            _ => !hidden,
        };
        if let Some(p) = self.cx.doc.product() {
            let kept: Vec<u64> = selected
                .iter()
                .filter_map(|f| product::component_at(p, *f))
                .map(|c| c.id)
                .collect();
            self.cx.doc.checkpoint();
            if let Some(p) = self.cx.doc.product_mut() {
                for c in &mut p.components {
                    c.hidden = flag(kept.contains(&c.id), c.hidden);
                }
            }
            return;
        }
        let mut kept = Vec::new();
        for id in selected {
            self.with_contents(id, &mut kept);
        }
        let objects = self.hideable();
        self.cx.doc.checkpoint();
        for object in objects {
            if let Some(f) = self.cx.doc.feature_mut(object) {
                f.hidden = flag(kept.contains(&object), f.hidden);
            }
        }
        // Show All also opens the sets whose hidden flag hides the rest.
        if id == "show_all" {
            for f in &mut self.cx.doc.state.features {
                if matches!(f.kind, FeatureKind::GeometricalSet(_)) {
                    f.hidden = false;
                }
            }
        }
    }
}
