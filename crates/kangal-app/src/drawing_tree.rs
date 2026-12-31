// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree of a drawing (docs/design/drafting.md): the rows
//! come from the session (`Session::drawing_tree`: Drawing > sheets >
//! views); this file draws them and reports clicks. A click selects the
//! sheet or view, a double-click on a sheet makes it the active one
//! (underlined), and the contextual menu offers the sheet's
//! or the view's commands. A view behind its 3D carries the update mark,
//! one whose 3D was not found the failed mark.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::DrawingRow;
use kangal_core::DrawingRowKind;

impl App {
    /// The tree of the active drawing.
    pub(super) fn drawing_tree(&mut self, ui: &mut egui::Ui) {
        let zoom = self.tree_scale();
        let (text_size, indent) = (14.0 * zoom, 18.0 * zoom);
        let additive = ui.input(crate::viewport::adds_to_selection);
        ui.spacing_mut().item_spacing.y = 2.0 * zoom;
        self.write_on_view(ui);
        let rows = self.session.drawing_tree();
        let found = self.tree_found(rows.iter().map(|r| (r.depth, Some(r.text.as_str()))));
        let first = found.first().map(|i| &rows[i]);
        if self.takes_first_found() {
            if let Some(item) = first.map(|r| r.item) {
                self.session.click(item, false);
            }
        }
        if found.filters() && first.is_none() {
            self.nothing_found(ui, text_size);
        }
        for (_, row) in rows.iter().enumerate().filter(|(i, _)| found.shows(*i)) {
            ui.horizontal(|ui| {
                ui.add_space(indent * row.depth as f32);
                self.drawing_row(ui, row, text_size, additive);
            });
        }
    }

    fn drawing_row(&mut self, ui: &mut egui::Ui, row: &DrawingRow, text_size: f32, additive: bool) {
        let icon: &str = match row.kind {
            DrawingRowKind::Drawing => "new_drawing",
            DrawingRowKind::Sheet => "drw_new_sheet",
            DrawingRowKind::View(kind) => match kind {
                "front" => "drw_front_view",
                "unfolded" => "drw_unfolded_view",
                "projection" => "drw_projection_view",
                "isometric" => "drw_isometric_view",
                "auxiliary" => "drw_auxiliary_view",
                "section" => "drw_section_view",
                "detail" => "drw_detail_view",
                _ => crate::tree_icons::FALLBACK,
            },
        };
        let selected = self.session.cx.is_selected(row.item);
        let name = self.fitted(ui, &row.text, text_size);
        let mut text = RichText::new(&name.text).size(text_size);
        if row.depth == 0 {
            text = self.root_name(ui, text, selected);
        }
        if row.active {
            text = text.underline();
        }
        if row.problem.is_some() && !row.out_of_date {
            text = text.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        }
        let marks = crate::tree_icons::Marks {
            failed: row.problem.is_some() && !row.out_of_date,
            to_update: row.out_of_date,
            ..Default::default()
        };
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
        });
        let resp = name.told(ui.add(egui::Button::selectable(selected, (atom, text))));
        if row.depth == 0 {
            self.vault_label(ui, text_size);
        }
        let resp = match &row.problem {
            Some(problem) => resp.on_hover_text(problem),
            None => resp,
        };
        let item = row.item;
        use super::long_ops::Kind::{Command, Value};
        if resp.double_clicked() || resp.triple_clicked() {
            let command = match row.kind {
                DrawingRowKind::Sheet => Some("drw_activate_sheet"),
                DrawingRowKind::View(_) => Some("drw_view_properties"),
                DrawingRowKind::Drawing => None,
            };
            if let Some(command) = command {
                self.event(Command, command, move |ws| {
                    // The command takes the row clicked.
                    if ws.run(command) {
                        ws.click(item, false);
                    }
                });
            }
        } else if resp.clicked() {
            match row.kind {
                DrawingRowKind::Drawing => self.event(Value, "", |ws| ws.click_empty()),
                _ => self.event(Value, "", move |ws| ws.click(item, additive)),
            }
        }
        let commands: &[&str] = match row.kind {
            DrawingRowKind::Drawing => &["drw_new_sheet", "update"],
            DrawingRowKind::Sheet => &[
                "drw_activate_sheet",
                "drw_sheet_setup",
                "drw_rename_sheet",
                "drw_delete_sheet",
            ],
            DrawingRowKind::View(_) => &["drw_view_properties", "delete"],
        };
        resp.context_menu(|ui| {
            if row.kind != DrawingRowKind::Drawing
                && !self.session.cx.is_selected(item)
                && self.session.active_id().is_none()
            {
                self.session.click(item, false);
            }
            for command in commands {
                self.command(ui, command);
            }
        });
    }
}
