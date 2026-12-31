// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of plugins in the open part (docs/design/plugin-results.md):
//! double-click opens the plugin's dialog on its values, a change takes the
//! place of the old result, and a part whose plugin is not here says so.
//! Nothing of a plugin runs by opening a part.

use crate::doc::FeatureId;
use crate::journal::Step;
use crate::plugin_result::{PluginResult, ResultChange};
use crate::plugin_script::{hooks, Here};
use crate::session::Session;

impl Session {
    /// Feature `id` is of a plugin that is here: its dialog opens on what
    /// it was given. False: it is edited as any other.
    pub(super) fn open_result(&mut self, id: FeatureId) -> bool {
        let Some(result) = self.cx.doc.plugin_result(id).cloned() else {
            return false;
        };
        let Some(hooks) = hooks().filter(|h| (h.here)(&result).opens()) else {
            return false;
        };
        // The journal has the change itself, not the dialog it comes from.
        let _rec = self.rec(|_| None);
        self.cancel();
        self.note_command_start();
        self.cx.exit_sketch();
        self.active = (hooks.open)(&mut self.cx, &result, id);
        if self.active.is_none() {
            return false;
        }
        self.begin_field_formulas();
        self.refresh();
        true
    }

    /// Says that the plugin of `result` is not here, is off or is of
    /// another version. Nothing is said when all is well.
    pub(crate) fn tell_result(&mut self, result: &PluginResult) {
        let here = hooks().map_or(Here::Missing, |h| (h.here)(result));
        let own = format!("{} {}", result.plugin_name, result.version);
        let (key, detail) = match here {
            Here::Ready => return,
            Here::Missing => ("note_plugin_missing", own),
            Here::Off => ("note_plugin_off", own),
            Here::Other(version) => ("note_plugin_other", format!("{own} ({version})")),
        };
        self.give_notice_of(key, detail);
    }

    /// A part was opened: a plugin its features came from and that is not
    /// here as it was is named, the first of them.
    pub(crate) fn tell_missing_plugins(&mut self) {
        if self.notice.is_some() {
            return;
        }
        let state = &self.cx.doc.state;
        let computed = state.computations.iter().map(|c| &c.of);
        let all: Vec<PluginResult> = (state.plugin_results.iter().chain(computed))
            .cloned()
            .collect();
        for result in all {
            self.tell_result(&result);
            if self.notice.is_some() {
                return;
            }
        }
    }

    /// The script of a plugin has ended within the undo group of its run:
    /// what the group made is kept as `result`. False: it made nothing.
    pub fn remember_result(&mut self, result: PluginResult) -> bool {
        let Some(from) = self.group_from.filter(|_| self.cx.doc.is_part()) else {
            return false;
        };
        let step = result.clone();
        let rec = self.rec(|_| Some(Step::RememberResult { result: step }));
        let kept = self.cx.doc.remember_result(result, from);
        if !kept {
            rec.discard();
        }
        self.generation += 1;
        kept
    }

    /// A result made again takes the place of the old one, as one undo
    /// step. The error says why not; the part is then as it was.
    pub fn change_result(&mut self, change: &ResultChange) -> Result<(), String> {
        if self.refuses_edit() {
            return Err("this document is read-only".into());
        }
        if self.active.is_some() {
            self.cancel();
        }
        let rec = self.rec(|_| {
            Some(Step::ChangeResult {
                change: Box::new(change.clone()),
            })
        });
        let before = self.cx.doc.state.clone();
        if let Err(why) = self.cx.doc.apply_change(change) {
            rec.discard();
            return Err(why);
        }
        self.cx.doc.checkpoint_from(before);
        self.cx.selection.clear();
        self.refresh();
        Ok(())
    }

    /// The feature selected, when it is of a plugin's result.
    pub(crate) fn selected_of_result(&self) -> Option<FeatureId> {
        let mut selected = self.cx.selected_features();
        let id = selected.next().filter(|_| selected.next().is_none())?;
        self.cx.doc.plugin_result(id).map(|_| id)
    }

    /// The commands of a result's feature in the tree: edit it by itself, or
    /// let the features be ordinary ones from now on.
    pub(crate) fn run_of_result(&mut self, id: &str) -> bool {
        let Some(feature) = self.selected_of_result() else {
            return false;
        };
        if id == "result_alone" {
            self.activate_alone(feature);
            return true;
        }
        if self.refuses_edit() {
            return false;
        }
        self.cx.doc.checkpoint();
        self.cx.doc.forget_result(feature)
    }
}
