// SPDX-License-Identifier: AGPL-3.0-or-later
//! The row above the Artisan canvas: the graph's name, how the canvas and
//! the 3D view share the window, and the buttons for the whole graph.

use super::panel::{fill_keys, Fill};
use super::*;

/// What the row was asked for in this frame.
#[derive(Default)]
pub(super) struct Asked {
    pub close: bool,
    pub profile: bool,
}

impl ArtisanCanvas {
    /// The three ways to share the window, side by side or one under the
    /// other (the folded canvas).
    pub(super) fn fill_buttons(&mut self, ui: &mut egui::Ui, lang: Lang, row: bool) {
        let mut buttons = |ui: &mut egui::Ui| {
            for fill in Fill::ALL {
                let (name, tip) = fill_keys(fill);
                if ui
                    .selectable_label(self.fill == fill, tr(lang, name))
                    .on_hover_text(tr(lang, tip))
                    .clicked()
                {
                    self.fill = fill;
                }
            }
        };
        if row {
            ui.horizontal(buttons);
        } else {
            buttons(ui);
        }
    }

    pub(super) fn header(&mut self, ui: &mut egui::Ui, session: &Session, home: Home) -> Asked {
        let lang = session.lang;
        let name = home.name(session);
        let mut asked = Asked::default();
        ui.horizontal(|ui| {
            let title = match home {
                Home::Part(_) => "ac_title",
                Home::Design(_) => "graph_title",
                Home::Diagram(_) => "blocks_title",
            };
            ui.strong(tr(lang, title).replacen("{}", name, 1));
            if !home.is_design() {
                self.fill_buttons(ui, lang, true);
            }
            self.rounds(ui, lang);
            if let Some(shown) = home.shown(session).filter(|_| !home.is_design()) {
                self.crumbs(ui, lang, shown.graph);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = |ui: &mut egui::Ui, name: &str, tip: &str| {
                    ui.button(tr(lang, name))
                        .on_hover_text(tr(lang, tip))
                        .clicked()
                };
                if !home.is_design() {
                    asked.close = button(ui, "ac_close", "ac_close_tip");
                    asked.profile = button(ui, "ac_profile", "ac_profile_tip");
                } else if matches!(home, Home::Diagram(_)) {
                    asked.close = button(ui, "ac_close", "blocks_close_tip");
                }
                if button(ui, "ac_fit", "ac_fit_tip") {
                    self.ask_fit();
                }
                let library = ui.selectable_label(self.drawer.open, tr(lang, "al_title"));
                if library.on_hover_text(tr(lang, "al_title_tip")).clicked() {
                    self.drawer.open = !self.drawer.open;
                }
                if !home.is_design() && button(ui, "ac_from_selection", "ac_from_selection_tip") {
                    self.dropped = Some((None, self.cam.to_graph(self.rect.center())));
                }
                if let Some(total) = self.profile.as_ref().and_then(|p| p.total_millis()) {
                    let total = format!("{total:.2}");
                    ui.weak(tr(lang, "ac_profile_total").replacen("{}", &total, 1));
                }
            });
        });
        asked
    }

    /// Where the rounds of a design graph stopped and why, and the design
    /// whose values the blocks show.
    fn rounds(&self, ui: &mut egui::Ui, lang: Lang) {
        let report = self.report.as_ref().and_then(|c| c.report.rounds.as_ref());
        let Some(r) = report else {
            return;
        };
        let dark = ui.visuals().dark_mode;
        let colour = match r.holds {
            Some(true) => crate::tree_icons::good_text(dark),
            Some(false) => crate::tree_icons::warned_text(dark),
            None => ui.visuals().text_color(),
        };
        ui.colored_label(colour, &r.ended);
        let key = match r.best {
            Some(true) => "graph_showing_best",
            Some(false) => "graph_showing_nearest",
            None => "graph_showing",
        };
        let shown = tr(lang, key).replacen("{}", &r.shown.to_string(), 1);
        ui.weak(shown.replacen("{}", &r.count.to_string(), 1));
    }
}
