// SPDX-License-Identifier: AGPL-3.0-or-later
//! The More section at the end of a dialog or of a tool's settings. The
//! session says whether it is open (`Session::more_open`): it remembers it
//! for each command and opens it on a feature that uses a value in it.

use super::App;
use eframe::egui::{CollapsingHeader, Ui};
use kangal_core::i18n::tr;

impl App {
    /// Draws the heading and, when it is open, `rows`.
    pub(super) fn more_section(&mut self, ui: &mut Ui, rows: impl FnOnce(&mut Self, &mut Ui)) {
        let open = self.session.more_open();
        let shown = CollapsingHeader::new(tr(self.session.lang, "tool_settings_more"))
            .id_salt(("more_section", self.session.active_id()))
            .open(Some(open))
            .show(ui, |ui| rows(self, ui));
        if shown.header_response.clicked() {
            self.session.set_more_open(!open);
        }
    }
}
