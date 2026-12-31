// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room the tree takes (docs/design/product-tree.md section 4): how wide
//! it is, the edge that is dragged, names cut in the middle where they are
//! longer than that, and the tree over the view.

use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use serde_json::json;
use std::cell::Cell;

/// The narrowest tree, and the least a name gets, in letters of the text.
const NARROWEST: f32 = 140.0;
const LEAST_NAME: f32 = 7.0;
/// The most of the view the tree takes, whatever is stored: a small window
/// keeps its model.
const MOST_OF_VIEW: f32 = 0.5;
/// Kept free at the right for the scroll bar.
const BAR: f32 = 10.0;
/// Between the tree over the view and the edges of the view.
const MARGIN: f32 = 10.0;
/// How wide the edge to drag is.
const HANDLE: f32 = 6.0;
/// The share of a cut name its end gets: size and number stand there.
const END: f32 = 0.6;
const DOTS: char = '\u{2026}';

pub(super) struct TreeRoom {
    /// The width while the edge is dragged; stored when it is let go.
    dragged: Option<f32>,
    /// Where names end at the right; no end while there is no such edge.
    edge: f32,
    left: f32,
    /// How high a line was last, with the size of its text.
    pub line: Option<(f32, f32)>,
    /// What the widest row drawn needs.
    needed: Cell<f32>,
}

impl Default for TreeRoom {
    fn default() -> Self {
        TreeRoom {
            dragged: None,
            edge: f32::INFINITY,
            left: 0.0,
            line: None,
            needed: Cell::new(0.0),
        }
    }
}

/// A name as its row shows it.
pub(super) struct Fitted {
    pub text: String,
    whole: String,
}

impl Fitted {
    pub fn is_cut(&self) -> bool {
        self.text != self.whole
    }

    /// Tells the whole name where the row does not: to the pointer, and to
    /// whoever reads the window without looking at it.
    pub fn told(&self, resp: egui::Response) -> egui::Response {
        if !self.is_cut() {
            return resp;
        }
        resp.accessible_name(&self.whole).on_hover_text(&self.whole)
    }
}

/// How many of `letters`, with their widths, fit in `room`.
fn fitting<'a>(letters: impl Iterator<Item = &'a (char, f32)>, room: f32) -> usize {
    let mut used = 0.0;
    let fits = letters.take_while(|l| {
        used += l.1;
        used <= room
    });
    fits.count()
}

/// `text` with its middle left out so that it is no wider than `room`;
/// `None` when it fits.
pub(super) fn cut(text: &str, room: f32, mut width: impl FnMut(char) -> f32) -> Option<String> {
    let letters: Vec<(char, f32)> = text.chars().map(|c| (c, width(c))).collect();
    if letters.iter().map(|l| l.1).sum::<f32>() <= room {
        return None;
    }
    let room = (room - width(DOTS)).max(0.0);
    let end = fitting(letters.iter().rev(), room * END);
    let end_from = letters.len() - end;
    let taken: f32 = letters[end_from..].iter().map(|l| l.1).sum();
    let start = fitting(letters[..end_from].iter(), room - taken);
    let of = |part: &[(char, f32)]| part.iter().map(|l| l.0).collect::<String>();
    let (start, end) = (of(&letters[..start]), of(&letters[end_from..]));
    Some(format!("{}{DOTS}{}", start.trim_end(), end.trim_start()))
}

impl App {
    /// `name` as it fits between the cursor of `ui` and the edge of the
    /// tree, behind an icon.
    pub(super) fn fitted(&self, ui: &egui::Ui, name: &str, text_size: f32) -> Fitted {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let font = egui::FontId::new(text_size, font.family);
        let spacing = ui.spacing();
        let beside = text_size + spacing.icon_spacing + 2.0 * spacing.button_padding.x;
        let from = ui.cursor().left() + beside;
        let room = (self.tree_room.edge - from).max(LEAST_NAME * text_size);
        let text = ui.fonts_mut(|fonts| {
            let whole: f32 = name.chars().map(|c| fonts.glyph_width(&font, c)).sum();
            let needed = from + whole - self.tree_room.left;
            let widest = self.tree_room.needed.get().max(needed);
            self.tree_room.needed.set(widest);
            cut(name, room, |c| fonts.glyph_width(&font, c))
        });
        Fitted {
            text: text.unwrap_or_else(|| name.to_owned()),
            whole: name.to_owned(),
        }
    }

    /// How wide the tree is beside or over something `space` wide.
    fn tree_width(&self, space: f32) -> f32 {
        let stored = self.session.interface().number("tree_width") as f32;
        let width = self.tree_room.dragged.unwrap_or(stored);
        width.min(space * MOST_OF_VIEW).max(NARROWEST)
    }

    /// The tree with its scroll bars, `width` wide.
    pub(super) fn tree_scrolled(&mut self, ui: &mut egui::Ui, area: egui::ScrollArea, width: f32) {
        self.tree_filter_box(ui, width);
        self.tree_room.needed.set(0.0);
        area.show(ui, |ui| {
            let left = ui.max_rect().left();
            (self.tree_room.left, self.tree_room.edge) = (left, left + width - BAR);
            let before = super::tree_rim::Before::now(ui);
            self.tree(ui);
            if !self.tree_on_panel {
                before.rim(ui, self.tree_is_dark(ui));
            }
        });
        self.tree_room.edge = f32::INFINITY;
    }

    /// The tree floats over the top left of the 3D view.
    pub(super) fn tree_over_view(&mut self, ctx: &egui::Context) {
        let over_view = self.session.interface().choice("tree_place") == "view";
        if !over_view || !self.has_tree() {
            self.bar.tree = None;
            return;
        }
        let view = self.viewport.rect();
        let width = self.tree_width(view.width());
        let area = egui::Area::new(egui::Id::unique("specification_tree"))
            .fixed_pos(view.left_top() + egui::vec2(MARGIN, MARGIN))
            .constrain_to(view)
            .show(ctx, |ui| {
                // An area lays out in last frame's size; let the tree grow.
                let height = (view.height() - 2.0 * MARGIN).max(40.0);
                ui.set_max_size(egui::vec2(width, height));
                let scroll = egui::ScrollArea::both().max_width(width);
                self.tree_scrolled(ui, scroll, width);
            });
        let shown = area.response.rect;
        self.bar.tree = Some(shown);
        self.zoom_tree(ctx, &area.response);
        self.tree_edge(ctx, shown.left() + width, shown.y_range(), width, false);
    }

    /// The tree in its own panel at a side of the view, when the user put it
    /// there.
    pub(super) fn tree_panel(&mut self, ui: &mut egui::Ui) {
        let place = self.session.interface().choice("tree_place");
        if !matches!(place, "left" | "right") || !self.has_tree() {
            return;
        }
        let right = place == "right";
        let width = self.tree_width(ui.available_width());
        let panel = if right {
            egui::Panel::right("tree_panel")
        } else {
            egui::Panel::left("tree_panel")
        };
        let shown = panel
            .resizable(false)
            .exact_size(width)
            .show(ui, |ui| self.tree_area(ui));
        let rect = shown.response.rect;
        self.zoom_tree(ui.ctx(), &shown.response);
        let x = if right { rect.left() } else { rect.right() };
        self.tree_edge(ui.ctx(), x, rect.y_range(), width, right);
    }

    /// The tree in a window of its own, when the user chose that.
    pub(super) fn tree_window(&mut self, ctx: &egui::Context) {
        let place = self.session.interface().choice("tree_place");
        if place != "window" || !self.has_tree() {
            return;
        }
        let view = self.viewport.rect();
        let width = self.tree_width(view.width());
        let mut open = true;
        let window = egui::Window::new(tr(self.session.lang, "view_specifications"))
            .id(egui::Id::unique("tree_window"))
            .open(&mut open)
            .default_pos(view.left_top() + egui::vec2(MARGIN, MARGIN))
            .default_height((view.height() * 0.7).max(120.0))
            .default_width(width)
            .min_width(width)
            .max_width(width)
            .resizable([false, true])
            .show(ctx, |ui| self.tree_area(ui));
        if let Some(window) = window {
            let rect = window.response.rect;
            self.zoom_tree(ctx, &window.response);
            self.tree_edge(ctx, rect.right(), rect.y_range(), width, false);
        }
        if !open {
            // Closed: as with the command that shows and hides the tree.
            self.session.run("view_specifications");
        }
    }

    fn tree_area(&mut self, ui: &mut egui::Ui) {
        // Drawn on the window's own ground, not on the view.
        self.tree_on_panel = true;
        let width = ui.available_width();
        let scroll = egui::ScrollArea::both().auto_shrink([false, false]);
        self.tree_scrolled(ui, scroll, width);
        self.tree_on_panel = false;
    }

    /// The edge at `x` of a tree `width` wide, just outside it: dragged, it
    /// gives the tree another width; a double-click the one its names need.
    /// Seen under the pointer only. `leftward`: the tree is at its right.
    fn tree_edge(
        &mut self,
        ctx: &egui::Context,
        x: f32,
        height: egui::Rangef,
        width: f32,
        leftward: bool,
    ) {
        let from = if leftward { x - HANDLE } else { x };
        let place = egui::Rect::from_x_y_ranges(from..=from + HANDLE, height);
        let hint = tr(self.session.lang, "tree_width_drag");
        let resp = egui::Area::new(egui::Id::unique("tree_width_edge"))
            .fixed_pos(place.min)
            .constrain(false)
            .show(ctx, |ui| {
                let sense = egui::Sense::click_and_drag();
                let (rect, resp) = ui.allocate_exact_size(place.size(), sense);
                if resp.hovered() || resp.dragged() {
                    let accent = crate::icons::accent(ui.visuals().dark_mode);
                    let stroke = egui::Stroke::new(2.0, accent);
                    ui.painter().vline(rect.center().x, rect.y_range(), stroke);
                }
                resp
            })
            .inner
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal)
            .accessible_name(hint);
        if resp.dragged() {
            if let Some(at) = resp.interact_pointer_pos() {
                let by = if leftward { x - at.x } else { at.x - x };
                self.tree_room.dragged = Some((width + by).max(NARROWEST));
            }
        } else if resp.double_clicked() {
            self.keep_tree_width(self.tree_room.needed.get() + BAR + HANDLE);
        } else if self.tree_room.dragged.take().is_some() {
            self.keep_tree_width(width);
        } else {
            resp.on_hover_text(hint);
        }
    }

    fn keep_tree_width(&mut self, width: f32) {
        let interface = self.session.interface_mut();
        interface.set("tree_width", &json!(width.round()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_keeps_its_end() {
        let one = |_: char| 1.0;
        assert_eq!(cut("Plate .1", 8.0, one), None);
        let long = "Socket head cap screw ISO 4762 - M3 x 10 .1";
        let short = cut(long, 25.0, one).unwrap();
        assert_eq!(short, "Socket hea\u{2026}2 - M3 x 10 .1");
        assert!(short.chars().count() <= 25);
        // Letters of more than one byte, and room for hardly any.
        assert_eq!(cut("Çerçeve şasisi", 5.0, one).unwrap(), "Çe\u{2026}si");
        assert_eq!(cut("Plate", 0.0, one).unwrap(), "\u{2026}");
    }
}
