// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Artisan workbench shows before a graph is open: the graphs of
//! the part and a new one.

use super::*;

impl ArtisanCanvas {
    pub(super) fn start_page(&mut self, ui: &mut egui::Ui, session: &mut Session) {
        let lang = session.lang;
        self.hovered = false;
        ui.horizontal(|ui| {
            ui.heading(tr(lang, "aw_title"));
            self.fill_buttons(ui, lang, true);
        });
        ui.separator();
        ui.weak(tr(lang, "aw_hint"));
        ui.add_space(8.0);
        if ui.button(tr(lang, "aw_new")).clicked() {
            session.run("artisan_create");
        }
        ui.add_space(12.0);
        ui.strong(tr(lang, "aw_examples"));
        for e in kangal_core::artisan_examples::EXAMPLES {
            if ui.button(e.title).on_hover_text(e.summary).clicked() {
                if let Err(why) = session.open_artisan_example(e.key) {
                    session.status_text = Some(why);
                }
            }
        }
        let graphs = session.graphs();
        if !graphs.is_empty() {
            ui.add_space(12.0);
            ui.strong(tr(lang, "aw_graphs"));
            for (id, name) in graphs {
                if ui.button(name).clicked() {
                    session.open_graph(id);
                }
            }
        }
    }
}
