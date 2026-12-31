// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of the update (docs/design/features.md §14): the
//! cache of feature results, the count of features run, and the Update
//! Diagnosis window. Front ends (the window, MCP) only call these.

use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::update::UpdateCache;

/// The Update Diagnosis window: the failed features it lists and the row
/// the buttons act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    /// The failed features, in tree order.
    pub rows: Vec<FeatureId>,
    /// The selected row (an index into `rows`).
    pub selected: usize,
}

/// One row of the window, written out in the session's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosisRow {
    pub feature: FeatureId,
    pub name: String,
    /// Why it failed: the failure and its detail.
    pub reason: String,
    /// Edit can redefine it.
    pub editable: bool,
    /// Delete can delete it.
    pub deletable: bool,
    /// Deactivate can deactivate it (features.md §15).
    pub deactivatable: bool,
    /// Isolate can cut it from its parents: a sketch with elements that follow
    /// 3D geometry keeps them as ordinary geometry.
    pub isolatable: bool,
    /// A warning, not a failure: the feature was made and keeps its result
    /// (stale edits, an option left out); drawn yellow, not red.
    pub warning: bool,
}

/// What the session keeps about the update.
#[derive(Default)]
pub struct UpdateState {
    pub cache: UpdateCache,
    /// Results kept from one run of the program to the next.
    pub(crate) geometry: crate::session_kept_geometry::State,
    pub window: Option<Diagnosis>,
    /// The failed features as of the last action that could open the window
    /// (no command running, not in the Sketcher): the window opens when an
    /// action leaves a failure that is not among them.
    known: Vec<FeatureId>,
    /// The features with a warning as of the last action; `None` before the
    /// first update of a document.
    pub(crate) warned: Option<Vec<FeatureId>>,
    /// The warning the status line says, while it says one.
    pub(crate) told: Option<(FeatureId, String)>,
    /// Manual update: the features to update, in tree order (empty when
    /// the build is up to date).
    pub pending: Vec<FeatureId>,
    /// Update was asked for: the next refresh rebuilds whatever the mode.
    pub force: bool,
    /// The document the build is of ([`Session::serial`]).
    built_serial: Option<u64>,
    /// The readings of the kept measures that resolved, in the decimals of the
    /// options.
    pub kept: Vec<(FeatureId, crate::measure::Report)>,
    /// The notes on the part as the solid is now (session/part_notes.rs).
    pub notes: Vec<crate::part_notes::Shown>,
    /// The notes of the document they were read from.
    pub noted: crate::part_notes::NoteTable,
}

impl Session {
    // ---- the update -----------------------------------------------------------------

    /// Brings `cx.build` up to date with the document, running only the
    /// features whose key changed.
    #[doc(hidden)]
    pub fn rebuild(&mut self) {
        // New constraints take their part-wide numbers as part of the change
        // that made them.
        self.cx.doc.state.number_constraints();
        self.take_kept_geometry();
        let held = self.holds_update();
        self.update.cache.hold(held);
        // Measures that formulas read come first, each in its place, with the
        // values that follow them (values.md).
        let placed =
            crate::build::placed_measures::settle(&mut self.cx.doc, &mut self.update.cache);
        let mut made = crate::build::build_cached(&self.cx.doc, &mut self.update.cache);
        placed.show_in(&self.cx.doc, &mut made);
        self.update.cache.hold(false);
        self.renew_kept_geometry(made.interrupted);
        let before = std::mem::replace(&mut self.cx.build, made);
        // A sketch on a plane that this update made opens now.
        if let Some(sketch) = self.cx.sketch_to_enter.take() {
            self.cx.enter_sketch(sketch);
            self.cx.sketch_to_enter = None;
        }
        // Fold/Unfold: the sheets are drawn and picked flat.
        if self.unfolded {
            crate::sheet_metal::unfold_shapes(&self.cx.doc, &mut self.cx.build);
        }
        // Stopped by Cancel: what was not updated keeps the result it had
        // (long-operations.md), of this document and folded as now.
        if self.cx.build.interrupted
            && self.update.built_serial == Some(self.serial)
            && self.built_unfolded == self.unfolded
        {
            self.cx.build.keep_results_of(&before);
        }
        if self.update.built_serial == Some(self.serial) {
            self.cx.build.remember_good(&self.cx.doc, &before);
        }
        self.update.built_serial = Some(self.serial);
        // A product has no features: its view is its components' solids
        // (workspace_assembly.rs).
        if self.cx.doc.is_product() {
            self.cx.build.shapes = self.assembly.shapes.clone();
            self.cx.build.part_names = self.assembly.part_names.clone();
            self.cx.build.materials = self.assembly.materials.clone();
        }
        // An analysis has none either: its view is its part's solids
        // (workspace_analysis.rs).
        if let Some(part) = self.cx.analysis.source.as_ref() {
            self.cx.build.shapes = part.shapes.clone();
            self.cx.build.members = part.members.clone();
            self.cx.build.absorbed = part.absorbed.clone();
        }
        // A part edited in context shows the other components with its own
        // solids (in-context.md).
        if let Some(scene) = &self.context {
            self.cx.build.shapes.extend(scene.shapes.iter().cloned());
        }
        // Projected and intersected elements the update moved are written
        // back into their sketches, as part of the change that moved them
        // (no undo step of their own; sketch-projection.md, "Update").
        let moved = std::mem::take(&mut self.cx.build.sketch_updates);
        for (id, sketch) in &moved {
            if let Some(s) = self.cx.doc.sketch_mut(*id) {
                *s = (**sketch).clone();
            }
            if self.cx.active_sketch == Some(*id) {
                self.sketch_solved = self
                    .cx
                    .doc
                    .sketch_mut(*id)
                    .map(|s| crate::constrain::solve(s, &[]));
            }
        }
        self.cx.build.sketch_updates = moved;
        // Artisan graphs keep what the update gave them: the geometry their
        // reference nodes read is given to them again until the next
        // update (artisan-core.md §11).
        for (id, r) in &self.cx.build.artisan {
            if let Some(crate::doc::FeatureKind::Artisan(a)) =
                self.cx.doc.feature_mut(*id).map(|f| &mut f.kind)
            {
                a.results = r.clone();
            }
        }
        self.leave_work(held, self.cx.build.interrupted);
        if !self.cx.build.interrupted {
            self.cx.doc.readings =
                crate::build::placed_measures::all_readings(&self.cx.doc, &self.cx.build);
        }
        self.refresh_kept_measures();
        crate::diag::log_update(&self.cx.doc, &self.cx.build, &mut self.diag.logged);
    }

    /// Fold/Unfold (sheetmetal-core.md §4): shows the part's sheets flat,
    /// or folded again. A view state: the document does not change.
    pub fn toggle_unfold(&mut self) {
        self.unfolded = !self.unfolded;
        self.refresh();
    }

    /// Whether the sheets are shown flat (Fold/Unfold).
    pub fn unfolded(&self) -> bool {
        self.unfolded
    }

    /// The flat pattern of `body`'s sheet as the update left it, or `None`
    /// for a body without a sheet (or one whose walls overlap flat).
    pub fn flat_pattern(&self, body: FeatureId) -> Option<kangal_kernel::sheet::FlatPattern> {
        let sheet = crate::sheet_metal::body_sheet(&self.cx.doc, &self.cx.build, body)?;
        sheet.part.flat_pattern().ok()
    }

    /// How long the last update took, feature by feature
    /// (docs/design/diagnostics.md).
    pub fn update_timings(&self) -> &crate::diag::UpdateTimings {
        &self.cx.build.timings
    }

    /// How long opening the document took, if it was opened from a file.
    pub fn open_timing(&self) -> Option<crate::diag::OpenTiming> {
        self.diag.open
    }

    /// Every failed feature with its stage, error, message and inputs by
    /// topological name, in tree order (the records the log writes).
    pub fn failure_records(&self) -> Vec<crate::diag::FailureRecord> {
        crate::diag::failures(&self.cx.doc, &self.cx.build)
    }

    /// Computes the readings of the kept measures again (after an update or
    /// a change of the decimals).
    pub(crate) fn refresh_kept_measures(&mut self) {
        self.refresh_part_notes();
        let d = self.cx.options.reading_format();
        let doc = &self.cx.doc;
        self.update.kept = self
            .cx
            .build
            .measures
            .iter()
            .filter_map(|(id, elements)| match &doc.feature(*id)?.kind {
                crate::doc::FeatureKind::Measure(def) => Some((*id, def.report(elements, d))),
                _ => None,
            })
            .collect();
    }

    /// The kept measures with their readings and the label the view draws
    /// (`Report::overlay`), in tree order.
    pub fn kept_measures(&self) -> &[(FeatureId, crate::measure::Report)] {
        &self.update.kept
    }

    /// Manual update (Tools > Options > Part infrastructure > Update):
    /// whether the change since the last update may wait for Update, and if
    /// so the features it marks. It may wait when the update mode is Manual
    /// and the document holds the same features in the same order as when
    /// it was last built (a value, a sketch, a deactivation changed): the
    /// changed features and every solid feature after them in their bodies, their
    /// users and the booleans of their bodies, again and again. A feature
    /// added, deleted or moved updates at once (a new sketch needs its plane,
    /// a new feature its result), and so does a change nothing reads (a
    /// name, Hide / Show): the cached update runs nothing for it. A
    /// parameter change is a change too: the features whose formula it
    /// breaks or mends are marked like changed ones.
    pub(crate) fn defer_update(&mut self) -> bool {
        if !self.cx.options.manual_update {
            return false;
        }
        let Some((old, in_work)) = &self.built_from else {
            return false;
        };
        let now = &self.cx.doc.state.features;
        if *in_work != self.cx.doc.state.in_work
            || old.len() != now.len()
            || old.iter().zip(now).any(|(a, b)| a.id != b.id)
        {
            return false;
        }
        let mut changed: Vec<FeatureId> = old
            .iter()
            .zip(now)
            .filter(|(a, b)| {
                a.deactivated != b.deactivated
                    || crate::update::definition_key(a) != crate::update::definition_key(b)
            })
            .map(|(_, b)| b.id)
            .collect();
        // Another play cuts every hole and its copies anew.
        if self.built_play != self.cx.doc.state.hole_rules.play {
            let holes = now
                .iter()
                .filter(|f| matches!(f.kind, FeatureKind::Hole(_)) || f.kind.is_pattern());
            changed.extend(holes.map(|f| f.id));
        }
        // A parameter change that breaks or mends a formula changes what the
        // update makes of the feature it drives (it fails where it stands)
        // without changing the feature: that feature waits too (review R12).
        let failing: Vec<FeatureId> = self
            .cx
            .doc
            .formula_failures()
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        for f in now {
            let was = self.cx.build.error(f.id) == Some("err_formula");
            if was != failing.contains(&f.id) && !changed.contains(&f.id) {
                changed.push(f.id);
            }
        }
        if changed.is_empty() {
            return false;
        }
        let doc = &self.cx.doc;
        let mut marked: Vec<FeatureId> = Vec::new();
        let mut todo = changed;
        while let Some(id) = todo.pop() {
            if marked.contains(&id) {
                continue;
            }
            marked.push(id);
            todo.extend(doc.users_of(id));
            // A solid feature changes its body's state: what follows it in
            // the body reads that state (a sketch only through its support,
            // which `users_of` covers).
            let solid = doc
                .feature(id)
                .is_some_and(|f| !matches!(f.kind, crate::doc::FeatureKind::Sketch(_)));
            if let Some(body) = doc.body_of(id).filter(|b| solid && doc.is_body(*b)) {
                let members = doc.members(body);
                if let Some(at) = members.iter().position(|m| *m == id) {
                    todo.extend(members[at + 1..].iter().copied().filter(|m| {
                        doc.feature(*m)
                            .is_some_and(|f| !matches!(f.kind, crate::doc::FeatureKind::Sketch(_)))
                    }));
                }
                todo.extend(doc.operated_by(body));
            }
        }
        self.update.pending = now
            .iter()
            .map(|f| f.id)
            .filter(|id| marked.contains(id))
            .collect();
        true
    }

    /// The first feature that failed, by name, and why.
    pub fn first_failure(&self) -> Option<String> {
        let id = *self.failed_features().first()?;
        let name = &self.cx.doc.feature(id)?.name;
        let why = self.cx.build.error_text(self.lang, id)?;
        Some(format!("{name}: {why}"))
    }

    /// Whether something waits for Update (manual update).
    pub fn needs_update(&self) -> bool {
        !self.update.pending.is_empty()
            || self.cx.constraints.status.needs_update
            || self.cx.build.interrupted
    }

    /// Whether the last update was interrupted (Cancel in the front end's
    /// progress dialog, long-operations.md): the features from where it
    /// stopped on are not updated until Update.
    pub fn update_interrupted(&self) -> bool {
        self.cx.build.interrupted
    }

    /// The features marked to update (manual update), in tree order.
    pub fn to_update(&self) -> &[FeatureId] {
        &self.update.pending
    }

    /// How many features the session's updates ran (a feature taken from
    /// the cache is not counted). Tests and MCP read it to measure work.
    pub fn update_runs(&self) -> u64 {
        self.update.cache.runs()
    }

    /// How many updates the session ran so far (cumulative): an agent sees
    /// an update happen even when every feature came from the cache.
    pub fn update_count(&self) -> u64 {
        self.update.cache.updates()
    }

    /// The session's cache of feature results.
    pub fn update_cache(&self) -> &UpdateCache {
        &self.update.cache
    }

    /// The update error the tree shows on `feature`, in the session's
    /// language. The sketch being edited shows none for being unsolved: in
    /// the Sketcher its conflict is drawn in the Sketcher's own colours, as
    /// before (features.md §14, "An unsolved sketch"); the error is back on
    /// leaving it.
    pub fn tree_failure(&self, feature: FeatureId) -> Option<String> {
        if self.cx.active_sketch == Some(feature)
            && self.cx.build.error(feature) == Some("err_sketch_unsolved")
        {
            return None;
        }
        if self.cx.build.warned(feature) {
            return None;
        }
        self.cx.build.error_text(self.lang, feature)
    }

    /// The warning the tree shows on `feature` (drawn yellow, not red): it
    /// was made and keeps its result, with a note (stale Control Points
    /// edits, a sheet metal option left out). `None` for a failure, which
    /// [`Session::tree_failure`] gives.
    pub fn tree_warning(&self, feature: FeatureId) -> Option<String> {
        if !self.cx.build.warned(feature) {
            return None;
        }
        self.cx.build.error_text(self.lang, feature)
    }

    /// The features made with a warning in the last update, in tree order.
    pub fn warned_features(&self) -> Vec<FeatureId> {
        if self.cx.doc.product().is_some() {
            return Vec::new();
        }
        self.cx
            .doc
            .state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|&id| self.cx.build.warned(id))
            .collect()
    }

    /// What Update Diagnosis lists: the failures and the warnings, in tree
    /// order.
    fn diagnosis_features(&self) -> Vec<FeatureId> {
        if self.cx.doc.product().is_some() {
            return self.failed_features();
        }
        self.cx
            .doc
            .state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|&id| self.cx.build.error(id).is_some())
            .collect()
    }

    /// The features that failed in the last update, in tree order (not
    /// those made with a warning, [`Session::warned_features`]). In a
    /// product: its constraints that Update could not apply (conflicting)
    /// or whose elements are gone (broken), as their selection items
    /// (`product::constraint_item`).
    pub fn failed_features(&self) -> Vec<FeatureId> {
        if let Some(p) = self.cx.doc.product() {
            use crate::asm_constraint::State;
            return p
                .constraints
                .iter()
                .filter(|k| {
                    matches!(
                        self.cx.constraints.status.state(k.id),
                        Some(State::Conflicting | State::Broken(_))
                    )
                })
                .map(|k| crate::product::constraint_item(k.id))
                .collect();
        }
        self.cx
            .doc
            .state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|&id| self.cx.build.failed(id))
            .collect()
    }

    // ---- Update Diagnosis -----------------------------------------------------------

    pub fn update_diagnosis(&self) -> Option<&Diagnosis> {
        self.update.window.as_ref()
    }

    /// The rows of the window (empty when it is closed).
    pub fn diagnosis_rows(&self) -> Vec<DiagnosisRow> {
        let Some(d) = &self.update.window else {
            return Vec::new();
        };
        d.rows
            .iter()
            .filter_map(|&id| self.diagnosis_row(id))
            .collect()
    }

    /// What is told of a feature or constraint that failed or has a warning.
    pub(crate) fn diagnosis_row(&self, id: FeatureId) -> Option<DiagnosisRow> {
        if let Some(k) = crate::product::constraint_of(id) {
            return self.constraint_row(id, k);
        }
        let f = self.cx.doc.feature(id)?;
        Some(DiagnosisRow {
            feature: id,
            name: f.name.clone(),
            reason: self.cx.build.error_text(self.lang, id).unwrap_or_default(),
            editable: f.kind.is_editable(),
            deletable: self.cx.doc.deletable(id),
            deactivatable: self.cx.doc.can_deactivate(id),
            isolatable: self.cx.doc.sketch(id).is_some_and(|s| !s.links.is_empty())
                || crate::in_context::link_of(&f.kind).is_some(),
            warning: self.cx.build.warned(id),
        })
    }

    /// The row of an assembly constraint: Edit, Deactivate and Delete are
    /// those of the tree (the update error of a product).
    fn constraint_row(
        &self,
        item: FeatureId,
        id: crate::asm_constraint::ConstraintId,
    ) -> Option<DiagnosisRow> {
        use crate::asm_constraint::State;
        let k = self.cx.doc.product()?.constraint(id)?;
        let reason = match self.cx.constraints.status.state(id) {
            Some(State::Broken(key)) => crate::i18n::tr(self.lang, key),
            _ => crate::i18n::tr(self.lang, "asm_state_conflicting"),
        };
        Some(DiagnosisRow {
            feature: item,
            name: k.name.clone(),
            reason: reason.to_owned(),
            editable: true,
            deletable: true,
            deactivatable: k.active,
            isolatable: false,
            warning: false,
        })
    }

    /// Opens the window on the failed features and those made with a
    /// warning (command `update_diagnosis`).
    pub(crate) fn open_update_diagnosis(&mut self) {
        let rows = self.diagnosis_features();
        if !rows.is_empty() {
            self.update.known = self.failed_features();
            self.update.window = Some(Diagnosis { rows, selected: 0 });
        }
    }

    /// Selects the row of `feature` (a click on it).
    pub fn diagnosis_select(&mut self, feature: FeatureId) -> bool {
        let Some(d) = &mut self.update.window else {
            return false;
        };
        match d.rows.iter().position(|&r| r == feature) {
            Some(i) => {
                d.selected = i;
                true
            }
            None => false,
        }
    }

    fn diagnosis_selected(&self) -> Option<FeatureId> {
        let d = self.update.window.as_ref()?;
        d.rows.get(d.selected).copied()
    }

    /// Edit: closes the window and redefines the selected feature (a sketch
    /// opens in the Sketcher).
    pub fn diagnosis_edit(&mut self) -> bool {
        let Some(id) = self.diagnosis_selected() else {
            return false;
        };
        if !self
            .diagnosis_rows()
            .iter()
            .any(|r| r.feature == id && r.editable)
        {
            return false;
        }
        self.update.window = None;
        if crate::product::constraint_of(id).is_some() {
            // Edit Constraint, on its row.
            self.cancel();
            self.click(id, false);
            return self.run("asm_constraint_edit");
        }
        self.activate(id);
        true
    }

    /// Delete: deletes the selected feature through the ordinary Delete
    /// (its rules, its dependents, one undo step). The window stays with the
    /// failures that are left, and closes when none is.
    pub fn diagnosis_delete(&mut self) -> bool {
        let Some(id) = self.diagnosis_selected() else {
            return false;
        };
        let constraint = crate::product::constraint_of(id).is_some();
        if self.cx.active_sketch.is_some() || !(constraint || self.cx.doc.deletable(id)) {
            return false;
        }
        self.cancel();
        // The click is the step a replay needs to select the same feature.
        self.click(id, false);
        self.run("delete")
    }

    /// Mend: closes the window and opens Mend Lost Picks, which lists what the
    /// features of the window lost.
    pub fn diagnosis_mend(&mut self) -> bool {
        if !self.can_mend() {
            return false;
        }
        self.cancel();
        self.click_empty();
        let done = self.run("mend_picks");
        // It says so when no pick is lost: the window stays.
        if self.active_id() == Some("mend_picks") {
            self.update.window = None;
        }
        done
    }

    /// Can the window offer Mend? A constraint of a product has its own dialog.
    pub fn can_mend(&self) -> bool {
        self.update.window.is_some() && self.enabled("mend_picks")
    }

    /// Deactivate: deactivates the selected feature through the ordinary
    /// Deactivate (its dialog when others depend on it; features.md §15).
    /// A deactivated feature is no failure, so it leaves the window.
    pub fn diagnosis_deactivate(&mut self) -> bool {
        let Some(id) = self.diagnosis_selected() else {
            return false;
        };
        if let Some(k) = crate::product::constraint_of(id) {
            if !self
                .cx
                .doc
                .product()
                .and_then(|p| p.constraint(k))
                .is_some_and(|k| k.active)
            {
                return false;
            }
            self.cancel();
            self.click(id, false);
            return self.run("asm_constraint_toggle");
        }
        if self.cx.active_sketch.is_some() || !self.cx.doc.can_deactivate(id) {
            return false;
        }
        self.cancel();
        // The click is the step a replay needs to select the same feature
        // (review R11: a selection set behind the journal's back replayed
        // Deactivate on whatever was selected then).
        self.click(id, false);
        self.run("deactivate")
    }

    /// Isolate: cuts the selected sketch from the 3D geometry its projected and
    /// intersected elements follow; they stay where they are as ordinary
    /// geometry (one undo step), so the sketch no longer fails for a lost
    /// source and the update goes on after it.
    pub fn diagnosis_isolate(&mut self) -> bool {
        let Some(id) = self.diagnosis_selected() else {
            return false;
        };
        if !self
            .diagnosis_rows()
            .iter()
            .any(|r| r.feature == id && r.isolatable)
        {
            return false;
        }
        self.isolate_feature(id)
    }

    /// Isolates `id` (a sketch with projected or intersected elements, or a
    /// linked in-context feature): one undo step, and one journal step
    /// (`Step::Isolate`) so a macro replays it (review R11).
    pub(crate) fn isolate_feature(&mut self, id: FeatureId) -> bool {
        let isolatable = self.cx.doc.sketch(id).is_some_and(|s| !s.links.is_empty())
            || self
                .cx
                .doc
                .feature(id)
                .is_some_and(|f| crate::in_context::link_of(&f.kind).is_some());
        if self.cx.active_sketch.is_some() || !isolatable {
            return false;
        }
        let _rec = self.rec(|_| Some(crate::journal::Step::Isolate { feature: id }));
        // An external reference keeps its geometry and forgets its source
        // (in-context.md).
        if self.isolate_link(id) {
            return true;
        }
        self.cancel();
        self.cx.doc.checkpoint();
        if let Some(s) = self.cx.doc.sketch_mut(id) {
            let linked: Vec<_> = s.links.iter().map(|l| l.element).collect();
            for e in linked {
                s.isolate(e);
            }
        }
        self.refresh();
        true
    }

    /// The features the last update did not reach because an earlier one
    /// failed, in tree order.
    pub fn not_updated_features(&self) -> Vec<FeatureId> {
        self.cx
            .doc
            .state
            .features
            .iter()
            .map(|f| f.id)
            .filter(|id| self.cx.build.not_updated.contains(id))
            .collect()
    }

    /// Close.
    pub fn diagnosis_close(&mut self) {
        self.update.window = None;
    }

    /// After every update: keeps the open window's rows current, and opens
    /// it when the action left a failure that was not there before. Never
    /// while a command runs (a dialog's preview does not open it) or in the
    /// Sketcher (it opens once the sketch is left), never twice for the same
    /// failures. A warning alone never opens it; an open window lists the
    /// warnings too.
    pub(crate) fn note_failures(&mut self) {
        let failed = self.failed_features();
        let listed = self.diagnosis_features();
        if let Some(d) = &mut self.update.window {
            let selected = d.rows.get(d.selected).copied();
            d.rows = listed.clone();
            d.selected = selected
                .and_then(|s| d.rows.iter().position(|&r| r == s))
                .unwrap_or(0)
                .min(d.rows.len().saturating_sub(1));
            if d.rows.is_empty() {
                self.update.window = None;
            }
        }
        if self.active_id().is_some() || self.cx.active_sketch.is_some() {
            return;
        }
        if failed.iter().any(|f| !self.update.known.contains(f)) && self.update.window.is_none() {
            self.update.window = Some(Diagnosis {
                rows: listed,
                selected: 0,
            });
        }
        self.update.known = failed;
        self.tell_new_warnings();
    }

    /// A new document: every failure in it is new (the window opens after
    /// reading a file with a failing feature).
    pub(crate) fn forget_failures(&mut self) {
        self.update.known.clear();
        self.update.warned = None;
        self.update.window = None;
    }
}
