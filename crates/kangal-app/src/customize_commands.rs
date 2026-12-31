// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page Commands of the Customize window: the command list
//! (docs/design/interface-customize.md, "Command list"). The rows are
//! `Session::command_list`; this file draws them and reports clicks.

use super::{command_menu, App};
use eframe::egui::{self, RichText};
use kangal_core::command_list::CommandRow;
use kangal_core::i18n::tr;

const NAME_WIDTH: f32 = 200.0;
const PLACE_WIDTH: f32 = 220.0;
const KEYS_WIDTH: f32 = 90.0;

/// What the user did in a row.
enum Did {
    Run(&'static str),
    Favourite(&'static str, bool),
    Add(&'static str, &'static str),
    Assign(&'static str),
    Menu(&'static str, egui::Pos2),
}

/// A cell of a fixed width, its text cut where the cell ends.
fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> egui::Response) {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_width(width);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        add(ui)
    });
}

impl App {
    pub(super) fn commands_page(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let c = &mut self.customize;
        ui.horizontal(|ui| {
            let hint = tr(lang, "if_search");
            let edit = egui::TextEdit::singleline(&mut c.filter.text)
                .hint_text(hint)
                .desired_width(200.0);
            let resp = ui.add(edit);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
            ui.checkbox(&mut c.this_workbench, tr(lang, "if_this_workbench"));
            let without = &mut c.filter.without_button;
            ui.checkbox(without, tr(lang, "if_without_button"));
            ui.checkbox(&mut c.filter.favourites, tr(lang, "if_only_favourites"));
        });
        c.filter.workbench = c.this_workbench.then_some(self.session.cx.workbench);
        let rows = self.session.command_list(&self.customize.filter);
        let recent = self.session.recent_commands();
        let mut did = None;
        if !recent.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr(lang, "if_recent")).weak());
                for r in recent.iter().take(6) {
                    let button = egui::Button::new(&r.name).small();
                    if ui.add_enabled(r.enabled, button).clicked() {
                        did = Some(Did::Run(r.id));
                    }
                }
            });
        }
        let count = match rows.len() {
            1 => "if_count_one",
            _ => "if_count",
        };
        ui.label(tr(lang, count).replace("{}", &rows.len().to_string()));
        ui.separator();
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show_rows(ui, height, rows.len(), |ui, range| {
                for row in &rows[range] {
                    ui.horizontal(|ui| self.command_line(ui, row, &mut did));
                }
            });
        match did {
            Some(Did::Run(id)) => self.run_command(id),
            Some(Did::Favourite(id, on)) => {
                self.session.set_favourite(id, on);
            }
            Some(Did::Add(bar, id)) => {
                self.session.add_to_toolbar(bar, id);
            }
            Some(Did::Assign(id)) => self.session.assign_shortcut(id),
            Some(Did::Menu(id, at)) => self.open_command_menu(id, at),
            None => {}
        }
    }

    fn command_line(&self, ui: &mut egui::Ui, row: &CommandRow, did: &mut Option<Did>) {
        let lang = self.session.lang;
        // The favourite box, then the name: a click on it runs the command.
        let mut favourite = row.favourite;
        let label = tr(lang, "if_favourite").replace("{}", &row.name);
        let resp = ui.add(egui::Checkbox::without_text(&mut favourite));
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, favourite, &label)
        });
        if resp.on_hover_text(&label).changed() {
            *did = Some(Did::Favourite(row.id, favourite));
        }
        cell(ui, NAME_WIDTH, |ui| {
            let button = egui::Button::new(&row.name).frame_when_inactive(false);
            let resp = ui.add_enabled(row.enabled, button);
            if resp.clicked() {
                *did = Some(Did::Run(row.id));
            }
            if let Some(at) = command_menu::asked(&resp) {
                *did = Some(Did::Menu(row.id, at));
            }
            let why = row.reason.as_deref().unwrap_or_default();
            resp.on_disabled_hover_text(why)
        });
        cell(ui, PLACE_WIDTH, |ui| ui.weak(&row.location));
        // A click on the keys gives others.
        cell(ui, KEYS_WIDTH, |ui| {
            let keys = row.shortcut.as_deref().unwrap_or("...");
            let resp = ui.add(egui::Button::new(keys).frame_when_inactive(false));
            if resp.clicked() {
                *did = Some(Did::Assign(row.id));
            }
            resp.on_hover_text(tr(lang, "sc_assign_to"))
        });
        ui.menu_button(tr(lang, "if_add_to"), |ui| {
            for bar in self.session.ribbon_entries() {
                if ui.button(self.session.bar_title(bar.group)).clicked() {
                    *did = Some(Did::Add(bar.group, row.id));
                    ui.close();
                }
            }
        });
        if row.button {
            ui.weak(tr(lang, "if_has_button"));
        }
    }
}
