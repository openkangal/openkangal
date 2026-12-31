// SPDX-License-Identifier: AGPL-3.0-or-later
//! The row of a group in the specification tree (docs/design/selection.md).

use super::*;

impl App {
    /// A click selects the group's features, a double-click opens its
    /// dialog, a right-click offers both and Ungroup.
    pub(super) fn group_tree_row(
        &mut self,
        ui: &mut egui::Ui,
        row: FeatureId,
        text_size: f32,
        additive: bool,
    ) {
        let Some(id) = kangal_core::organisation::group_of_row(row) else {
            return;
        };
        let doc = &self.session.cx.doc;
        let Some(group) = doc.state.organisation.group(id) else {
            return;
        };
        let closed = group.closed;
        let label = group.name.clone();
        let failures = match closed {
            true => self.session.group_failures(id),
            false => Vec::new(),
        };
        let standing = self.session.group_standing(id).filter(|s| s.offers());
        let name = self.fitted(ui, &label, text_size);
        // A dot: there is a newer template, told at the row.
        let shown = match standing {
            Some(_) => format!("{} \u{2022}", name.text),
            None => name.text.clone(),
        };
        let mut text = RichText::new(shown).size(text_size);
        if !failures.is_empty() {
            text = text.color(ui.visuals().error_fg_color);
        }
        let doc = &self.session.cx.doc;
        let members = doc.group_members(id);
        let selected =
            !members.is_empty() && members.iter().all(|m| self.session.cx.is_selected(*m));
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(
                ui.painter(),
                args.rect,
                "group",
                fg,
                crate::tree_icons::Marks::default(),
            );
        });
        let resp = name.told(ui.add(egui::Button::selectable(selected, (atom, text))));
        let resp = match failures.is_empty() {
            true => resp,
            false => resp.on_hover_text(failures.join("\n")),
        };
        let resp = match standing {
            Some(s) => resp.on_hover_text(tr(self.session.lang, s.key())),
            None => resp,
        };
        if resp.double_clicked() || resp.triple_clicked() {
            self.session.edit_group(id);
        } else if resp.clicked() {
            self.session.click_group(id, additive);
        }
        resp.context_menu(|ui| {
            if !selected && self.session.active_id().is_none() {
                self.session.click_group(id, false);
            }
            for command in [
                "group",
                "ungroup",
                "template_block",
                "template_renew",
                "hide_show",
                "isolate",
            ] {
                self.command(ui, command);
            }
        });
    }
}
