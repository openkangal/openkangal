// SPDX-License-Identifier: AGPL-3.0-or-later
//! The filter above the tree (docs/design/product-tree.md section 5): a box
//! that leaves the rows with the words typed. What it finds the session's
//! `product_lines::find` says; this file has the box and its keys.

use super::App;
use eframe::egui::{self, Key, Modifiers, RichText};
use kangal_core::i18n::tr;
use kangal_core::product_lines::find::{find, Found};

/// The room beside the box for the button that closes it.
const CLOSE: f32 = 32.0;

#[derive(Default)]
pub(super) struct TreeFinder {
    /// The product shown has many components: the box is there unasked.
    pub many: bool,
    open: bool,
    had_focus: bool,
    /// Enter: the first row found is to be selected.
    enter: bool,
}

fn box_id() -> egui::Id {
    egui::Id::unique("tree_filter_box")
}

impl App {
    /// The box above a tree `width` wide, while it is open.
    pub(super) fn tree_filter_box(&mut self, ui: &mut egui::Ui, width: f32) {
        let typed = self.session.interface().tree_filter().map(str::to_owned);
        let open = typed.is_some();
        let was_open = std::mem::replace(&mut self.tree_finder.open, open);
        let opened = open && !was_open;
        if !open && !self.tree_finder.many {
            return;
        }
        let lang = self.session.lang;
        let mut text = typed.unwrap_or_default();
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut text)
                .id(box_id())
                .hint_text(tr(lang, "tree_filter_hint"))
                .desired_width(width - CLOSE);
            let resp = ui.add(edit).accessible_name(tr(lang, "tree_filter"));
            if opened {
                resp.request_focus();
            }
            let close = tr(lang, "tree_filter_close");
            let shut = open && {
                let button = ui.small_button("\u{d7}").accessible_name(close);
                button.on_hover_text(close).clicked()
            };
            let interface = self.session.interface_mut();
            if shut {
                interface.set_tree_filter(None);
            } else if resp.changed() {
                interface.set_tree_filter(Some(text));
            }
        });
    }

    /// Keys of the box: Enter selects the first row found, Esc shows the
    /// whole tree again. Nothing else sees them.
    pub(super) fn tree_filter_keys(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|m| m.has_focus(box_id()));
        // egui takes the focus away at Esc before the program sees the key.
        let had = std::mem::replace(&mut self.tree_finder.had_focus, focused);
        if focused && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.tree_finder.enter = true;
        }
        if (focused || had) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.session.interface_mut().set_tree_filter(None);
            ctx.memory_mut(|m| m.surrender_focus(box_id()));
            self.tree_finder.had_focus = false;
        }
    }

    /// Was Enter pressed in the box since this was asked last?
    pub(super) fn takes_first_found(&mut self) -> bool {
        std::mem::take(&mut self.tree_finder.enter)
    }

    /// Which rows of a tree the filter leaves, as their depths and names.
    pub(super) fn tree_found<'a>(
        &self,
        rows: impl Iterator<Item = (usize, Option<&'a str>)>,
    ) -> Found {
        find(rows, self.session.interface().tree_filter().unwrap_or(""))
    }

    /// Says that nothing has the words typed.
    pub(super) fn nothing_found(&self, ui: &mut egui::Ui, text_size: f32) {
        let text = tr(self.session.lang, "tree_filter_none");
        ui.label(RichText::new(text).size(text_size).weak());
    }
}
