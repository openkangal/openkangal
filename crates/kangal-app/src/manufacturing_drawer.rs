// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawer Manufacturing of the workbench switcher and the Start menu
//! (docs/design/manufacturability.md, "In the window"): Manufacturing Check,
//! then the check of each process, then the workbenches beside it. What a row does is
//! `kangal_core::start_manufacturing`'s.

use super::workbench_switcher::MenuRow;
use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::start_manufacturing::{checks, further, manufacturing_entry};

impl App {
    /// The contents of the drawer.
    pub(super) fn manufacturing_drawer(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let Some(entry) = manufacturing_entry() else {
            return;
        };
        let state = self.session.start_row(entry);
        for (n, id) in checks().enumerate() {
            if n == 1 {
                ui.separator();
            }
            let row = MenuRow {
                icon: id,
                name: tr(lang, id),
                current: self.session.active_id() == Some(id),
                enabled: state.enabled,
                tip: state.note.map_or("", |note| tr(lang, note)).to_owned(),
            };
            if row.show(ui) {
                self.session.start_check(id);
                ui.close();
            }
        }
        ui.separator();
        for entry in further() {
            self.start_row(ui, entry);
        }
    }
}
