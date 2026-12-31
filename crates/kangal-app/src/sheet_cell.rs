// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table in a dialog (`FieldValue::Table`): headings, rows to choose, cells
//! to type into. Nothing here knows any table.

use super::wide_table::wide_table;
use super::App;
use eframe::egui::{self, RichText};
use kangal_core::command::{Cell, FieldValue, Sheet};

/// The table is at most this high before it scrolls.
const HEIGHT: f32 = 430.0;
const CELL_WIDTH: f32 = 92.0;
/// Text to read is cut at this width; the mouse over it shows all.
const TEXT_WIDTH: f32 = 150.0;

type Changes = Vec<(&'static str, FieldValue)>;

impl App {
    /// The table of row `key`, at most `room` wide. Text typed into a
    /// cell goes to the session at once; the row chosen goes to `changes`.
    pub(super) fn sheet_cell(
        &mut self,
        ui: &mut egui::Ui,
        key: &'static str,
        rows: usize,
        selected: Option<usize>,
        room: f32,
        changes: &mut Changes,
    ) {
        let sheet = self.session.sheet(key);
        let mut typed = None;
        let area = egui::ScrollArea::both().max_height(HEIGHT);
        wide_table(ui, key, room, area, |ui| {
            egui::Grid::new(("sheet_grid", key))
                .striped(true)
                .show(ui, |ui| {
                    for title in &sheet.columns {
                        ui.label(RichText::new(self.session.said(title)).small().weak());
                    }
                    ui.end_row();
                    let shown = |at: &usize| !sheet.rows[*at].hidden;
                    for at in (0..sheet.rows.len()).filter(shown) {
                        if self.sheet_row(ui, key, &sheet, at, selected, &mut typed) {
                            let selected = Some(at);
                            changes.push((key, FieldValue::Table { rows, selected }));
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some((row, column, text)) = typed {
            self.session
                .set_field_text(&format!("{key}[#{row},#{column}]"), &text);
        }
    }

    /// One row; true when it was clicked.
    fn sheet_row(
        &self,
        ui: &mut egui::Ui,
        key: &'static str,
        sheet: &Sheet,
        at: usize,
        selected: Option<usize>,
        typed: &mut Option<(usize, usize, String)>,
    ) -> bool {
        let row = &sheet.rows[at];
        if row.heading {
            let name = row.cells.first().map_or("", |c| c.text.as_str());
            let Some(open) = row.open else {
                ui.label(RichText::new(name).strong());
                return false;
            };
            return ui
                .horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                    let color = ui.visuals().text_color();
                    super::arrow::paint(ui.painter(), rect.center(), !open, color);
                    let text = egui::Button::new(RichText::new(name).strong());
                    ui.add(text.frame(false)).clicked()
                })
                .inner;
        }
        let mut clicked = false;
        for (column, cell) in row.cells.iter().enumerate() {
            let text = self.session.cell_text(key, (at, column), cell);
            if !cell.edit {
                clicked |= ui
                    .scope(|ui| {
                        ui.set_max_width(TEXT_WIDTH);
                        let chosen = column == 0 && selected == Some(at);
                        let button = egui::Button::selectable(chosen, text.as_str());
                        let resp = ui.add(button.truncate());
                        if resp.intrinsic_size().is_some_and(|s| s.x > TEXT_WIDTH) {
                            resp.clone().on_hover_text(text.as_str());
                        }
                        resp.clicked()
                    })
                    .inner;
                continue;
            }
            let id = egui::Id::unique(("sheet", key, at, column));
            let text = match cell.options.is_empty() {
                true => typed_cell(ui, id, &text),
                false => chosen_cell(ui, id, cell),
            };
            if let Some(text) = text {
                *typed = Some((at, column, text));
            }
        }
        clicked
    }
}

/// A cell to type into, showing `shown`: its text once the box is left, when
/// it changed.
fn typed_cell(ui: &mut egui::Ui, id: egui::Id, shown: &str) -> Option<String> {
    let mut text: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| shown.to_owned());
    let edit = egui::TextEdit::singleline(&mut text)
        .id(id.with("box"))
        .desired_width(CELL_WIDTH);
    let resp = ui.add(edit);
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    ui.data_mut(|d| d.remove_temp::<String>(id));
    (resp.lost_focus() && text != shown).then_some(text)
}

/// A cell with few possible texts: the one chosen, when it is another.
fn chosen_cell(ui: &mut egui::Ui, id: egui::Id, cell: &Cell) -> Option<String> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(cell.text.as_str())
        .width(CELL_WIDTH)
        .show_ui(ui, |ui| {
            for option in &cell.options {
                if ui.selectable_label(*option == cell.text, option).clicked() {
                    chosen = Some(option.clone());
                }
            }
        });
    chosen.filter(|c| *c != cell.text)
}
