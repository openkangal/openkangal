// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several documents side by side (docs/design/interface-customize.md,
//! "Documents"). The active document is live in its pane; the others are
//! pictures of their last view, painted once and kept until something about
//! them changes, and a click on one makes it active. Where the panes are is
//! `kangal_core::interface::documents::panes`.

use super::App;
use crate::viewport::{paint_still, ViewMemory};
use eframe::egui::{self, epaint::ClippedShape, Rect};
use kangal_core::interface::documents::panes;
use kangal_core::workspace::DocumentId;
use std::collections::HashMap;

/// Height of the bar with the document's name above each pane.
const TITLE_HEIGHT: f32 = 22.0;

/// The pictures of the documents that are not active.
#[derive(Default)]
pub(super) struct Panes {
    kept: HashMap<DocumentId, Picture>,
}

struct Picture {
    generation: u64,
    rect: Rect,
    shapes: Vec<ClippedShape>,
}

/// What `paint` adds to the layer of `ui`, which stays painted.
fn record(ui: &egui::Ui, paint: impl FnOnce()) -> Vec<ClippedShape> {
    let layer = ui.layer_id();
    let count =
        |g: &egui::layers::GraphicLayers| g.get(layer).map_or(0, |l| l.all_entries().count());
    let before = ui.ctx().graphics(count);
    paint();
    ui.ctx().graphics(|g| {
        let list = g.get(layer).map(|l| l.all_entries().skip(before));
        list.map(|l| l.cloned().collect()).unwrap_or_default()
    })
}

impl App {
    /// The area for the active document, after the panes of the others were
    /// drawn; the whole area when documents are shown one at a time.
    pub(super) fn document_panes(&mut self, ui: &mut egui::Ui) -> Rect {
        let area = ui.available_rect_before_wrap();
        let how = self.session.interface().choice("arrange");
        if how == "single" {
            self.panes.kept.clear();
            return area;
        }
        let documents = self.session.documents();
        let places = panes(how, documents.len(), area.width(), area.height());
        if places.len() < 2 {
            self.panes.kept.clear();
            return area;
        }
        self.panes
            .kept
            .retain(|id, _| documents.iter().any(|d| d.id == *id && !d.active));
        let mut live = area;
        let mut chosen = None;
        // The active pane is drawn last: in a cascade it is in front.
        let mut order: Vec<usize> = (0..documents.len()).collect();
        order.sort_by_key(|i| documents[*i].active);
        for i in order {
            let (d, p) = (&documents[i], places[i]);
            let at = area.min + egui::vec2(p[0], p[1]);
            let pane = Rect::from_min_size(at, egui::vec2(p[2], p[3])).shrink(1.0);
            let mark = if d.modified { "*" } else { "" };
            let title = format!("{}{mark}", d.name);
            let bar = Rect::from_min_size(pane.min, egui::vec2(pane.width(), TITLE_HEIGHT));
            let inside = Rect::from_min_max(bar.left_bottom(), pane.max);
            let id = ui.scope_id().with(("document_pane", d.id));
            let sense = match d.active {
                true => egui::Sense::hover(),
                false => egui::Sense::click(),
            };
            let resp = ui.interact(pane, id, sense);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, d.active, &title)
            });
            if resp.clicked() {
                chosen = Some(d.id);
            }
            if d.active {
                live = inside;
            } else {
                self.still_pane(ui, d.id, inside);
            }
            let v = ui.visuals();
            let (fill, ink) = match d.active {
                true => (v.selection.bg_fill, v.selection.stroke.color),
                false => (v.panel_fill, v.text_color()),
            };
            let painter = ui.painter_at(pane);
            painter.rect_filled(bar, 0.0, fill);
            painter.text(
                bar.left_center() + egui::vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &title,
                egui::FontId::proportional(13.0),
                ink,
            );
            let line = egui::Stroke::new(1.0, fill);
            ui.painter()
                .rect_stroke(pane, 0.0, line, egui::StrokeKind::Outside);
        }
        if let Some(id) = chosen {
            self.show_other_document(id);
            ui.ctx().request_repaint();
        }
        live
    }

    fn still_pane(&mut self, ui: &egui::Ui, id: DocumentId, rect: Rect) {
        let Some(session) = self.session.document(id) else {
            return;
        };
        let painter = ui.painter_at(rect);
        let kept = self.panes.kept.get(&id);
        if let Some(k) = kept.filter(|k| k.rect == rect && k.generation == session.generation) {
            painter.extend(k.shapes.iter().map(|s| s.shape.clone()));
            return;
        }
        let memory: Option<ViewMemory> = self.doc_views.memory(id);
        let shapes = record(ui, || paint_still(&painter, session, memory, rect));
        let picture = Picture {
            generation: session.generation,
            rect,
            shapes,
        };
        self.panes.kept.insert(id, picture);
    }
}
