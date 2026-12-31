// SPDX-License-Identifier: AGPL-3.0-or-later
//! The menu bar and the entries of its menus.

use super::*;

impl App {
    /// The commands of a toolbar as text menu entries.
    /// A mode family is one entry (its name; it starts the current mode, as
    /// its ribbon button does); any other family lists its commands.
    fn menu_entries(&mut self, ui: &mut egui::Ui, toolbar: &Toolbar) {
        for item in toolbar.items() {
            match item {
                Item::Family(f) if mode_families().contains(&f.name) => {
                    self.mode_family_entry(ui, f);
                }
                item => {
                    for id in item.commands() {
                        self.command(ui, id);
                    }
                }
            }
        }
    }

    /// The text entry of a mode family: the family's name, running its
    /// current mode.
    pub(crate) fn mode_family_entry(
        &mut self,
        ui: &mut egui::Ui,
        family: &'static Family,
    ) -> egui::Response {
        let lang = self.session.lang;
        let id = self.session.ribbon.current(family);
        let active = self
            .session
            .active_id()
            .is_some_and(|a| family.commands.contains(&a));
        let button = egui::Button::new(tr(lang, family.name)).selected(active);
        let resp = ui.add_enabled(self.session.enabled(id), button);
        let resp = self.tool_tip(resp, id);
        self.invoke(&resp, id);
        resp
    }

    /// A sub-menu for each of `groups`, with its commands.
    fn group_menus(&mut self, ui: &mut egui::Ui, groups: &[Toolbar]) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for group in groups {
                ui.menu_button(self.session.bar_title(group.name), |ui| {
                    self.menu_entries(ui, group)
                });
            }
        });
    }

    /// A sub-menu named `name` with the commands `ids`.
    pub(super) fn commands_menu(
        &mut self,
        ui: &mut egui::Ui,
        name: &'static str,
        ids: &[&'static str],
    ) {
        ui.menu_button(tr(self.session.lang, name), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for id in ids {
                    self.command(ui, id);
                }
            });
        });
    }

    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr(lang, "menu_start"), |ui| self.start_menu(ui));
            ui.menu_button(tr(lang, "menu_file"), |ui| {
                for id in file_commands() {
                    // The drawing exports only while a drawing is active.
                    if self.session.menu_shown(id) {
                        self.command(ui, id);
                    }
                }
            });
            ui.menu_button(tr(lang, "menu_edit"), |ui| {
                for id in edit_commands() {
                    self.command(ui, id);
                }
                ui.separator();
                self.commands_menu(ui, "menu_select", select_menu_commands());
            });
            ui.menu_button(tr(lang, "menu_view"), |ui| {
                self.menu_entries(ui, &navigation()[0]);
                ui.separator();
                for id in view_menu_commands() {
                    self.command(ui, id);
                }
                // Few enough rows that the last one is in sight.
                self.commands_menu(ui, "menu_tree", tree_menu_commands());
                self.commands_menu(ui, "menu_visibility", visibility_menu_commands());
                ui.menu_button(tr(lang, navigation()[1].name), |ui| {
                    self.menu_entries(ui, &navigation()[1]);
                });
                ui.menu_button(tr(lang, "menu_camera"), |ui| {
                    for id in camera_commands() {
                        self.command(ui, id);
                    }
                });
                ui.menu_button(tr(lang, "menu_render_style"), |ui| {
                    for id in render_style() {
                        self.command(ui, id);
                    }
                });
                self.commands_menu(ui, "menu_scene", scene_menu_commands());
                self.commands_menu(ui, "menu_theme", theme_menu_commands());
                ui.separator();
                self.toolbars_menu(ui);
            });
            ui.menu_button(tr(lang, "menu_data"), |ui| {
                for id in data_commands() {
                    self.command(ui, id);
                }
            });
            ui.menu_button(tr(lang, "menu_insert"), |ui| {
                let menu = self.session.insert_menu();
                self.group_menus(ui, &menu.here);
                if !menu.further.is_empty() {
                    ui.separator();
                }
                for (title, groups) in &menu.further {
                    ui.menu_button(tr(lang, title), |ui| self.group_menus(ui, groups));
                }
            });
            self.tools_menu(ui);
            self.window_menu(ui);
            // English only for now: no language choice in the window
            // (Session::lang and the MCP set_language stay for later).
            // Help as "?": a word would push quick access out of a narrow
            // window.
            ui.menu_button(tr(lang, "menu_help_mark"), |ui| {
                if ui.button(tr(lang, "tool_library_f2")).clicked() {
                    self.library.show(None);
                }
                for id in help_menu_commands() {
                    if self.command(ui, id).clicked() {
                        ui.close();
                    }
                }
                if self.site_menu(ui) {
                    ui.close();
                }
            })
            .response
            .on_hover_text(tr(lang, "menu_help"));
            // Quick access: files and undo, always at hand.
            ui.separator();
            ui.spacing_mut().item_spacing.x = 2.0;
            // In a narrow window the buttons that do not fit are left out
            // (each is in the File or Edit menu and has a shortcut).
            for id in quick_access().commands {
                if ui.available_width() < QUICK_BUTTON + BELL {
                    break;
                }
                self.tool(ui, id);
            }
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| self.message_bell(ui));
        });
    }
}
