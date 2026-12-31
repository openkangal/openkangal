// SPDX-License-Identifier: AGPL-3.0-or-later
//! What follows every event: the update, checks of the selection, the preview.

use super::Session;
use crate::command::{SelItem, ViewRequest};
use crate::constrain;
use crate::doc::FeatureKind;
use crate::workbench::WorkbenchId;
use kangal_kernel::interrupt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

impl Session {
    /// Re-validates state against the document and updates the model.
    #[doc(hidden)]
    pub fn refresh(&mut self) {
        self.follow_document_units();
        let doc = &self.cx.doc;
        let active_sketch = self.cx.active_sketch;
        self.cx.selection.retain(|item| match item {
            SelItem::Feature(id) => {
                doc.feature(*id).is_some()
                    || (crate::product::is_context_item(*id) && self.context.is_some())
                    || doc.product().is_some_and(|p| {
                        // A row of the Constraints node stays while its
                        // constraint does; its id is no component's.
                        crate::product::is_root_item(*id)
                            || crate::product::constraint_of(*id).is_some_and(|k| p.has_relation(k))
                            || crate::product::component_at(p, *id).is_some()
                    })
                    || doc
                        .analysis()
                        .is_some_and(|a| crate::analysis::has_item(a, *id))
                    // A note just made is what its properties and copies
                    // are asked for next.
                    || doc.drawing().is_some_and(|d| d.has_note(id.0))
            }
            // Checked against the new build below.
            SelItem::Sub { .. } => true,
            SelItem::Element { sketch, id } => {
                active_sketch == Some(*sketch)
                    && doc
                        .sketch(*sketch)
                        .is_some_and(|s| s.element(*id).is_some())
            }
            SelItem::Point { sketch, at } => {
                active_sketch == Some(*sketch)
                    && at.element().is_none_or(|id| {
                        doc.sketch(*sketch).is_some_and(|s| s.element(id).is_some())
                    })
            }
            SelItem::Frame(frame) => frame.system.is_none_or(|s| doc.feature(s).is_some()),
            SelItem::Constraint { sketch, id } => {
                active_sketch == Some(*sketch)
                    && doc
                        .sketch(*sketch)
                        .is_some_and(|s| s.constraint(*id).is_some())
            }
        });
        self.follow_newly_selected_study();
        let doc = &self.cx.doc;
        if active_sketch.is_some_and(|s| doc.sketch(s).is_none()) {
            self.cx.active_sketch = None;
            self.cx.workbench = WorkbenchId::PartDesign;
            self.cx.request_view(ViewRequest::Restore);
        }
        // Finish Sketch brings back the dialog parked for the sketch.
        self.unpark_if_left();
        // Formulas drive their parameters (parameters.md §5): their values
        // are written in, part of the change that made them (no undo step).
        if self.cx.doc.has_drivers() {
            self.cx.doc.prune_dimension_relations();
        }
        self.take_kept_geometry();
        self.cx.doc.apply_relations();
        self.announce_checks();
        // Node graphs publish their numbers and points (artisan-core.md
        // §6), after the formulas they read and before those that read them.
        let mut features = self.cx.doc.state.features.iter();
        let graphs = features.any(|f| matches!(f.kind, FeatureKind::Artisan(_)));
        let after_update = self.graphs_follow_update() && graphs;
        if graphs && !after_update {
            self.apply_artisan();
        }
        self.gate_constraints();
        // New constraints take their part-wide numbers, part of the change
        // that made them.
        self.cx.doc.state.number_constraints();
        // The sketch being edited is kept solved: every change to its geometry
        // or constraints is followed by a solve (part of the same undo step).
        self.sketch_solved = match self.cx.active_sketch {
            Some(id) => self.cx.doc.sketch_mut(id).map(|s| constrain::solve(s, &[])),
            None => None,
        };
        // A view that draws the build otherwise (Fold/Unfold) needs it
        // made again, whatever changed in the document.
        if self.built_unfolded != self.unfolded {
            self.built_from = None;
        }
        // Booleans make the update costly: only a changed document is
        // rebuilt (the build is a pure function of the features).
        let built_from = self
            .built_from
            .as_ref()
            .map(|(features, in_work)| (features, *in_work));
        let now = (&self.cx.doc.state.features, self.cx.doc.state.in_work);
        let mut rebuilt = built_from != Some(now);
        // The play of the holes is cut into them, though no feature holds it.
        rebuilt |= self.built_play != self.cx.doc.state.hole_rules.play;
        // Manual update (features.md §14): a change of existing features
        // only marks them and what depends on them; Update runs it.
        let force = std::mem::take(&mut self.update.force);
        // Update after an interrupted one finishes it, though the document
        // did not change (long-operations.md).
        rebuilt |= force && self.cx.build.interrupted;
        // A dialog, or the graph being edited, may read the expression of a
        // texture that came from a file without it (kept-geometry.md,
        // "Textures").
        let reads = self.active.as_ref().is_some_and(|c| c.reads_textures());
        let binds = (reads || self.graph_in_edit().is_some())
            && self.cx.build.implicit.iter().any(|m| m.1.unbound);
        rebuilt |= binds;
        self.update.cache.bind(binds);
        // A parameter change that left every feature as it was may still break
        // or mend a formula: its errors are the update's, so it goes the same
        // way, waiting for Update in manual mode.
        let params_changed = self.built_params.as_ref() != Some(&self.cx.doc.state.parameters);
        if (rebuilt || params_changed) && !force && self.defer_update() {
            rebuilt = false;
        } else {
            self.update.pending.clear();
            rebuilt |= params_changed;
        }
        if rebuilt {
            self.rebuild();
            self.built_from = Some((
                self.cx.doc.state.features.clone(),
                self.cx.doc.state.in_work,
            ));
            self.built_params = Some(self.cx.doc.state.parameters.clone());
            self.built_play = self.cx.doc.state.hole_rules.play;
            self.built_unfolded = self.unfolded;
            self.work_out_costs();
        }
        // A note changes no feature, so no update tells of it.
        if self.update.noted != self.cx.doc.state.notes {
            self.refresh_part_notes();
        }
        if after_update {
            // The update gave the graphs their kept results. What it had to
            // compute, and formulas that read a new number, follow now.
            self.refresh();
            return;
        }
        self.gather_snap_candidates(rebuilt);
        self.follow_sketch_cut();
        self.generation += 1;
        let built = &self.cx.build;
        self.cx.selection.retain(|item| match item {
            SelItem::Sub { feature, name } => built
                .shape(*feature)
                .is_some_and(|shape| shape.resolve(name).is_ok()),
            _ => true,
        });
        self.preview_due = self.previews_later && self.active.is_some();
        if self.preview_due {
            self.follow_standing(true);
        } else {
            self.follow_command();
        }
        self.note_failures();
    }

    /// What the part costs follows its shape, and formulas what it costs
    /// (docs/design/cost.md, "In the part"). Nothing of the shape can read a
    /// cost, so the build stays as it is.
    fn work_out_costs(&mut self) {
        let count = self.cx.doc.costs().len();
        let Some(costs) = crate::registry::registry().part_costs() else {
            return;
        };
        // One costing may take a price from what another one came to.
        for _ in 0..count {
            if !costs(&mut self.cx) {
                break;
            }
            self.cx.doc.apply_relations();
        }
        if count > 0 {
            self.announce_checks();
            self.built_params = Some(self.cx.doc.state.parameters.clone());
        }
    }

    /// Whether the running command has not followed the last event yet:
    /// what it holds and previews is that of the event before.
    pub fn preview_due(&self) -> bool {
        self.preview_due
    }

    /// Lets the running command follow the last event, if it has not. The
    /// front end calls it where it may take long; an event that reads the
    /// command's result calls it itself.
    pub fn finish_preview(&mut self) {
        if std::mem::take(&mut self.preview_due) {
            self.follow_command();
            self.generation += 1;
        }
    }

    /// [`Self::finish_preview`] before OK or a button, for the commands that
    /// act on what it gives.
    pub(super) fn follow_before_acting(&mut self) {
        if !self.active.as_ref().is_some_and(|c| c.acts_without_sync()) {
            self.finish_preview();
        }
    }

    /// [`Self::finish_preview`] that gives up once the front end cancels the
    /// operation running on this thread (`progress`): the preview shown so
    /// far stays, and the new one is due again (docs/design/long-operations.md,
    /// "Previews").
    pub fn finish_preview_unless_cancelled(&mut self) {
        let _check = interrupt::install(crate::progress::current().map(|p| {
            let check: interrupt::Check = Arc::new(move || p.cancelled());
            check
        }));
        self.finish_preview();
    }

    /// While the preview is still due the running command follows the last
    /// event but for the long work of the kernel, which is stopped before it
    /// starts: its rows and boxes are those of now. The preview stays due.
    /// The next event calls it, and who tells what the dialog holds without
    /// waiting for the preview (docs/design/long-operations.md, "Previews").
    pub fn catch_up(&mut self) {
        if !self.preview_due {
            return;
        }
        let stopped = Arc::new(AtomicBool::new(false));
        let asked = stopped.clone();
        let _check = interrupt::install(Some(Arc::new(move || {
            asked.store(true, Ordering::Relaxed);
            true
        })));
        let cx = &mut self.cx;
        let tries = self.active.as_mut().is_some_and(|cmd| {
            cmd.sync(cx);
            cmd.to_try(cx).is_some()
        });
        self.verdict_open = tries || stopped.load(Ordering::Relaxed);
    }

    /// Whether what the running command says of its result (can OK make it,
    /// why not, its notes) is still to come: the preview is due, and the
    /// work it takes was left out so far ([`Self::catch_up`]).
    pub fn verdict_waits(&self) -> bool {
        self.preview_due && self.verdict_open && self.active.is_some()
    }

    /// The running command follows the document and its own rows: its
    /// preview, and what it holds.
    fn follow_command(&mut self) {
        // What a stopped computation left is no preview: the one shown stays
        // and the new one is still due.
        let computed = match self.synced_preview() {
            Ok(computed) if !interrupt::stopped() => computed,
            _ => {
                self.preview_due = self.active.is_some();
                self.verdict_open = true;
                return;
            }
        };
        self.preview = self.gate_preview(computed);
        // A preview that is a copy elsewhere is shown in the view once, when
        // it first appears; the view never follows later changes of values.
        if self.active.is_none() {
            self.preview_framed = false;
        } else if self.preview.is_some()
            && !self.preview_framed
            && self.active.as_ref().is_some_and(|c| c.reframes_preview())
        {
            self.preview_framed = true;
            self.cx.request_view(ViewRequest::ShowPreview);
        }
        self.cx.held = self.active.as_ref().map_or_else(Vec::new, |c| {
            let mut items = c.held();
            items.extend(c.at_fault().iter().flat_map(|f| f.shown(&self.cx)));
            items
        });
        // Show clash / Stop on clash: the parts a drag finds clashing are
        // highlighted while it goes on, and the face it caught on.
        self.cx.held.extend(self.moves.caught.clone());
        for c in &self.moves.clashing {
            self.cx
                .held
                .push(SelItem::Feature(crate::product::view_id(*c, 0)));
        }
        self.follow_standing(false);
    }
}
