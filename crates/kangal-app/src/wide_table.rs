// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of a table in a dialog: the window grows as wide as the table
//! where the screen allows it; where not, the table scrolls sideways and its
//! bar is always to be seen, so that nobody takes a cut table for a whole one.

use eframe::egui::{self, style::ScrollStyle};

/// The width before the table was drawn once.
const FIRST: f32 = 320.0;
/// Beside the rows of a dialog: its margins, the indent of More, a bar.
const AROUND: f32 = 60.0;

/// The width a table may take at the place where `ui` stands in the rows of
/// a dialog, over a view `view` wide.
pub(crate) fn room(ui: &egui::Ui, view: f32) -> f32 {
    let label = ui.available_rect_before_wrap().left() - ui.max_rect().left();
    (view - super::DIALOG_RIGHT_MARGIN - AROUND - label).max(FIRST)
}

/// Draws table `key` in `area` (its height), at most `room` wide.
pub(crate) fn wide_table<R>(
    ui: &mut egui::Ui,
    key: &'static str,
    room: f32,
    area: egui::ScrollArea,
    table: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    // A window starts as wide as any dialog, and a scrolling area takes only
    // the width there is: it is told how wide the table was.
    let id = egui::Id::unique(("wide_table", key));
    let before = ui.data(|d| d.get_temp::<f32>(id));
    let least = before.unwrap_or(FIRST).min(room);
    ui.scope(|ui| {
        ui.spacing_mut().scroll = ScrollStyle::thin();
        let shown = area
            .id_salt(("wide_table", key))
            .max_width(room)
            .min_scrolled_width(least)
            .show(ui, table);
        // Rounded up: no bar for a part of a point.
        let wide = shown.content_size.x.ceil() + 1.0;
        if before != Some(wide) {
            ui.data_mut(|d| d.insert_temp(id, wide));
            ui.ctx().request_repaint();
        }
        shown.inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable as _;
    use egui_kittest::Harness;

    const COLUMNS: usize = 8;
    const CELL: f32 = 90.0;

    /// A dialog with a label and a table of eight columns over a view `view`
    /// wide: the rectangles of its window and of the last heading.
    fn dialog(view: f32) -> (egui::Rect, egui::Rect) {
        let size = egui::vec2(view, 800.0);
        let draw = move |ui: &mut egui::Ui, window: &mut egui::Rect| {
            // The fonts are there from the second frame on.
            crate::fonts::install(ui.ctx());
            if ui.ctx().cumulative_frame_nr() == 0 {
                return;
            }
            let shown = egui::Window::new("Results")
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        egui::Grid::new("rows").num_columns(2).show(ui, |ui| {
                            ui.label("Reactions");
                            let room = room(ui, view);
                            let area = egui::ScrollArea::both().max_height(200.0);
                            wide_table(ui, "test_table", room, area, |ui| {
                                egui::Grid::new("table").min_col_width(CELL).show(ui, |ui| {
                                    for i in 0..COLUMNS {
                                        ui.label(format!("Column {i}"));
                                    }
                                    ui.end_row();
                                });
                            });
                            ui.end_row();
                        });
                    });
                });
            *window = shown.map_or(egui::Rect::NOTHING, |s| s.response.rect);
        };
        let builder = Harness::builder().with_size(size);
        let mut h = builder.build_ui_state(draw, egui::Rect::NOTHING);
        h.run_steps(10);
        let last = h.get_by_label(&format!("Column {}", COLUMNS - 1)).rect();
        (*h.state(), last)
    }

    #[test]
    fn a_window_is_as_wide_as_its_table_where_the_screen_allows() {
        let (window, last) = dialog(1280.0);
        assert!(window.width() > COLUMNS as f32 * CELL, "{window:?}");
        assert!(last.right() <= window.right(), "{last:?} in {window:?}");
    }

    #[test]
    fn a_table_too_wide_for_the_screen_goes_on_under_a_bar_that_is_seen() {
        let (window, last) = dialog(800.0);
        assert!(window.width() < 800.0, "{window:?}");
        assert!(window.width() > FIRST, "{window:?}");
        assert!(last.right() > window.right(), "{last:?} in {window:?}");
        // The bar takes room of its own and does not wait for the mouse.
        let bar = ScrollStyle::thin();
        assert!(bar.dormant_handle_opacity > 0.0 && bar.allocated_width() > 0.0);
    }
}
