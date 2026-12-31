// SPDX-License-Identifier: AGPL-3.0-or-later
//! A dialog of three columns side by side (`Session::dialog_columns`: the
//! material window). Nothing here knows any row.

use super::App;
use eframe::egui;
use kangal_core::command::{DialogColumns, Field, FieldValue};
use kangal_core::i18n::tr;

const LEFT: f32 = 220.0;
const MIDDLE: f32 = 650.0;
const RIGHT: f32 = 290.0;
/// The width of a line between two columns.
const SEPARATOR: f32 = 6.0;

type Changes = Vec<(&'static str, FieldValue)>;

/// The rows of each column.
fn split<'a>(fields: &'a [Field], columns: &DialogColumns) -> [&'a [Field]; 3] {
    let at = |key: &str| fields.iter().position(|f| f.key == key);
    let middle = at(columns.middle).unwrap_or(fields.len());
    let right = at(columns.right).unwrap_or(fields.len()).max(middle);
    [&fields[..middle], &fields[middle..right], &fields[right..]]
}

impl App {
    /// The rows of a dialog in columns, `height` high at most; in a narrow
    /// window the columns scroll sideways.
    pub(super) fn column_rows(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        fields: &[Field],
        columns: &DialogColumns,
        height: f32,
        changes: &mut Changes,
    ) {
        let parts = split(fields, columns);
        let widths = [LEFT, MIDDLE, RIGHT];
        let room = (self.viewport.rect().width() - 40.0).max(LEFT);
        // The window starts as wide as any dialog: it is told what it needs.
        let between = 2.0 * (SEPARATOR + 2.0 * ui.spacing().item_spacing.x);
        ui.set_min_width((widths.iter().sum::<f32>() + between).min(room));
        egui::ScrollArea::horizontal()
            .id_salt("dialog_columns")
            .max_width(room)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    for (i, (rows, width)) in parts.into_iter().zip(widths).enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        egui::ScrollArea::vertical()
                            .id_salt(("dialog_column", i))
                            .max_height(height)
                            .max_width(width)
                            .show(ui, |ui| {
                                ui.set_width(width);
                                let salt = format!("{salt}_{i}");
                                // Below each other, though the columns are not.
                                ui.vertical(|ui| {
                                    let rows = match rows.split_first() {
                                        Some((first, rest))
                                            if i == 1 && self.tabs(ui, first, changes) =>
                                        {
                                            rest
                                        }
                                        _ => rows,
                                    };
                                    self.column(ui, &salt, rows, height, changes);
                                });
                            });
                    }
                });
            });
    }

    /// The choice a middle column starts with, as tabs; false: another row.
    fn tabs(&self, ui: &mut egui::Ui, row: &Field, changes: &mut Changes) -> bool {
        let FieldValue::Choice { options, selected } = row.value else {
            return false;
        };
        let lang = self.session.lang;
        ui.horizontal_wrapped(|ui| {
            for (i, page) in options.iter().enumerate() {
                if ui.selectable_label(i == selected, tr(lang, page)).clicked() {
                    let selected = i;
                    changes.push((row.key, FieldValue::Choice { options, selected }));
                }
            }
        });
        ui.separator();
        true
    }

    /// The rows of one column: tables, charts and lists over its whole width,
    /// the others as label and value.
    fn column(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        rows: &[Field],
        height: f32,
        changes: &mut Changes,
    ) {
        for (i, part) in rows.chunk_by(|a, b| !is_wide(a) && !is_wide(b)).enumerate() {
            match part[0].value {
                FieldValue::Table { rows, selected } => {
                    let room = ui.available_width();
                    self.sheet_cell(ui, part[0].key, rows, selected, room, changes);
                }
                FieldValue::Chart => self.chart_row(ui, part[0].key),
                FieldValue::List { selected, .. } => {
                    self.level_list(ui, part[0].key, selected, height, changes);
                }
                _ => self.field_grid(ui, &format!("{salt}_{i}"), part, changes, None),
            }
        }
    }
}

fn is_wide(field: &Field) -> bool {
    matches!(
        field.value,
        FieldValue::Table { .. } | FieldValue::Chart | FieldValue::List { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_starts_at_its_row() {
        let row = |key| Field {
            key,
            value: FieldValue::Heading,
        };
        let fields = ["a", "b", "c", "d"].map(row);
        let columns = |middle, right| DialogColumns { middle, right };
        let lengths = |c| split(&fields, &c).map(<[Field]>::len);
        assert_eq!(lengths(columns("b", "d")), [1, 2, 1]);
        assert_eq!(lengths(columns("b", "missing")), [1, 3, 0]);
        assert_eq!(lengths(columns("missing", "a")), [4, 0, 0]);
    }
}
