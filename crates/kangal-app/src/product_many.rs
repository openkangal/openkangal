// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a product's tree that stand for several components
//! (docs/design/product-tree.md section 2): equal neighbours, `12 x Rib`,
//! and the group of the standard parts. A click opens and closes them; the
//! contextual menu selects, hides and shows all of them. What is hidden, in
//! error or fixed among them is marked and told.

use super::product_tree::paint_anchor;
use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::tr;
use kangal_core::product::view_id;
use kangal_core::product_lines::{Inside, Line, What};
use kangal_core::workspace::assembly::{ProductRow, RowKind};
use serde_json::json;

impl App {
    /// The newer iteration the vault has of the document `row` stands for.
    pub(super) fn newer_of(&self, row: &ProductRow) -> Option<String> {
        row.document
            .filter(|_| matches!(row.kind, RowKind::Part | RowKind::Product) && row.depth > 0)
            .and_then(|d| self.session.document(d))
            .and_then(|s| self.newer_in_vault(&s.cx.doc.meta.id))
            .map(str::to_owned)
    }

    /// What a line keeps back, in words.
    pub(super) fn inside_text(&self, inside: &Inside) -> String {
        let told = [
            ("tree_some_failed", inside.failed),
            ("tree_some_waiting", inside.waiting),
            ("tree_some_hidden", inside.hidden),
            ("tree_some_fixed", inside.fixed),
        ];
        let text =
            |(key, n): (&str, usize)| tr(self.session.lang, key).replace("{}", &n.to_string());
        let told = told.into_iter().filter(|(_, n)| *n > 0);
        told.map(text).collect::<Vec<_>>().join(", ")
    }

    /// A line that stands for several components.
    pub(super) fn many_row(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[ProductRow],
        line: &Line,
        text_size: f32,
    ) {
        let first = &rows[line.rows[0]];
        let icon = match (line.what, first.kind) {
            (What::Standard, _) => "asm_standard_parts",
            (_, RowKind::Product) => "new_product",
            _ => crate::tree_icons::PART,
        };
        let inside = line.inside;
        let selected = inside.chosen == line.rows.len();
        let name = self.fitted(ui, &line.text, text_size);
        let mut text = RichText::new(&name.text).size(text_size);
        if inside.active {
            text = text.underline();
        }
        if inside.hidden == line.rows.len() && !selected {
            text = text.weak();
        }
        if inside.failed > 0 {
            text = text.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        }
        let marks = crate::tree_icons::Marks {
            failed: inside.failed > 0,
            hidden: inside.hidden > 0,
            to_update: line.rows.iter().any(|&i| self.newer_of(&rows[i]).is_some()),
            ..Default::default()
        };
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
            if inside.fixed > 0 {
                paint_anchor(ui.painter(), args.rect, crate::ink::is_dark(fg));
            }
        });
        let resp = name.told(ui.add(egui::Button::selectable(selected, (atom, text))));
        // The designation, where the line has the short name.
        let number = first.names.as_ref().filter(|n| n.short.is_some());
        let resp = match (line.what, number) {
            (What::Fold, Some(names)) => resp.on_hover_text(&names.part_number),
            _ => resp,
        };
        let told = self.inside_text(&inside);
        let resp = if told.is_empty() {
            resp
        } else {
            resp.on_hover_text(told)
        };
        if let Some(branch) = line.branch.filter(|_| resp.clicked()) {
            self.set_branch(branch, !branch.open);
        }
        resp.context_menu(|ui| self.many_menu(ui, rows, line));
    }

    fn many_menu(&mut self, ui: &mut egui::Ui, rows: &[ProductRow], line: &Line) {
        let lang = self.session.lang;
        // Inside a sub-product they are not this product's to select or hide.
        let own = line.rows.iter().map(|&i| &rows[i]);
        let own = own
            .filter(|r| r.path.is_empty())
            .filter_map(|r| r.component);
        let own: Vec<u64> = own.collect();
        let enabled = !own.is_empty();
        let all = egui::Button::new(tr(lang, "tree_select_all"));
        if ui.add_enabled(enabled, all).clicked() {
            for (i, c) in own.iter().enumerate() {
                let item = view_id(*c, 0);
                if i == 0 || !self.session.cx.is_selected(item) {
                    self.session.click(item, i > 0);
                }
            }
            ui.close();
        }
        let key = if self.session.any_shown(&own) {
            "tree_hide_all"
        } else {
            "tree_show_all"
        };
        let hide = egui::Button::new(tr(lang, key));
        if ui.add_enabled(enabled, hide).clicked() {
            self.session.hide_or_show_all(&own);
            ui.close();
        }
    }

    /// The menu of the Constraints row.
    pub(super) fn leave_out_constraints(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let leave = ui
            .button(tr(lang, "tree_leave_out"))
            .on_hover_text(tr(lang, "tree_leave_out_hint"));
        if leave.clicked() {
            let interface = self.session.interface_mut();
            interface.set("tree_constraints", &json!(false));
            ui.close();
        }
    }
}
