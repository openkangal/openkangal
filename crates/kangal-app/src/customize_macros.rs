// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page Macros of the Customize window
//! (docs/design/interface-customize.md, "Macros"): recording, names, running
//! and deleting. A macro is a command (`kangal_core::interface::macros`), so its
//! button and shortcut are made where those of any command are.

use super::customize_toolbars::text_box;
use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::interface::macros::SLOTS;

impl App {
    pub(super) fn macros_page(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.horizontal_wrapped(|ui| {
            self.command(ui, "macro_record");
            self.command(ui, "shortcuts");
        });
        ui.horizontal_wrapped(|ui| {
            text_box(ui, &mut self.customize.text, tr(lang, "if_macro_paste"));
            let any = !self.customize.text.trim().is_empty();
            let add = egui::Button::new(tr(lang, "if_macro_import"));
            if ui.add_enabled(any, add).clicked() {
                let text = std::mem::take(&mut self.customize.text);
                let number = self.session.interface().macros().len() + 1;
                let name = tr(lang, "macro_new_name").replace("{}", &number.to_string());
                let added = self.session.interface_mut().add_macro(&name, &text);
                let refused = added.is_none().then(|| tr(lang, "if_macro_refused"));
                self.customize.note = refused.map(str::to_owned);
            }
        });
        if let Some(note) = &self.customize.note {
            ui.label(note);
        }
        ui.separator();
        let macros = self.session.interface().macros().to_vec();
        if macros.is_empty() {
            ui.weak(tr(lang, "if_no_macros"));
        }
        for m in &macros {
            let id = SLOTS[m.slot];
            ui.horizontal(|ui| {
                let mut name = m.name.clone();
                let edit = egui::TextEdit::singleline(&mut name).desired_width(200.0);
                let resp = ui.add(edit.id_salt(id));
                let label = tr(lang, "if_title");
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
                if resp.changed() {
                    self.session.interface_mut().rename_macro(id, &name);
                }
                let steps = match m.steps() {
                    1 => "if_macro_steps_one",
                    _ => "if_macro_steps",
                };
                ui.weak(tr(lang, steps).replace("{}", &m.steps().to_string()));
                let run = egui::Button::new(tr(lang, "if_run"));
                let resp = ui.add_enabled(self.session.enabled(id), run);
                self.command_menu_on(&resp, id);
                if resp.clicked() {
                    self.run_command(id);
                }
                ui.menu_button(tr(lang, "if_add_to"), |ui| {
                    for bar in self.session.ribbon_entries() {
                        if ui.button(self.session.bar_title(bar.group)).clicked() {
                            self.session.add_to_toolbar(bar.group, id);
                            ui.close();
                        }
                    }
                });
                self.assign_button(ui, id);
                if let Some(keys) = self.session.shortcut_label(id) {
                    ui.weak(keys);
                }
                if ui.button(tr(lang, "if_delete")).clicked() {
                    self.session.interface_mut().delete_macro(id);
                }
            });
        }
    }
}
