// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deleting features of a document, with their dependents or without.

use super::{ChamferObject, Document, FeatureId, FeatureKind, RadiusAt};
use crate::naming::FaceName;

impl Document {
    /// Origin planes and the main body cannot be deleted.
    pub fn deletable(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|f| match &f.kind {
            FeatureKind::Sketch(_)
            | FeatureKind::GeometricalSet(_)
            | FeatureKind::Measure(_)
            | FeatureKind::Law(_)
            | FeatureKind::SurfaceCheck(_) => true,
            FeatureKind::Body => Some(id) != self.main_body(),
            kind => {
                kind.is_solid_feature() || kind.is_reference_element() || kind.is_geometry_feature()
            }
        })
    }

    /// Deletes a feature together with everything that depends on it. A
    /// hole takes its positioning sketch with it (the sketch is its own); a
    /// body takes its features and the boolean that operates it. Deleting a
    /// boolean keeps the operated body: it is standalone again.
    pub fn delete(&mut self, id: FeatureId) {
        self.delete_with(id, true);
    }

    /// Deletes a feature; with `children` false the features that depend on
    /// it stay, with a broken reference, and fail at update (the Delete
    /// dialog with "Delete all children" off, features.md §15). What a
    /// feature owns goes with it either way: a body's features and the
    /// boolean that operates it, a hole's positioning sketch. When the In
    /// Work Object goes, the feature before it in its body (or the body)
    /// takes its place.
    pub fn delete_with(&mut self, id: FeatureId, children: bool) {
        self.delete_keeping(id, children, &[]);
    }

    /// [`Document::delete_with`], where the dependents in `keep` stay (the
    /// dress-ups that also hold edges of features not deleted).
    fn delete_keeping(&mut self, id: FeatureId, children: bool, keep: &[FeatureId]) {
        if self.feature(id).is_none() {
            return;
        }
        if children {
            for user in self.users_of(id) {
                if !keep.contains(&user) {
                    self.delete_keeping(user, true, keep);
                }
            }
        }
        if self.is_container(id) {
            if let Some(boolean) = self.operated_by(id) {
                self.delete_keeping(boolean, children, keep);
            }
            for member in self.members(id).into_iter().rev() {
                self.delete_keeping(member, children, keep);
            }
            // The sets it holds go with it, as their members do.
            for set in self.child_sets(id).into_iter().rev() {
                self.delete_keeping(set, children, keep);
            }
        }
        if self.axis_node() == Some(id) {
            for axis in self.node_axis_systems().into_iter().rev() {
                self.delete_keeping(axis, children, keep);
            }
        }
        if self.state.in_work == Some(id) {
            self.state.in_work = None;
            if let Some(body) = self.body_of(id).filter(|_| !self.is_body(id)) {
                let members = self.members(body);
                let at = members.iter().position(|&m| m == id).unwrap_or(0);
                let before = if at > 0 { members[at - 1] } else { body };
                self.set_in_work(before);
            }
        }
        let owned = match self.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Hole(h)) => Some(h.sketch),
            _ => None,
        };
        // Formulas that read its numbers keep the values of now with its
        // children, else they are broken (values.md); those that drive one go.
        if children {
            self.put_feature_values(id);
        }
        self.state.features.retain(|f| f.id != id);
        self.state.parameters.forget_feature(id);
        self.state.organisation.forget_feature(id);
        self.drop_empty_results();
        if let Some(sketch) = owned {
            self.delete_keeping(sketch, children, keep);
        }
    }

    /// The sketches, reference elements, curves and surfaces that only what
    /// deleting `ids` takes away refers to, in list order. With `children`
    /// the dependents are deleted too.
    pub fn exclusive_parents(&self, ids: &[FeatureId], children: bool) -> Vec<FeatureId> {
        let mut out: Vec<FeatureId> = Vec::new();
        let mut after = self.without_history();
        after.delete_targets(ids, children);
        loop {
            let gone = self
                .state
                .features
                .iter()
                .filter(|f| after.feature(f.id).is_none());
            let parents: Vec<FeatureId> = gone.flat_map(|f| f.kind.depends_on()).collect();
            let more: Vec<FeatureId> = parents
                .into_iter()
                .filter(|&p| after.feature(p).is_some_and(|f| is_input(&f.kind)))
                .filter(|&p| after.users_of(p).is_empty())
                .collect();
            if more.is_empty() {
                out.sort_by_key(|&id| self.index(id));
                return out;
            }
            for id in more {
                if after.feature(id).is_some() {
                    after.delete_targets(&[id], false);
                    out.push(id);
                }
            }
        }
    }

    /// Deletes `ids` as the Delete dialog does (features.md §15): with
    /// `children`, their dependents go too, except the dress-ups that also
    /// hold edges of features that stay ([`Document::delete_kept`]): those
    /// stay and lose the edges and faces named by deleted features. One that
    /// would lose all of them keeps them and fails at update
    /// (`err_dress_up_edges_lost`), so such a dress-up is kept and left
    /// to fail.
    pub fn delete_targets(&mut self, ids: &[FeatureId], children: bool) {
        let kept = if children {
            self.delete_kept(ids)
        } else {
            Vec::new()
        };
        for &id in ids {
            self.delete_keeping(id, children, &kept);
        }
        for id in kept {
            let Some(f) = self.feature(id) else { continue };
            if f.kind.is_face_dress_up() {
                self.drop_lost_faces(id);
                continue;
            }
            // Flipped edges and variable radius points named by deleted
            // features go (the objects they belong to went too).
            let alive = |o: &ChamferObject| o.features().iter().all(|&d| self.feature(d).is_some());
            let flipped: Option<Vec<ChamferObject>> = match &f.kind {
                FeatureKind::Chamfer(c) => {
                    Some(c.flipped.iter().filter(|o| alive(o)).cloned().collect())
                }
                _ => None,
            };
            let points: Option<Vec<RadiusAt>> = match &f.kind {
                FeatureKind::EdgeFillet(e) => e.variable.as_ref().map(|v| {
                    v.points
                        .iter()
                        .filter(|p| {
                            p.vertex
                                .faces
                                .iter()
                                .all(|x| self.feature(x.feature).is_some())
                        })
                        .cloned()
                        .collect()
                }),
                _ => None,
            };
            let there: Vec<FeatureId> = self.state.features.iter().map(|f| f.id).collect();
            if let Some(f) = self.feature_mut(id) {
                match &mut f.kind {
                    FeatureKind::Chamfer(c) => {
                        c.flipped = flipped.unwrap_or_default();
                        c.limits.retain(|l| l.stays(|id| there.contains(&id)));
                    }
                    FeatureKind::EdgeFillet(e) => {
                        e.options.drop_lost(|id| there.contains(&id));
                        if let (Some(v), Some(points)) = (e.variable.as_mut(), points) {
                            v.points = points;
                        }
                    }
                    _ => {}
                }
            }
            let Some(f) = self.feature(id) else { continue };
            let objects = f.kind.dress_up_objects();
            let left: Vec<ChamferObject> = objects
                .iter()
                .filter(|o| o.features().iter().all(|&d| self.feature(d).is_some()))
                .cloned()
                .collect();
            if left.is_empty() || left.len() == objects.len() {
                continue;
            }
            if let Some(f) = self.feature_mut(id) {
                match &mut f.kind {
                    FeatureKind::Chamfer(c) => c.objects = left,
                    FeatureKind::EdgeFillet(e) => e.objects = left,
                    _ => {}
                }
            }
        }
    }

    /// A kept Shell or Thickness loses the faces named by deleted features,
    /// as an edge dress-up loses its edges. One that would lose every face
    /// keeps them and fails at update (`err_dress_up_edges_lost`): a shell
    /// with no removed face left would silently become a closed one.
    fn drop_lost_faces(&mut self, id: FeatureId) {
        let Some(f) = self.feature(id) else { return };
        let all = f.kind.dress_up_faces();
        let stays = |n: &FaceName| self.feature(n.feature).is_some();
        let left = all.iter().filter(|n| stays(n)).count();
        if left == 0 || left == all.len() {
            return;
        }
        let gone: Vec<FeatureId> = all
            .iter()
            .filter(|n| !stays(n))
            .map(|n| n.feature)
            .collect();
        let lost = |n: &FaceName| gone.contains(&n.feature);
        // A shell whose every removed face is lost would close: it keeps
        // them and fails instead.
        if let FeatureKind::Shell(s) = &f.kind {
            if !s.removed.is_empty() && s.removed.iter().all(lost) {
                return;
            }
        }
        let Some(f) = self.feature_mut(id) else {
            return;
        };
        match &mut f.kind {
            FeatureKind::Shell(s) => {
                s.removed.retain(|n| !lost(n));
                s.others.retain(|o| !lost(&o.face));
                s.ignored.retain(|n| !lost(n));
            }
            FeatureKind::Thickness(t) => {
                t.faces.retain(|n| !lost(n));
                t.others.retain(|o| !lost(&o.face));
                t.ignored.retain(|n| !lost(n));
            }
            FeatureKind::DraftAngle(d) => {
                d.faces.retain(|n| !lost(n));
                d.points.retain(|p| !p.vertex.faces.iter().any(lost));
            }
            _ => {}
        }
    }

    /// The dress-ups that deleting `ids` with "Delete all children" keeps:
    /// dependents that name faces of a deleted feature and also faces of a
    /// feature that stays (an edge fillet holding a root edge between the
    /// deleted pad and the base, or edges of other features too). A
    /// dress-up whose edges all lie on deleted features goes as before.
    pub fn delete_kept(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let mut kept: Vec<FeatureId> = Vec::new();
        loop {
            let mut after = self.without_history();
            for &id in ids {
                after.delete_keeping(id, true, &kept);
            }
            let more: Vec<FeatureId> = self
                .state
                .features
                .iter()
                .filter(|f| {
                    (f.kind.is_dress_up() || f.kind.is_face_dress_up())
                        && !ids.contains(&f.id)
                        && !kept.contains(&f.id)
                        && after.feature(f.id).is_none()
                        && f.kind
                            .depends_on()
                            .iter()
                            .any(|&d| after.feature(d).is_some())
                })
                .map(|f| f.id)
                .collect();
            if more.is_empty() {
                // Kept only if it is still there (not a member of a deleted
                // body).
                kept.retain(|&k| after.feature(k).is_some());
                return kept;
            }
            kept.extend(more);
        }
    }

    /// The features deleting `ids` would take with it as dependents: what
    /// "Delete all children" decides (features.md §15), in list order. What
    /// the features own (a body's features, a hole's sketch) is not listed,
    /// nor the dress-ups it keeps ([`Document::delete_kept`]).
    pub fn delete_children(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let kept = self.delete_kept(ids);
        let mut all = self.without_history();
        let mut own = self.without_history();
        for &id in ids {
            all.delete_keeping(id, true, &kept);
            own.delete_with(id, false);
        }
        own.state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|&id| all.feature(id).is_none())
            .collect()
    }
}

/// Is it geometry drawn for other features to use, rather than material?
fn is_input(kind: &FeatureKind) -> bool {
    matches!(kind, FeatureKind::Sketch(_) | FeatureKind::Law(_))
        || (kind.is_reference_element() && !matches!(kind, FeatureKind::Plane(_)))
        || kind.is_geometry_feature()
}
