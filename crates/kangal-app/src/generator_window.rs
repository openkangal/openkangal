// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small window of a generator at work: what it says, and Stop
//! (docs/design/generators.md). The rest of the program stays usable.

use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_macro::Waits;

impl App {
    pub(super) fn generator_window(&mut self, ctx: &egui::Context) {
        let Some((name, waits)) = self.macros.waits() else {
            return;
        };
        let lang = self.session.lang;
        let mut stop = false;
        egui::Window::new(tr(lang, "gen_running"))
            .id(egui::Id::unique("generator_window"))
            .collapsible(false)
            .resizable(false)
            .default_pos(self.viewport.rect().left_bottom() + egui::vec2(20.0, -110.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(name);
                });
                match &waits {
                    Waits::Works(says) if says.is_empty() => {}
                    Waits::Works(says) => {
                        ui.label(says);
                    }
                    Waits::Place => {
                        ui.label(tr(lang, "gen_waits"));
                    }
                }
                stop = ui.button(tr(lang, "gen_stop")).clicked();
            });
        if stop {
            self.stop_generator();
        }
    }
}
