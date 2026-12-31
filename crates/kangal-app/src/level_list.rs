// SPDX-License-Identifier: AGPL-3.0-or-later
//! A list of a dialog whose rows stand in a tree (`Session::list_levels`),
//! as high as there is room for.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::command::{FieldValue, Level};

const INDENT: f32 = 14.0;
/// Kept below the list for the rows after it.
const BELOW: f32 = 130.0;
const LEAST: f32 = 120.0;

impl App {
    /// The rows of list `key`; the one clicked goes to `changes`.
    pub(super) fn level_list(
        &self,
        ui: &mut egui::Ui,
        key: &'static str,
        selected: Option<usize>,
        height: f32,
        changes: &mut Vec<(&'static str, FieldValue)>,
    ) {
        let rows = self.session.list_rows(key);
        let levels = self.session.list_levels(key);
        egui::ScrollArea::vertical()
            .id_salt(key)
            .max_height((height - BELOW).max(LEAST))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, row) in rows.iter().enumerate() {
                    let level = levels.get(i).copied().unwrap_or_default();
                    let text = self.session.list_row_text(row);
                    if level_row(ui, level, &text, selected == Some(i)) {
                        let (rows, selected) = (rows.len(), Some(i));
                        changes.push((key, FieldValue::List { rows, selected }));
                    }
                }
            });
    }
}

/// One row; true when it was clicked.
fn level_row(ui: &mut egui::Ui, level: Level, text: &str, selected: bool) -> bool {
    ui.horizontal(|ui| {
        ui.add_space(INDENT * level.depth as f32);
        let mut text = RichText::new(text);
        if let Some(open) = level.open {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
            let color = ui.visuals().text_color();
            super::arrow::paint(ui.painter(), rect.center(), !open, color);
            text = text.strong();
        }
        ui.selectable_label(selected, text).clicked()
    })
    .inner
}
