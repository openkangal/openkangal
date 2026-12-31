// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page Keyboard of the Customize window: the shortcuts there are now, and
//! the way to the editor that changes them (docs/design/shortcuts.md).

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::tr;
use kangal_core::shortcuts::{label, takes_shortcut};

impl App {
    pub(super) fn keyboard_page(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.label(tr(lang, "sc_page_about"));
        self.command(ui, "shortcuts");
        ui.separator();
        let mut assign = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("keyboard_page")
                    .striped(true)
                    .show(ui, |ui| {
                        let all = self.session.shortcuts();
                        for (id, list) in all.iter().filter(|(id, _)| takes_shortcut(id)) {
                            let name = self.session.command_name(id).trim_end_matches("...");
                            let button = egui::Button::new(name).frame_when_inactive(false);
                            let resp = ui.add(button).on_hover_text(tr(lang, "sc_assign_to"));
                            if resp.clicked() {
                                assign = Some(*id);
                            }
                            let own = self.session.shortcut_bindings().is_changed(id);
                            let keys = RichText::new(label(list));
                            ui.label(if own { keys.strong() } else { keys });
                            ui.end_row();
                        }
                    });
            });
        if let Some(id) = assign {
            self.session.assign_shortcut(id);
        }
    }
}
