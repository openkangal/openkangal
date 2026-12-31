// SPDX-License-Identifier: AGPL-3.0-or-later
//! A dialog of many rows (`Session::dialog_pages`: Options): the search on
//! top, the list of pages at the left, the rows of the page beside it, the
//! buttons below; and the marks and help of its rows. Nothing here knows
//! any row.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::command::{DialogPages, Field, FieldValue};
use kangal_core::i18n::tr;

/// The width of the list of pages.
const LIST_WIDTH: f32 = 140.0;
/// The width and the height kept for the rows, so that the window does not
/// change its size from page to page.
const ROWS_WIDTH: f32 = 470.0;
const ROWS_HEIGHT: f32 = 430.0;
/// The search, the buttons and the gaps around the rows.
const AROUND: f32 = 90.0;

type Changes = Vec<(&'static str, FieldValue)>;

impl App {
    /// The rows of a dialog with pages, `height` high at most.
    pub(super) fn paged_rows(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        fields: &[Field],
        pages: &DialogPages,
        height: f32,
        changes: &mut Changes,
    ) {
        let buttons = fields
            .iter()
            .rev()
            .take_while(|f| matches!(f.value, FieldValue::Button { .. }))
            .count();
        let (rows, buttons) = fields.split_at(fields.len() - buttons);
        let (head, rows): (Vec<Field>, Vec<Field>) = rows
            .iter()
            .partition(|f| f.key == pages.search || f.key == pages.list);
        let searching = !self.session.field_text(pages.search).trim().is_empty();
        let search: Vec<Field> = (head.iter().copied())
            .filter(|f| f.key == pages.search)
            .collect();
        self.field_grid(ui, "dialog_search", &search, changes, None);
        ui.separator();
        let height = (height - AROUND).clamp(80.0, ROWS_HEIGHT);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(LIST_WIDTH);
                ui.set_min_height(height);
                if let Some(list) = head.iter().find(|f| f.key == pages.list) {
                    self.page_list(ui, list, pages, searching, changes);
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("dialog_page")
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ROWS_WIDTH, height));
                    let width = Some(super::tool_settings::VALUE_WIDTH);
                    self.field_grid(ui, salt, &rows, changes, width);
                });
        });
        ui.separator();
        self.field_grid(ui, "dialog_buttons", buttons, changes, None);
    }

    /// The pages under their headings. While the search shows rows of every
    /// page none is marked; a click on one ends the search.
    fn page_list(
        &self,
        ui: &mut egui::Ui,
        list: &Field,
        pages: &DialogPages,
        searching: bool,
        changes: &mut Changes,
    ) {
        let FieldValue::Choice { options, selected } = list.value else {
            return;
        };
        let lang = self.session.lang;
        let mut head = "";
        for (i, page) in options.iter().enumerate() {
            let section = pages.sections.get(i).copied().unwrap_or(head);
            if section != head {
                if !head.is_empty() {
                    ui.add_space(8.0);
                }
                ui.label(RichText::new(tr(lang, section)).small().weak());
                head = section;
            }
            let on = i == selected && !searching;
            if ui.selectable_label(on, tr(lang, page)).clicked() {
                let selected = i;
                changes.push((list.key, FieldValue::Choice { options, selected }));
            }
        }
    }

    /// Behind the value of row `key`: what stands against its default, with
    /// the button that resets it. Nothing for the rows of other dialogs.
    pub(super) fn row_mark(&self, ui: &mut egui::Ui, key: &'static str, changes: &mut Changes) {
        let note = self.session.row_note(key);
        let lang = self.session.lang;
        if note.locked {
            ui.label(RichText::new(tr(lang, "opt_locked")).small().weak());
        } else if note.changed {
            let button = egui::Button::new(RichText::new(tr(lang, "opt_reset_row")).small());
            let resp = ui.add(button).on_hover_text(tr(lang, "opt_reset_row_hint"));
            if resp.clicked() {
                changes.push((key, FieldValue::Button { enabled: true }));
            }
        }
    }
}

/// The label of a row, with `help` as its tooltip where there is some.
pub(super) fn row_label(ui: &mut egui::Ui, text: &str, help: &str) {
    let resp = ui.label(text);
    if !help.is_empty() {
        resp.on_hover_text(help);
    }
}
