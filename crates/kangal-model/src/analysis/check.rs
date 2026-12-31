// SPDX-License-Identifier: AGPL-3.0-or-later
//! What must hold in an analysis read from a file: links between its items
//! that exist, permanent ids, values that can be computed with. A file that
//! breaks one is refused with the reason; nothing is repaired silently.

use super::graph::check_inputs;
use super::{Analysis, ItemId, Study};
use crate::doc::Problem;
use crate::product::LinkKind;
use crate::units::Quantity;

/// °C.
const ABSOLUTE_ZERO: f64 = -273.15;

/// Ids are counted up from 1: one this high was not given out, and counting on
/// from the highest number there is would fail.
const LAST_ID: ItemId = ItemId::MAX / 2;

impl Study {
    /// Are its settings, and what holds and loads it, within their limits?
    /// Else the name of the first that is not.
    pub fn values_hold(&self) -> Result<(), &str> {
        let restraints = self.restraints.iter().chain(&self.off.restraints);
        let mut restraints = restraints.map(|r| {
            let holds = r.what.is_usable() && r.what.takes_table(&r.over_time);
            (&r.name, holds)
        });
        let loads = self.loads.iter().chain(&self.off.loads);
        let mut loads = loads.map(|l| {
            let holds = l.what.is_usable()
                && l.what.takes_table(&l.over_time)
                && l.what.takes_rows(&l.rows)
                && (l.varies.as_ref()).is_none_or(|v| {
                    let own = l.what.varies_in();
                    // Only a pressure comes to a force.
                    let sums = v.sums.is_none() || own == Some(Quantity::Pressure);
                    sums && own.is_some_and(|q| v.is_usable(q))
                });
            (&l.name, holds)
        });
        let kind = self.kind.about();
        let tables = self.kind.takes_curve(&self.curve)
            && self.courses_are_usable()
            && self.recording_is_usable();
        let list = self.kind.form().and_then(|f| f.of.list.as_ref());
        let listed = self.entries.is_empty() || list.is_some_and(|l| l.takes(&self.entries));
        let refined = self.refine.is_none_or(|r| kind.refines && r.is_usable());
        let steps = self.steps_are_usable();
        let sliced = (self.slice)
            .is_none_or(|s| self.kind.takes_slices() && s.is_usable() && self.refine.is_none());
        let steps = steps && self.scheme.as_ref().is_none_or(|s| s.is_usable());
        let drawn = self.diagram_is_usable() && self.swings_are_usable();
        let own = (kind.is_usable)(self.kind) && tables && listed && refined && steps;
        let own = own && sliced && drawn;
        if !own || self.inputs.iter().any(|i| !i.is_usable()) {
            return Err(&self.name);
        }
        let bad = restraints.find(|r| !r.1).or_else(|| loads.find(|l| !l.1));
        bad.map_or(Ok(()), |(name, _)| Err(name))
    }
}

impl Analysis {
    pub(super) fn check(&self) -> Result<(), Problem> {
        self.holds_together()
            .map_err(|(key, detail)| Problem::Product { key, detail })
    }

    pub(super) fn holds_together(&self) -> Result<(), (&'static str, String)> {
        let problem = |detail: &str| Err(("err_ana_file", detail.to_owned()));
        if self.meshes.is_empty() {
            return problem("no mesh");
        }
        let of_part = |l: &&crate::product::Link| l.kind == LinkKind::Part;
        if let Some(l) = self.document.as_ref().filter(of_part) {
            // Only a product has components.
            if self.bodies.iter().any(|b| !b.component.is_empty()) {
                return problem(&l.name);
            }
        }
        self.structure_holds()?;
        if !self.simpler_holds() {
            return problem("simpler");
        }
        if !self.sources_hold() {
            return problem("sources");
        }
        let mut ids = self.ids();
        ids.sort_unstable();
        // 0 is no item's: the tree has a row for it.
        let used = |id: &ItemId| *id == 0 || *id >= self.next_id;
        if self.next_id > LAST_ID {
            return problem("next_id");
        }
        if ids.windows(2).any(|w| w[0] == w[1]) || ids.iter().any(used) {
            return problem("ids");
        }
        let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        for m in &self.meshes {
            if !positive(m.size) || !positive(m.sag) || !m.detail.is_usable() {
                return problem(&m.name);
            }
            if let Some(i) = (m.local_sizes.iter()).find(|i| !i.what.is_usable()) {
                return problem(&i.name);
            }
        }
        if let Some(m) = self.materials.iter().find(|m| !m.material.is_valid()) {
            return problem(&m.material.name);
        }
        if (self.temperature).is_some_and(|t| !t.is_finite() || t <= ABSOLUTE_ZERO) {
            return problem("temperature");
        }
        for s in &self.studies {
            if !self.meshes.iter().any(|m| m.id == s.mesh) {
                return Err(("err_ana_unknown_mesh", s.name.clone()));
            }
            if (s.material).is_some_and(|id| !self.materials.iter().any(|m| m.id == id)) {
                return Err(("err_ana_unknown_material", s.name.clone()));
            }
            if let Err(name) = s.values_hold() {
                return problem(name);
            }
            let fits = |k| s.kind.sensors().contains(&k);
            if let Some(x) = s.sensors.iter().find(|x| !fits(x.what)) {
                return problem(&x.name);
            }
            let of_kind = |v: &super::Solution| s.kind.has_given(&v.values);
            if !s.solution.as_ref().is_none_or(of_kind) {
                return problem(&s.name);
            }
        }
        if let Some(name) = self.bad_kept() {
            return problem(name);
        }
        if let Some(name) = self.bad_parameter_study() {
            return problem(name);
        }
        if let Some(name) = self.bad_hand_check() {
            return problem(name);
        }
        if self.has_bad_limit() {
            return problem("mesh_limits");
        }
        if self.report.as_ref().is_some_and(|r| !r.is_usable()) {
            return problem("report");
        }
        if let Some(fault) = self.templates.iter().find_map(|t| t.fault()) {
            return problem(&fault);
        }
        check_inputs(&self.studies)?;
        self.check_back()
    }

    /// Bodies, connections and groups: values that can be used, links to
    /// items that are there.
    fn structure_holds(&self) -> Result<(), (&'static str, String)> {
        let problem = |detail: &str| Err(("err_ana_file", detail.to_owned()));
        for b in &self.bodies {
            let material = |id| self.materials.iter().any(|m| m.id == id);
            let mesh = |id| self.meshes.iter().any(|m| m.id == id);
            if !b.is_usable() || !b.material.is_none_or(material) || !b.mesh.is_none_or(mesh) {
                return problem(&b.name);
            }
        }
        let mut shown: Vec<_> = self.bodies.iter().map(|b| b.shown()).collect();
        shown.sort_unstable();
        if shown.windows(2).any(|w| w[0] == w[1]) {
            return problem("a body listed twice");
        }
        let known = |groups: &[ItemId]| groups.iter().all(|g| self.group(*g).is_some());
        for c in &self.connections {
            if !c.is_usable() || !known(&c.first.groups) || !known(&c.second.groups) {
                return problem(&c.name);
            }
        }
        if let Some(g) = self.groups.iter().find(|g| !g.is_usable()) {
            return problem(&g.name);
        }
        if let Some(i) = self.supported().find(|i| !known(i.groups)) {
            return problem(i.name);
        }
        Ok(())
    }

    /// Every id given out that is still in use.
    fn ids(&self) -> Vec<ItemId> {
        let mut ids: Vec<ItemId> = self.supported().map(|i| i.id).collect();
        ids.extend(self.materials.iter().map(|m| m.id));
        ids.extend(self.meshes.iter().map(|m| m.id));
        ids.extend(self.bodies.iter().map(|b| b.id));
        ids.extend(self.connections.iter().map(|c| c.id));
        ids.extend(self.groups.iter().map(|g| g.id));
        ids.extend(self.parameter_studies.iter().map(|p| p.id));
        ids.extend(self.hand_checks.iter().map(|h| h.id));
        ids.extend(self.sources.iter().map(|c| c.id));
        for s in &self.studies {
            ids.push(s.id);
            ids.extend(s.sensors.iter().map(|x| x.id));
            ids.extend(s.kept.iter().map(|k| k.id));
        }
        ids
    }
}
