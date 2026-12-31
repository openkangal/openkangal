// SPDX-License-Identifier: AGPL-3.0-or-later
//! OK of the running dialog, and Cancel of an OK or a preview that takes
//! long (docs/design/long-operations.md, "Cancel of a dialog's OK").

use super::Session;
use crate::command::{Command, Flow};
use crate::doc::FeatureId;
use crate::i18n::tr;
use crate::journal::Step;
use crate::plugin_script::{hooks, ScriptCall};
use crate::progress::{self, Stopped};
use kangal_kernel::geom::Mesh;
use kangal_kernel::interrupt;

/// The message where an OK would make features wait for each other.
const WAITS_FOR_ITSELF: &str = "err_ref_later";

/// The message after Cancel stopped an OK.
const STOPPED_OK: &str = "err_stopped";

impl Session {
    pub fn ok(&mut self) {
        self.say_computing();
        self.follow_before_acting();
        let rec = self.rec(|s| (s.active.is_some() && !s.journal_quiet()).then_some(Step::Ok));
        let Some(mut cmd) = self.active.take() else {
            return;
        };
        self.cx.committed = None;
        let depth = self.cx.doc.undo_depth();
        let redefined = cmd.editing().is_some();
        let formulas = self.field_formulas.clone();
        let rings = self.cx.doc.order();
        let Ok(done) = progress::stoppable(|| cmd.ok(&mut self.cx)) else {
            rec.discard();
            self.back_to_dialog(cmd, depth);
            return;
        };
        match done {
            Ok(mut flow) => {
                // Before the update, which would fail everything in the ring.
                let committed = flow == Flow::Finish && self.cx.doc.undo_depth() > depth;
                if let Some(ring) = committed.then(|| self.new_ring(&rings.cyclic)).flatten() {
                    rec.discard();
                    self.back_to_dialog(cmd, depth);
                    self.error = Some(WAITS_FOR_ITSELF);
                    self.cx.note = Some(("ok_ring", ring));
                    self.take_note();
                    return;
                }
                if flow == Flow::Finish {
                    self.commit_field_formulas(cmd.as_ref());
                    if cmd.go_on(&mut self.cx) {
                        flow = Flow::Continue;
                    }
                }
                // Under a front end's Cancel the update runs while the
                // command can still come back.
                if flow == Flow::Finish && progress::current().is_some() {
                    self.refresh();
                    if self.cx.build.interrupted && self.cx.doc.undo_depth() > depth {
                        rec.discard();
                        self.field_formulas = formulas;
                        self.back_to_dialog(cmd, depth);
                        return;
                    }
                }
                if flow == Flow::Finish && redefined && self.cx.doc.undo_depth() == depth + 1 {
                    self.cx.doc.drop_empty_step();
                }
                self.settle(cmd, flow);
                self.sync_options();
                self.take_note();
            }
            Err(e) => {
                self.error = Some(e);
                self.rounds.1 += 1;
                self.active = Some(cmd);
                rec.discard();
            }
        }
        self.run_follow_up();
    }

    /// The features that wait for each other since this OK, in words: it took an
    /// element that is made from what it changes. `before`: those that did already.
    ///
    /// Decision: asked here for every command and not in each: a dialog that
    /// forgot to look accepted such an element, and then nothing was computed.
    fn new_ring(&self, before: &[FeatureId]) -> Option<String> {
        let now = self.cx.doc.order();
        let mut new = now.cyclic.iter().filter(|f| !before.contains(f));
        // What only stands behind the ring is in the list too, but in no ring.
        let ring = new.find_map(|f| {
            let ring = self.cx.doc.ring_through(*f);
            (!ring.is_empty()).then_some(ring)
        })?;
        let name = |f: &FeatureId| self.cx.doc.feature(*f).map(|f| f.name.clone());
        let names: Vec<String> = ring.iter().chain(&ring[..1]).filter_map(name).collect();
        // Decision: words, not an arrow: the font of the window has none.
        Some(names.join(", then "))
    }

    /// Cancel stopped the OK of `cmd`: the document is as it was when its
    /// undo depth was `depth`, and the dialog is open again with its values.
    fn back_to_dialog(&mut self, cmd: Box<dyn Command>, depth: usize) {
        self.cx.doc.roll_back_to(depth);
        self.cx.committed = None;
        self.cx.follow_up = None;
        self.cx.note = None;
        self.active = Some(cmd);
        self.refresh();
        self.error = Some(STOPPED_OK);
    }

    /// The front end's progress says what is computed before the first
    /// feature is updated: the feature the dialog redefines, or the command.
    fn say_computing(&self) {
        let Some(cmd) = &self.active else { return };
        let feature = cmd.editing().and_then(|id| self.cx.doc.feature(id));
        let item = feature.map_or_else(|| tr(self.lang, cmd.id()), |f| &f.name);
        progress::computing(&self.cx.doc.state.name, item);
    }

    /// The running command follows the document and its own rows, unless
    /// Cancel stops it.
    pub(super) fn synced_preview(&mut self) -> Result<Option<Mesh>, Stopped> {
        let Some(cmd) = self.active.as_mut() else {
            return Ok(None);
        };
        let cx = &mut self.cx;
        let call = progress::stoppable(|| {
            cmd.sync(cx);
            cmd.to_try(cx)
        })?;
        if let Some(call) = call {
            self.try_script(&call)?;
        }
        let Some(cmd) = &self.active else {
            return Ok(None);
        };
        progress::stoppable(|| cmd.preview(&self.cx))
    }

    /// Tries the script of the running command for its preview, if that is
    /// to be seen now (`session_preview.rs`).
    fn try_script(&mut self, call: &ScriptCall) -> Result<(), Stopped> {
        let slow = self.active.as_ref().is_some_and(|c| c.slow_to_try());
        let Some(hooks) = hooks().filter(|_| self.wants_preview(slow)) else {
            return Ok(());
        };
        let outcome = progress::stoppable(|| (hooks.attempt)(self, call))?;
        // One cut short says nothing.
        if let Some(cmd) = self.active.as_mut().filter(|_| !interrupt::stopped()) {
            cmd.tried(outcome);
        }
        Ok(())
    }
}
