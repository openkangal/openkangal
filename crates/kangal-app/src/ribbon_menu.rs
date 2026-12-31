// SPDX-License-Identifier: AGPL-3.0-or-later
//! The menu of a ribbon group: every command by name with a box beside it
//! that shows it as a large or small button in the ribbon or only in the
//! menu (a click steps large -> small -> menu,
//! ADR-0006), and "Reset to default". The choice is `Session::ribbon`
//! (`kangal_core::ribbon`); this file only draws it and reports clicks.

use super::App;
use crate::icons::accent;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::ribbon::Pin;
use kangal_core::workbench::{mode_families, tools_menu_commands, Item, Toolbar};

/// Edge length of a pin box.
const PIN_BOX: f32 = 14.0;

/// The accessible label of the pin box of command `id`.
pub(super) fn pin_label(lang: kangal_core::i18n::Lang, id: &str) -> String {
    format!("{}: {}", tr(lang, "ribbon_pin"), tr(lang, id))
}

impl App {
    /// The `Tools` menu: `Reset ribbon` and the commands with a window of
    /// their own (Options, Customize shortcuts, ...). Showing and hiding
    /// toolbars and families is in one place, View > Toolbars.
    pub(super) fn tools_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(tr(lang, "menu_tools"))
            .config(config)
            .ui(ui, |ui| {
                if ui.button(tr(lang, "ribbon_reset_all")).clicked() {
                    self.session.reset_ribbon();
                }
                for id in tools_menu_commands() {
                    let resp = self.command(ui, id);
                    if resp.clicked() {
                        ui.close();
                    }
                }
            });
    }

    /// The entries of a group's menu: a single command is a row with its pin
    /// box; a family is a row with the box of the family and a sub-menu of
    /// its commands (no box of their own: one preference per item). A click
    /// on a command runs it and closes the menu; a click on a pin box changes
    /// the ribbon and keeps it open. A compact group has no boxes.
    pub(super) fn pin_entries(&mut self, ui: &mut egui::Ui, group: &Toolbar) {
        let lang = self.session.lang;
        if !group.palette.is_empty() {
            for id in group.commands {
                let resp = self.command(ui, id);
                if resp.clicked() || resp.double_clicked() {
                    ui.close();
                }
            }
            return;
        }
        for item in group.items() {
            ui.horizontal(|ui| {
                let key = item.key();
                let pin = self.session.ribbon.pin_of(group, key);
                if self.pin_box(ui, key, pin).clicked() {
                    // Large -> small -> menu; a full group refuses and says
                    // so in the status bar.
                    self.session.step_ribbon_pin(group, key);
                }
                match item {
                    Item::Single(id) => {
                        let resp = self.command(ui, id);
                        if resp.clicked() || resp.double_clicked() {
                            ui.close();
                        }
                    }
                    // A mode family is one tool: one entry, no sub-menu.
                    Item::Family(f) if mode_families().contains(&f.name) => {
                        let resp = self.mode_family_entry(ui, f);
                        if resp.clicked() || resp.double_clicked() {
                            ui.close();
                        }
                    }
                    Item::Family(f) => {
                        ui.menu_button(tr(lang, f.name), |ui| {
                            for id in f.commands {
                                let resp = self.command(ui, id);
                                if resp.clicked() || resp.double_clicked() {
                                    ui.close_kind(egui::UiKind::Menu);
                                }
                            }
                        });
                    }
                }
            });
        }
        ui.separator();
        let reset = egui::Button::new(tr(lang, "ribbon_reset"));
        if ui
            .add_enabled(!self.session.ribbon.is_default(group), reset)
            .clicked()
        {
            self.session.reset_ribbon_group(group);
        }
        if ui.button(tr(lang, "customize")).clicked() {
            self.session.run("customize");
            ui.close();
        }
    }

    /// A small three-state box: a tick when `id` is a large button, a small
    /// square when it is a small one, empty when it is only in the menu.
    fn pin_box(&self, ui: &mut egui::Ui, id: &str, pin: Pin) -> egui::Response {
        let lang = self.session.lang;
        let label = pin_label(lang, self.session.command_name(id));
        let state = tr(lang, pin_state_key(pin));
        let size = egui::vec2(PIN_BOX + 4.0, PIN_BOX + 4.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        resp.widget_info(|| {
            let mut info =
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, pin != Pin::Menu, &label);
            info.current_text_value = Some(state.to_owned());
            info
        });
        let visuals = ui.style().interact(&resp);
        let square = egui::Rect::from_center_size(rect.center(), egui::vec2(PIN_BOX, PIN_BOX));
        ui.painter().rect_filled(square, 3.0, visuals.bg_fill);
        ui.painter()
            .rect_stroke(square, 3.0, visuals.bg_stroke, egui::StrokeKind::Inside);
        if pin == Pin::Small {
            let dot = egui::Rect::from_center_size(square.center(), egui::vec2(6.0, 6.0));
            ui.painter()
                .rect_filled(dot, 1.0, accent(ui.visuals().dark_mode));
        }
        if pin == Pin::Large {
            let c = square.center();
            let stroke = egui::Stroke::new(2.0, accent(ui.visuals().dark_mode));
            ui.painter().line_segment(
                [c + egui::vec2(-4.0, 0.0), c + egui::vec2(-1.0, 3.5)],
                stroke,
            );
            ui.painter().line_segment(
                [c + egui::vec2(-1.0, 3.5), c + egui::vec2(4.5, -3.5)],
                stroke,
            );
        }
        resp.on_hover_text(format!(
            "{}: {}\n{}",
            tr(lang, "ribbon_pin"),
            state,
            tr(lang, "ribbon_pin_tip")
        ))
    }
}

/// The text key naming where an item is shown.
pub(super) fn pin_state_key(pin: Pin) -> &'static str {
    match pin {
        Pin::Large => "ribbon_size_large",
        Pin::Small => "ribbon_size_small",
        Pin::Menu => "ribbon_size_menu",
    }
}
