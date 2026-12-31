// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature: the command that edits it, opened on its data.

use super::Session;
use crate::doc::{FeatureId, FeatureKind};
use crate::journal::Step;

impl Session {
    /// An object was double-clicked: edit it. A feature a plugin made opens
    /// the plugin's dialog, where the plugin is here.
    pub fn activate(&mut self, id: FeatureId) {
        let result = self.cx.doc.plugin_result(id).cloned();
        if result.is_some() && (self.refuses_edit() || self.open_result(id)) {
            return;
        }
        self.activate_alone(id);
        // Why it is not the plugin's dialog.
        if let Some(result) = result {
            self.tell_result(&result);
        }
    }

    /// Edits feature `id` itself, whoever made it: what a journal does, so
    /// that it needs no plugin.
    pub(crate) fn activate_alone(&mut self, id: FeatureId) {
        // A graph may be looked at; its edits are refused one by one.
        let feature = self.cx.doc.feature(id).map(|f| &f.kind);
        if !matches!(feature, Some(FeatureKind::Artisan(_))) && self.refuses_edit() {
            return;
        }
        self.catch_up();
        let _rec = self.rec(|_| Some(Step::Activate { feature: id }));
        self.cancel();
        self.note_command_start();
        match self.cx.doc.feature(id).map(|f| f.kind.clone()) {
            Some(FeatureKind::Sketch(_)) => self.cx.enter_sketch(id),
            // An Artisan graph is edited in its canvas (a window of the front
            // end, MCP `artisan_edit`): the session selects it and says what it
            // holds.
            Some(FeatureKind::Artisan(_)) => {
                self.cx.exit_sketch();
                self.cx.select_only(id);
                self.status_text = self.artisan_status(id);
                self.graph_to_open = Some(id);
            }
            Some(kind) => {
                let edit = crate::registry::openers().edit_feature;
                if let Some(cmd) = edit(&mut self.cx, id, kind) {
                    self.active = Some(cmd);
                }
            }
            None => {}
        }
        self.begin_field_formulas();
        self.refresh();
    }
}
