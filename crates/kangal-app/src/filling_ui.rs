// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files open at once with what was kept of them; the window shows the rest
//! as it is computed beside it, says where that stands in the status bar and
//! can stop it (docs/design/kept-geometry.md, "Opening shows what there is").

use super::long_ops::Kind;
use super::App;
use eframe::egui;
use kangal_core::command::ViewRequest;
use kangal_core::i18n::tr;
use kangal_core::progress_words;
use std::sync::Arc;
use std::time::Duration;

/// How often the status bar follows the computing.
const FOLLOW: Duration = Duration::from_millis(250);

impl App {
    /// Documents opened from now on do not hold the window until they are
    /// computed.
    #[cfg_attr(any(target_arch = "wasm32", test), allow(dead_code))]
    pub(super) fn compute_beside(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let wake = move || ctx.request_repaint_of(egui::ViewportId::ROOT);
        self.session.set_computes_beside(Some(Arc::new(wake)));
    }

    /// The end of a frame: what is done is shown, as a long operation of its
    /// own; what an opened document lacks is begun.
    pub(super) fn follow_filling(&mut self, ctx: &egui::Context) {
        if self.jobs.busy() {
            return;
        }
        if self.session.filled() {
            // The view goes on showing all of it until somebody turns it.
            let fits = self.jobs.view_follows;
            self.long(Kind::Fill, move |ws| {
                ws.take_filled();
                if fits {
                    ws.cx.request_view(ViewRequest::FitAll);
                }
            });
        } else {
            self.session.start_filling();
        }
        if self.session.fills() {
            ctx.request_repaint_after(FOLLOW);
        }
    }

    /// In the status bar: which document is computed, and Cancel.
    pub(super) fn filling_note(&mut self, ui: &mut egui::Ui) {
        if !self.session.fills() {
            return;
        }
        let lang = self.session.lang;
        ui.separator();
        ui.spinner();
        let text = match self.session.filling_status() {
            Some((status, done, all)) => tr(lang, "filling_note")
                .replace("{document}", &status.document)
                .replace("{feature}", &status.feature)
                .replace("{place}", &progress_words::place(lang, &status))
                .replace(
                    "{documents}",
                    &if all > 1 {
                        tr(lang, "filling_documents")
                            .replace("{done}", &done.to_string())
                            .replace("{all}", &all.to_string())
                    } else {
                        String::new()
                    },
                ),
            None => tr(lang, "filling_starts").to_owned(),
        };
        ui.label(text).on_hover_text(tr(lang, "filling_hover"));
        if ui.small_button(tr(lang, "cancel")).clicked() {
            self.session.stop_filling();
        }
    }

    /// In the status bar: the components of the product whose documents were
    /// not found.
    pub(super) fn not_loaded_note(&mut self, ui: &mut egui::Ui) {
        let Some(text) = self.session.not_loaded_text() else {
            return;
        };
        ui.separator();
        ui.colored_label(ui.visuals().warn_fg_color, text)
            .on_hover_text(tr(self.session.lang, "asm_not_loaded_hover"));
        if self.session.enabled("asm_take_found")
            && ui
                .small_button(tr(self.session.lang, "asm_take_found_short"))
                .clicked()
        {
            self.session.run("asm_take_found");
        }
    }
}
