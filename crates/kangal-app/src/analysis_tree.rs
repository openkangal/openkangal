// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree of an analysis (docs/design/
//! analysis-document.md): the rows come from the session
//! (`Session::study_tree`: the study worked on); this file draws them and reports clicks. A
//! click selects a row, a double-click opens its dialog, and the
//! contextual menu has Definition and Delete. A row that waits for
//! something, or whose solution is out of date, carries the update mark; a
//! failed computation the failed mark; the hint says why.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::tr;
use kangal_core::{AnalysisRow, RowMark};

impl App {
    /// The tree of the active analysis.
    pub(super) fn analysis_tree(&mut self, ui: &mut egui::Ui) {
        let zoom = self.tree_scale();
        let (text_size, indent) = (14.0 * zoom, 18.0 * zoom);
        let additive = ui.input(crate::viewport::adds_to_selection);
        ui.spacing_mut().item_spacing.y = 2.0 * zoom;
        // Back to the first page, always in sight. The button has a ground of
        // its own: its text keeps the window's colours, not the view's.
        let back = tr(self.session.lang, "map_back");
        if ui.button(RichText::new(back).size(text_size)).clicked() {
            self.session.run("ana_map");
        }
        self.write_on_view(ui);
        let rows = self.session.study_tree();
        let found = self.tree_found(rows.iter().map(|r| (r.depth, Some(r.text.as_str()))));
        let first = found.first().map(|i| &rows[i]);
        if self.takes_first_found() {
            if let Some(item) = first.and_then(|r| r.item) {
                self.session.click(item, false);
            }
        }
        if found.filters() && first.is_none() {
            self.nothing_found(ui, text_size);
        }
        for (_, row) in rows.iter().enumerate().filter(|(i, _)| found.shows(*i)) {
            ui.horizontal(|ui| {
                ui.add_space(indent * row.depth as f32);
                self.analysis_row(ui, row, text_size, additive);
            });
        }
    }

    fn analysis_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &AnalysisRow,
        text_size: f32,
        additive: bool,
    ) {
        let selected = row.item.is_some_and(|i| self.session.cx.is_selected(i));
        let name = self.fitted(ui, &row.text, text_size);
        let mut text = RichText::new(&name.text).size(text_size);
        if row.depth == 0 {
            text = self.root_name(ui, text, selected);
        }
        // The case new restraints and loads go into, as the active product.
        if row.current {
            text = text.underline();
        }
        let failed = row.mark == RowMark::Failed;
        if failed {
            text = text.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        }
        if row.mark == RowMark::Off {
            text = text.color(ui.visuals().weak_text_color()).strikethrough();
        }
        let marks = crate::tree_icons::Marks {
            failed,
            to_update: matches!(row.mark, RowMark::Incomplete | RowMark::OutOfDate),
            ..Default::default()
        };
        let icon = row.icon;
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
        });
        let mut resp = name.told(ui.add(egui::Button::selectable(selected, (atom, text))));
        if row.depth == 0 {
            self.vault_label(ui, text_size);
        }
        if let Some(note) = &row.note {
            resp = resp.on_hover_text(self.session.said(note));
        }
        use super::long_ops::Kind::{Command, Value};
        let Some(item) = row.item else {
            if resp.clicked() {
                self.event(Value, "", |ws| ws.click_empty());
            }
            return;
        };
        if resp.double_clicked() || resp.triple_clicked() {
            self.event(Command, "definition", move |ws| {
                ws.open_analysis_row(item);
            });
        } else if resp.clicked() {
            self.event(Value, "", move |ws| ws.click(item, additive));
        }
        resp.context_menu(|ui| {
            if !self.session.cx.is_selected(item) && self.session.active_id().is_none() {
                self.session.click(item, false);
            }
            for command in ["ana_edit", "ana_switch", "delete"] {
                self.command(ui, command);
            }
        });
    }
}
