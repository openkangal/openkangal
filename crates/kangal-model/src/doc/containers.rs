// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, geometrical sets and the In Work Object of a document
//! (docs/design/features.md §12).

use super::{Document, FeatureId, FeatureKind, SheetMetalParameters};

impl Document {
    /// Where a new feature of `kind` goes: the one placement rule of every
    /// command (open-bodies.md §2). The section it joins, `None` for
    /// the end of the list:
    /// - a body or a geometrical set: after the other containers;
    /// - an axis system: the part's Axis Systems node, made if missing; the
    ///   In Work Object stays as it is (measured);
    /// - a wire, sheet or point result (every Surface Design result): the geometrical
    ///   set in work, a nested one included; with a body in work, the last
    ///   set, else a new one. Never a body: OpenKangal bodies are not hybrid
    ///   (surfaces.md §3), unlike hybrid design;
    /// - a solid feature: the body in work, else the main body (the commands
    ///   refuse to start with a set in work, features.md §16);
    /// - a sketch, a reference element or a kept measure: the In Work
    ///   Object's container, a body or a set.
    pub fn home_of(&mut self, kind: &FeatureKind) -> Option<FeatureId> {
        if kind.is_container() {
            None
        } else if matches!(kind, FeatureKind::AxisSystem(_)) {
            Some(self.axis_systems_node())
        } else if kind.is_geometry_feature() {
            Some(match self.in_work_container().filter(|&c| self.is_set(c)) {
                Some(set) => set,
                None => match self.sets().last() {
                    Some(&set) => set,
                    None => self.add_geometrical_set(),
                },
            })
        } else if self.texture_for_new(kind).is_some() {
            // Acting on a texture: in the set that holds it.
            self.in_work_container()
        } else if kind.is_solid_feature() {
            self.in_work_body().or_else(|| self.main_body())
        } else {
            self.in_work_container()
        }
    }

    /// Adds a geometrical set after the other containers: `Geometrical
    /// Set.1`, ... (features.md §16), at the top of the part.
    pub fn add_geometrical_set(&mut self) -> FeatureId {
        self.add_set_in(None)
    }

    /// Adds a geometrical set in `father` (a set; `None`: the part), after
    /// the other containers (Insert Geometrical Set, open-bodies.md).
    /// A father that is not a set puts it at the top of the part.
    pub fn add_set_in(&mut self, father: Option<FeatureId>) -> FeatureId {
        let father = father.filter(|&f| self.is_set(f));
        self.add(
            "Geometrical Set",
            FeatureKind::GeometricalSet(crate::reference::GeometricalSet { father }),
        )
    }

    /// The set geometrical set `id` is in (`None`: the part, or not a set).
    /// A father that is no longer a set reads as the part.
    pub fn father_of(&self, id: FeatureId) -> Option<FeatureId> {
        match self.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::GeometricalSet(g)) => g.father.filter(|&f| f != id && self.is_set(f)),
            _ => None,
        }
    }

    /// The sets directly in set `id`, in list order.
    pub fn child_sets(&self, id: FeatureId) -> Vec<FeatureId> {
        self.sets()
            .into_iter()
            .filter(|&s| self.father_of(s) == Some(id))
            .collect()
    }

    /// The sets `id` is in, innermost first (a set's fathers; a member's
    /// set and that set's fathers). Stops at a cycle (refused by `check`).
    pub fn enclosing_sets(&self, id: FeatureId) -> Vec<FeatureId> {
        let mut out = Vec::new();
        let mut at = if self.is_set(id) {
            self.father_of(id)
        } else {
            self.container_of(id).filter(|&c| self.is_set(c))
        };
        while let Some(set) = at {
            if out.contains(&set) || set == id {
                break;
            }
            out.push(set);
            at = self.father_of(set);
        }
        out
    }

    /// Moves `features` into geometrical set `set` (Insert Geometrical
    /// Set's Features, open-bodies.md): a member goes to the end of the
    /// set's section; a set becomes a set of `set`. Only what a set may
    /// hold moves: sketches, reference elements, wire, sheet and point
    /// results and sets, never solid features, bodies, the origin planes or
    /// what the Axis Systems node holds. Refuses a set that holds `set`.
    pub fn move_into_set(
        &mut self,
        features: &[FeatureId],
        set: FeatureId,
    ) -> Result<(), &'static str> {
        if !self.is_set(set) {
            return Err("err_set_father");
        }
        for &id in features {
            self.movable_into(id, set)?;
        }
        for &id in features {
            if self.is_set(id) {
                if let Some(FeatureKind::GeometricalSet(g)) =
                    self.feature_mut(id).map(|f| &mut f.kind)
                {
                    g.father = Some(set);
                }
                continue;
            }
            let Some(from) = self.index(id) else { continue };
            let f = self.state.features.remove(from);
            let at = self.section_end(set).unwrap_or(self.state.features.len());
            self.state.features.insert(at, f);
        }
        Ok(())
    }

    /// Can `id` move into set `set` ([`Document::move_into_set`])?
    pub fn movable_into(&self, id: FeatureId, set: FeatureId) -> Result<(), &'static str> {
        let f = self.feature(id).ok_or("err_ref_missing")?;
        if self.is_set(id) {
            if id == set || self.enclosing_sets(set).contains(&id) {
                return Err("err_set_into_itself");
            }
            return Ok(());
        }
        let holdable = matches!(
            f.kind,
            FeatureKind::Sketch(_)
                | FeatureKind::Measure(_)
                | FeatureKind::Law(_)
                | FeatureKind::SurfaceCheck(_)
        ) || f.kind.is_reference_element()
            || f.kind.is_geometry_feature();
        if !holdable || self.container_of(id).is_none() {
            return Err("err_set_cannot_hold");
        }
        Ok(())
    }

    /// The part's Axis Systems node, made before the bodies when missing: every
    /// new axis system goes below it.
    pub fn axis_systems_node(&mut self) -> FeatureId {
        if let Some(node) = self.axis_node() {
            return node;
        }
        let at = self
            .state
            .features
            .iter()
            .position(|f| f.kind.is_container())
            .unwrap_or(self.state.features.len());
        self.insert(at, "Axis Systems".into(), FeatureKind::AxisSystems)
    }

    /// The part's Sheet Metal Parameters (sheetmetal-core.md §2), when it has
    /// them and they are active.
    pub fn sheet_parameters(&self) -> Option<(FeatureId, &SheetMetalParameters)> {
        self.state.features.iter().find_map(|f| match &f.kind {
            FeatureKind::SheetMetalParameters(p) if !f.deactivated => Some((f.id, p)),
            _ => None,
        })
    }

    /// The part's Sheet Metal Parameters feature, active or deactivated (the
    /// one a part may hold: its dialog edits it either way).
    /// [`Document::sheet_parameters`] gives the values the walls use.
    pub fn sheet_parameters_feature(&self) -> Option<(FeatureId, &SheetMetalParameters)> {
        self.state.features.iter().find_map(|f| match &f.kind {
            FeatureKind::SheetMetalParameters(p) => Some((f.id, p)),
            _ => None,
        })
    }

    /// Adds the part's Sheet Metal Parameters, `Sheet Metal Parameter.1`,
    /// above the bodies (with the origin planes and the Axis Systems node).
    /// A part has one: a second is refused (`err_sm_parameters_exist`): one
    /// per part.
    pub fn add_sheet_parameters(
        &mut self,
        parameters: SheetMetalParameters,
    ) -> Result<FeatureId, &'static str> {
        if self
            .state
            .features
            .iter()
            .any(|f| matches!(f.kind, FeatureKind::SheetMetalParameters(_)))
        {
            return Err("err_sm_parameters_exist");
        }
        let at = self
            .state
            .features
            .iter()
            .position(|f| f.kind.is_container())
            .unwrap_or(self.state.features.len());
        let name = self.next_name("Sheet Metal Parameter");
        Ok(self.insert(at, name, FeatureKind::SheetMetalParameters(parameters)))
    }

    /// The part's Axis Systems node, if it has one (a part with no
    /// axis system has none).
    pub fn axis_node(&self) -> Option<FeatureId> {
        self.state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::AxisSystems))
            .map(|f| f.id)
    }

    /// The axis systems below the Axis Systems node, in list order: those
    /// after it up to the first container.
    pub fn node_axis_systems(&self) -> Vec<FeatureId> {
        let Some(at) = self.axis_node().and_then(|n| self.index(n)) else {
            return Vec::new();
        };
        self.state.features[at + 1..]
            .iter()
            .take_while(|f| !f.kind.is_container())
            .filter(|f| matches!(f.kind, FeatureKind::AxisSystem(_)))
            .map(|f| f.id)
            .collect()
    }

    /// Every body, in list order; the first is the main body (PartBody).
    pub fn bodies(&self) -> Vec<FeatureId> {
        self.state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Body))
            .map(|f| f.id)
            .collect()
    }

    /// The main body (PartBody): the first body.
    pub fn main_body(&self) -> Option<FeatureId> {
        self.state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::Body))
            .map(|f| f.id)
    }

    pub fn is_body(&self, id: FeatureId) -> bool {
        self.feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Body))
    }

    /// Is `id` a geometrical set (features.md §16)?
    pub fn is_set(&self, id: FeatureId) -> bool {
        self.feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::GeometricalSet(_)))
    }

    /// Does `id` act on a Generative Texture result (implicit-core.md §13): a
    /// Pad, Pocket, Shaft, Groove, Hole, pattern or mirror placed in a
    /// geometrical set? It works on [`Self::texture_target`].
    pub fn on_texture(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|f| f.kind.acts_on_texture())
            && self.container_of(id).is_some_and(|c| self.is_set(c))
    }

    /// Is `id` a Generative Texture result: an implicit body, a conversion,
    /// a mesh, or a feature acting on one ([`Self::on_texture`])?
    pub fn is_texture(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|f| f.kind.is_texture_result()) || self.on_texture(id)
    }

    /// The result a feature acting on a texture works on: the nearest
    /// Generative Texture result before it in its geometrical set, in list
    /// order (a set holding a texture is ordered like a body's history
    /// for these features: each takes the result of the one before). `None`
    /// when `id` does not act on a texture or the set holds none before it.
    pub fn texture_target(&self, id: FeatureId) -> Option<FeatureId> {
        if !self.on_texture(id) {
            return None;
        }
        let at = self.index(id)?;
        self.state.features[..at]
            .iter()
            .rev()
            .take_while(|f| !f.kind.is_container())
            // In the same set: a feature acting on a texture is one.
            .find(|f| f.kind.is_texture_result() || f.kind.acts_on_texture())
            .map(|f| f.id)
    }

    /// The last Generative Texture result in geometrical set `set`: what a
    /// feature added at its end acts on.
    pub fn texture_in(&self, set: FeatureId) -> Option<FeatureId> {
        if !self.is_set(set) {
            return None;
        }
        self.members(set)
            .into_iter()
            .rev()
            .find(|&m| self.is_texture(m))
    }

    /// The texture result a new feature of `kind` acts on: with a
    /// geometrical set in work, its last one (`None` when `kind` does not
    /// act on textures or the set holds none).
    pub fn texture_for_new(&self, kind: &FeatureKind) -> Option<FeatureId> {
        if !kind.acts_on_texture() {
            return None;
        }
        self.in_work_container()
            .filter(|&c| self.is_set(c))
            .and_then(|set| self.texture_in(set))
    }

    /// Is `id` a container: a body or a geometrical set?
    pub fn is_container(&self, id: FeatureId) -> bool {
        self.feature(id).is_some_and(|f| f.kind.is_container())
    }

    /// Every geometrical set, in list order.
    pub fn sets(&self) -> Vec<FeatureId> {
        self.state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::GeometricalSet(_)))
            .map(|f| f.id)
            .collect()
    }

    /// The container (body or geometrical set) whose section holds `id`:
    /// the last container before it in the list (a container is its own).
    pub fn container_of(&self, id: FeatureId) -> Option<FeatureId> {
        let end = self.index(id)?;
        self.state.features[..=end]
            .iter()
            .rev()
            .find(|f| f.kind.is_container())
            .map(|f| f.id)
    }

    /// Is `id` hidden itself, or in a hidden geometrical set, at any depth,
    /// or below a hidden Axis Systems node (hiding a set hides what it
    /// holds, features.md §16)?
    pub fn hidden_in_set(&self, id: FeatureId) -> bool {
        let Some(f) = self.feature(id) else {
            return false;
        };
        let hidden = |c: FeatureId| self.feature(c).is_some_and(|c| c.hidden);
        f.hidden
            || self.enclosing_sets(id).into_iter().any(hidden)
            || (matches!(f.kind, FeatureKind::AxisSystem(_))
                && self.node_axis_systems().contains(&id)
                && self.axis_node().is_some_and(hidden))
    }

    /// The features of `body` (a body or a geometrical set), in list order:
    /// a body's history; a set is not ordered by history.
    pub fn members(&self, body: FeatureId) -> Vec<FeatureId> {
        if !self.is_container(body) {
            return Vec::new();
        }
        let (Some(start), Some(end)) = (self.index(body), self.section_end(body)) else {
            return Vec::new();
        };
        self.state.features[start + 1..end]
            .iter()
            .map(|f| f.id)
            .collect()
    }

    /// The In Work Object's body: where new features go. The In Work
    /// Object is a body, or a feature of one (features.md §15).
    /// `None` while a geometrical set is in work (solid features have
    /// nowhere to go then, features.md §16).
    pub fn in_work_body(&self) -> Option<FeatureId> {
        self.in_work_container().filter(|&c| self.is_body(c))
    }

    /// The In Work Object's container: a body, or a geometrical set (a
    /// member of a set stands for the set); the main body by default.
    pub fn in_work_container(&self) -> Option<FeatureId> {
        self.state
            .in_work
            .and_then(|id| {
                if self.is_container(id) {
                    Some(id)
                } else {
                    self.feature(id).and_then(|_| self.container_of(id))
                }
            })
            .or_else(|| self.main_body())
    }

    /// Is a geometrical set the In Work Object?
    pub fn set_is_in_work(&self) -> bool {
        self.in_work_container().is_some_and(|c| self.is_set(c))
    }

    /// The In Work Object when it is a feature in the middle of its body
    /// (features.md §15): the features after it in that body are not
    /// applied, and new features go right after it. `None` when the In Work
    /// Object is a body (or the last feature of one, which is the same).
    pub fn in_work_feature(&self) -> Option<FeatureId> {
        let id = self.state.in_work?;
        if self.is_body(id) {
            return None;
        }
        let body = self.body_of(self.feature(id)?.id)?;
        (self.members(body).last() != Some(&id)).then_some(id)
    }

    /// The In Work Object as the tree underlines it: the feature in the
    /// middle of a body, or the body.
    pub fn in_work_object(&self) -> Option<FeatureId> {
        self.in_work_feature().or_else(|| self.in_work_container())
    }

    /// Makes `id` the In Work Object: a body, a feature of a body, or a
    /// geometrical set (a member of a set stands for the set: a set is not
    /// ordered by history). The last feature of a body stands for the body
    /// (stored as the body); the main body is stored as `None`.
    pub fn set_in_work(&mut self, id: FeatureId) {
        let id = match self.container_of(id) {
            Some(set) if self.is_set(set) => set,
            Some(body) if !self.is_body(id) && self.members(body).last() == Some(&id) => body,
            _ => id,
        };
        self.state.in_work = (Some(id) != self.main_body()).then_some(id);
    }

    /// The body whose solid a feature's result goes into: the body whose
    /// section holds it (a body is its own). `None` for a geometrical set,
    /// its members, and what comes before the first body.
    pub fn body_of(&self, id: FeatureId) -> Option<FeatureId> {
        self.container_of(id).filter(|&c| self.is_body(c))
    }
}
