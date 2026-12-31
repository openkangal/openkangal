// SPDX-License-Identifier: AGPL-3.0-or-later
//! The check boxes of a tool's settings window: a row with a check box only
//! runs over both columns of the grid, so a long name does not push the value
//! column to the right.

use eframe::egui::{self, Align, Layout, Rect, Response, Sense, TextStyle, UiBuilder};
use kangal_core::command::{Field, FieldValue};
use kangal_core::i18n::{tr, Lang};

/// The width of a check box with this name.
fn width(ui: &egui::Ui, name: &str) -> f32 {
    let font = TextStyle::Button.resolve(ui.style());
    let text = ui.fonts_mut(|f| f.layout_no_wrap(name.to_owned(), font, egui::Color32::WHITE));
    let spacing = ui.spacing();
    // A pixel more: a name laid out in its exact width may wrap.
    (spacing.icon_width + spacing.icon_spacing + text.size().x + 1.0).ceil()
}

/// Makes the window wide enough for the check boxes among `fields`, whose
/// rows ask for no width of the grid.
pub(super) fn room(ui: &mut egui::Ui, lang: Lang, fields: &[Field]) {
    let checks = fields
        .iter()
        .filter(|f| matches!(f.value, FieldValue::Bool(_)));
    let widest = checks
        .map(|f| width(ui, tr(lang, f.key)))
        .fold(0.0, f32::max);
    if widest > 0.0 {
        ui.set_min_width(widest);
    }
}

/// The check box of row `key` over both columns of the grid `ui` draws.
pub(super) fn spanning(ui: &mut egui::Ui, key: &str, on: &mut bool, name: &str) -> Response {
    let height = ui.spacing().interact_size.y;
    let (cell, _) = ui.allocate_exact_size(egui::vec2(0.0, height), Sense::hover());
    let room = Rect::from_min_size(cell.min, egui::vec2(width(ui, name), height));
    let mut over = ui.new_child(
        UiBuilder::new()
            .id_salt(("settings_check", key))
            .max_rect(room)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp = over.checkbox(on, name);
    ui.label("");
    resp
}
