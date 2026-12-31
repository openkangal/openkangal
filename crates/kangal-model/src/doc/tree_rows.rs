// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the specification tree of a document.

use super::{Document, FeatureId, FeatureKind};

impl Document {
    /// Specification tree rows as `(feature, depth)`. Depth 1 hangs under the
    /// part node: the origin planes, the Sheet Metal Parameters, the Axis
    /// Systems node and the standalone bodies, each body
    /// with its features one level below; a sketch consumed by a pad,
    /// pocket, shaft or groove is shown under it, and an operated body
    /// under its boolean feature, with its own features below it.
    pub fn tree(&self) -> Vec<(FeatureId, usize)> {
        let mut rows = Vec::new();
        for f in &self.state.features {
            match &f.kind {
                FeatureKind::Plane(_) if self.container_of(f.id).is_none() => rows.push((f.id, 1)),
                // The part's Sheet Metal Parameters, above the bodies.
                FeatureKind::SheetMetalParameters(_) => rows.push((f.id, 1)),
                // The part's Axis Systems node, its axis systems below it.
                FeatureKind::AxisSystems => {
                    rows.push((f.id, 1));
                    rows.extend(self.node_axis_systems().into_iter().map(|a| (a, 2)));
                }
                FeatureKind::Body if self.operated_by(f.id).is_none() => {
                    self.body_rows(f.id, 1, &mut rows);
                }
                // A geometrical set at the top of the part; a nested one
                // shows below its father.
                FeatureKind::GeometricalSet(_) if self.father_of(f.id).is_none() => {
                    self.set_rows(f.id, 1, &mut rows);
                }
                _ => {}
            }
        }
        rows
    }

    /// The row of geometrical set `set` at `depth`, its members below it in
    /// list order (sketches included, features.md §16), then the sets it
    /// holds, each with its own rows (open-bodies.md).
    fn set_rows(&self, set: FeatureId, depth: usize, rows: &mut Vec<(FeatureId, usize)>) {
        // A set shown twice would be a cycle of fathers: stop.
        if rows.iter().any(|r| r.0 == set) {
            return;
        }
        rows.push((set, depth));
        rows.extend(self.members(set).into_iter().map(|m| (m, depth + 1)));
        for child in self.child_sets(set) {
            self.set_rows(child, depth + 1, rows);
        }
    }

    /// The row of `body` at `depth`, then its features below it.
    fn body_rows(&self, body: FeatureId, depth: usize, rows: &mut Vec<(FeatureId, usize)>) {
        // A body shown twice would be a cycle (refused by `check`): stop.
        if rows.iter().any(|r| r.0 == body) {
            return;
        }
        rows.push((body, depth));
        let consumes = |user: FeatureId, sketch: FeatureId| {
            self.feature(user)
                .and_then(|f| f.kind.profile_sketch())
                .is_some_and(|s| s == sketch)
        };
        for id in self.members(body) {
            let Some(f) = self.feature(id) else { continue };
            match &f.kind {
                FeatureKind::Sketch(_) => {
                    if !self.users_of(f.id).iter().any(|&u| consumes(u, f.id)) {
                        rows.push((f.id, depth + 1));
                    }
                }
                FeatureKind::Plane(_) => rows.push((f.id, depth + 1)),
                kind if kind.is_reference_element() => rows.push((f.id, depth + 1)),
                FeatureKind::Measure(_) | FeatureKind::Law(_) | FeatureKind::SurfaceCheck(_) => {
                    rows.push((f.id, depth + 1))
                }
                kind => {
                    if let Some(sketch) = kind.profile_sketch() {
                        rows.push((f.id, depth + 1));
                        // A sketch of a geometrical set stays in its set.
                        if !self.container_of(sketch).is_some_and(|c| self.is_set(c)) {
                            rows.push((sketch, depth + 2));
                        }
                    } else if let Some((_, operated)) = kind.boolean() {
                        rows.push((f.id, depth + 1));
                        if self.is_body(operated) {
                            self.body_rows(operated, depth + 2, rows);
                        }
                    } else if kind.is_solid_feature() {
                        // A dress-up, transformation, pattern or a tool
                        // feature (profiles and booleans are above).
                        rows.push((f.id, depth + 1));
                    }
                }
            }
        }
    }

    /// A copy of the current state without undo history, to try a change on
    /// (a boolean dialog checks for cycles on it).
    pub fn without_history(&self) -> Document {
        Document {
            state: self.state.clone(),
            meta: self.meta.clone(),
            undo: Vec::new(),
            redo: Vec::new(),
            dropped: 0,
            steps_taken: 0,
            clean: self.state.clone(),
            order: self.order.clone(),
            lost_links: self.lost_links.clone(),
            link_states: self.link_states.clone(),
            readings: self.readings.clone(),
        }
    }
}
