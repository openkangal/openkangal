// SPDX-License-Identifier: AGPL-3.0-or-later
//! The menu a right click opens on a command wherever it stands: a ribbon
//! button, an entry of a menu, the tool library, the tool search, the command
//! list. It gives the command a shortcut (docs/design/shortcuts.md), makes it a
//! favourite and leads to Customize. It is drawn by the window itself and not by
//! the widget clicked: a menu or a list the command stood in closes under it.

use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::shortcuts::takes_shortcut;

/// The command clicked and where; opened with the next drawing.
#[derive(Default)]
pub(super) struct CommandMenu {
    on: Option<(String, egui::Pos2)>,
    opens: bool,
}

/// Where the pointer is when it right-clicked `resp`, greyed out or not: a
/// command that cannot start now can have a shortcut all the same.
pub(super) fn asked(resp: &egui::Response) -> Option<egui::Pos2> {
    let on = resp.contains_pointer() && resp.ctx.input(|i| i.pointer.secondary_clicked());
    on.then(|| resp.ctx.input(|i| i.pointer.interact_pos()))
        .flatten()
}

fn popup_id() -> egui::Id {
    egui::Id::unique("command_menu")
}

impl App {
    /// Opens the menu of command `id` when `resp` was right-clicked.
    pub(super) fn command_menu_on(&mut self, resp: &egui::Response, id: &str) {
        if let Some(at) = asked(resp) {
            self.open_command_menu(id, at);
        }
    }

    pub(super) fn open_command_menu(&mut self, id: &str, at: egui::Pos2) {
        if takes_shortcut(id) {
            self.command_menu = CommandMenu {
                on: Some((id.to_owned(), at)),
                opens: true,
            };
        }
    }

    /// Draws the menu while it is open.
    pub(super) fn show_command_menu(&mut self, ctx: &egui::Context) {
        let Some((id, at)) = self.command_menu.on.clone() else {
            return;
        };
        if std::mem::take(&mut self.command_menu.opens) {
            egui::Popup::open_id(ctx, popup_id());
        }
        let layer = egui::LayerId::new(egui::Order::Foreground, popup_id());
        let shown = egui::Popup::new(popup_id(), ctx.clone(), at, layer)
            .kind(egui::PopupKind::Menu)
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .style(egui::containers::menu::menu_style)
            .show(|ui| self.command_entries(ui, &id));
        if shown.is_none() {
            self.command_menu.on = None;
        }
    }

    fn command_entries(&mut self, ui: &mut egui::Ui, id: &str) {
        let lang = self.session.lang;
        ui.weak(self.session.command_name(id).trim_end_matches("..."));
        ui.separator();
        if ui.button(tr(lang, "sc_assign_to")).clicked() {
            self.session.assign_shortcut(id);
        }
        let has = self.session.shortcut_label(id).is_some();
        if has && ui.button(tr(lang, "sc_remove")).clicked() {
            self.session.remove_shortcut(id);
        }
        ui.separator();
        let favourite = self.session.is_favourite(id);
        let text = match favourite {
            true => "if_favourite_remove",
            false => "if_favourite_add",
        };
        if ui.button(tr(lang, text)).clicked() {
            self.session.set_favourite(id, !favourite);
        }
        if ui.button(tr(lang, "customize")).clicked() {
            self.session.run("customize");
        }
    }

    /// The button that gives command `id` a shortcut, where there is room for one.
    pub(super) fn assign_button(&mut self, ui: &mut egui::Ui, id: &str) {
        if takes_shortcut(id) && ui.button(tr(self.session.lang, "sc_assign_to")).clicked() {
            self.session.assign_shortcut(id);
        }
    }
}
