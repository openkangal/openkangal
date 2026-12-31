// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window's side of the Artisan workbench: opening the canvas the
//! session asks for, updating the part after edits, and carrying things
//! from the tree or the 3D view onto the canvas.

use super::{long_ops, App};
use eframe::egui::{self, Pos2};
use kangal_core::artisan_workbench::Source;
use kangal_core::i18n::tr;

/// How far a press moves before it carries something (points).
const CARRY: f32 = 8.0;

/// What was pressed in the tree, and where.
pub(crate) struct Carried {
    source: Source,
    from: Pos2,
}

impl App {
    /// The canvas of the graph that is open, or the workbench's start page:
    /// a panel beside the view.
    pub(super) fn artisan_panel(&mut self, ui: &mut egui::Ui) {
        if let Some(id) = self.session.take_graph_to_open() {
            self.artisan_canvas.open(&mut self.session, id);
        }
        self.drop_carried(ui);
        self.artisan_canvas
            .seen_at(self.viewport.pixels_per_millimetre());
        self.artisan_canvas.show(ui, &mut self.session);
        self.viewport.set_graph_canvas(
            self.artisan_canvas
                .is_open()
                .then(|| self.artisan_canvas.rect()),
        );
        self.viewport
            .set_graph_preview(self.artisan_canvas.shown_in_view());
        if self.artisan_canvas.take_update() {
            // A graph may take long: the part is updated on a worker behind the
            // progress dialog, which can cancel it.
            let kind = if self.artisan_canvas.is_live() {
                long_ops::Kind::Live
            } else {
                long_ops::Kind::Update
            };
            self.long(kind, |ws| ws.artisan_update());
        }
    }

    /// A tree row was drawn: a press on it may start carrying `source` to
    /// the canvas.
    pub(super) fn carry_from(&mut self, resp: &egui::Response, source: Source) {
        if !self.artisan_canvas.is_open() {
            return;
        }
        let pressed = resp.ctx.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.press_origin())
        });
        if let Some(from) = pressed.flatten().filter(|_| resp.contains_pointer()) {
            self.carried = Some(Carried { source, from });
        }
    }

    /// Shows what is carried at the cursor, and drops it on the canvas
    /// when the button is let go there. With Shift a feature gives its
    /// dimensions instead of its geometry.
    fn drop_carried(&mut self, ui: &egui::Ui) {
        if let Some((item, at)) = self.viewport.take_dropped() {
            self.artisan_canvas
                .drop_source(Source::Item(item), Some(at));
        }
        let Some(c) = &self.carried else {
            return;
        };
        let (at, down, shift) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.modifiers.shift,
            )
        });
        let moved = at.filter(|p| p.distance(c.from) > CARRY);
        let source = match &c.source {
            Source::Item(kangal_core::command::SelItem::Feature(id)) if shift => {
                Source::Dimensions(*id)
            }
            s => s.clone(),
        };
        if down {
            if let Some(p) = moved {
                self.paint_carried(ui.ctx(), &source, p);
            }
            return;
        }
        self.carried = None;
        if let Some(p) = moved.filter(|p| self.artisan_canvas.rect().contains(*p)) {
            self.artisan_canvas.drop_source(source, Some(p));
        }
    }

    fn paint_carried(&self, ctx: &egui::Context, source: &Source, at: Pos2) {
        let doc = &self.session.cx.doc;
        let name = match source {
            Source::Parameter(p) => doc.param_label(p),
            Source::Item(kangal_core::command::SelItem::Feature(id)) | Source::Dimensions(id) => {
                doc.feature(*id).map(|f| f.name.clone()).unwrap_or_default()
            }
            Source::Item(_) => String::new(),
        };
        let text = tr(self.session.lang, "aw_drop").replacen("{}", &name, 1);
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("artisan_carried"));
        let painter = ctx.layer_painter(layer);
        let galley =
            painter.layout_no_wrap(text, egui::FontId::proportional(13.0), egui::Color32::WHITE);
        let at = at + egui::vec2(14.0, 8.0);
        let back = egui::Rect::from_min_size(at, galley.size()).expand(5.0);
        painter.rect_filled(back, 4.0, egui::Color32::from_rgb(60, 95, 140));
        painter.galley(at, galley, egui::Color32::WHITE);
    }
}
