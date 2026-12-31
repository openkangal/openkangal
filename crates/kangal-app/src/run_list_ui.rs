// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window carries the run list on at the end of a frame and says in the
//! status bar what is computed beside the work (docs/design/run-list.md). The
//! list itself is a dialog like any other.

use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use std::time::Duration;

/// How often the list is looked at while nothing else happens.
const FOLLOW: Duration = Duration::from_millis(250);

impl App {
    /// The end of a frame: what is over comes in, what is next begins. While
    /// the workspace is away for a long operation the list waits.
    pub(super) fn follow_run_list(&mut self, ctx: &egui::Context) {
        if self.jobs.busy() || !self.session.runs_go() {
            return;
        }
        self.session.follow_runs();
        ctx.request_repaint_after(FOLLOW);
    }

    /// In the status bar: how many are computed, and which one now.
    pub(super) fn runs_note(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let Some(text) = self.session.cx.runs.status(lang) else {
            return;
        };
        ui.separator();
        ui.spinner();
        ui.label(text).on_hover_text(tr(lang, "runs_note_hover"));
    }
}
