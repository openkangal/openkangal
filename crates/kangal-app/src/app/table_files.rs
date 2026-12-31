// SPDX-License-Identifier: AGPL-3.0-or-later
//! The files tables and curves of a document follow (docs/design/
//! linked-files.md): read when the user asks for them, and from then on when
//! they come back to the window, where they may have changed them in another
//! program. A document that is only opened or shown reads none.

use super::App;
use eframe::egui;

impl App {
    pub(super) fn follow_table_files(&mut self, ctx: &egui::Context) {
        let back = |e: &egui::Event| matches!(e, egui::Event::WindowFocused(true));
        let again = ctx.input(|i| i.events.iter().any(back));
        for file in self.session.linked_files_to_read(again) {
            let bytes = self.files.read_beside(&file);
            self.session.linked_file(&file, bytes.as_deref());
        }
    }
}
