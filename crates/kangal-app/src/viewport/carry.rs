// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the 3D view and the graph canvas beside it share: the preview of
//! the graph's blocks, and dragging a face, edge, vertex or feature from the
//! view onto the canvas (docs/design/artisan-core.md §16). The drag starts as
//! any other in the view (a selection trap); let go over the canvas it
//! drops what was pressed instead.

use super::{Pick, Viewport};
use eframe::egui::{self, Pos2, Rect};
use kangal_core::command::{Overlay, SelItem};
use kangal_core::session::Session;
use std::sync::Arc;

/// What a drag in the view carries to the graph canvas.
#[derive(Default)]
pub(super) struct Carry {
    /// Where the canvas is, while a graph is open.
    canvas: Option<Rect>,
    /// What the drag started on.
    item: Option<SelItem>,
    dropped: Option<(SelItem, Pos2)>,
    /// What the blocks of the graph show over the part.
    preview: Option<Arc<Overlay>>,
}

impl Carry {
    pub(super) fn preview(&self) -> Option<&Overlay> {
        self.preview.as_deref()
    }
}

impl Viewport {
    /// Where the graph canvas is (None: no graph is open).
    pub fn set_graph_canvas(&mut self, canvas: Option<Rect>) {
        self.carry.canvas = canvas;
    }

    /// What the blocks of the open graph show over the part.
    pub fn set_graph_preview(&mut self, preview: Option<Arc<Overlay>>) {
        self.carry.preview = preview;
    }

    /// What was dropped on the graph canvas since the last call, and where.
    pub fn take_dropped(&mut self) -> Option<(SelItem, Pos2)> {
        self.carry.dropped.take()
    }

    /// A drag starts in the view: notes what is under its press.
    pub(super) fn carry_begins(&mut self, ui: &egui::Ui, session: &Session, center: Pos2) {
        self.carry.item = None;
        if self.carry.canvas.is_none() {
            return;
        }
        let Some(at) = ui.input(|i| i.pointer.press_origin()) else {
            return;
        };
        self.carry.item = match self.pick(session, center, at) {
            Some(Pick::Feature(id)) => Some(SelItem::Feature(id)),
            Some(Pick::Sub(feature, sub)) => session.sub_item(feature, sub),
            Some(Pick::Element(sketch, id)) => Some(SelItem::Element { sketch, id }),
            Some(Pick::Frame(f)) => Some(SelItem::Frame(f)),
            None => None,
        };
    }

    /// The drag ends: whether it ended over the graph canvas, where what it
    /// carried is dropped.
    pub(super) fn carry_ends(&mut self, ui: &egui::Ui) -> bool {
        let item = self.carry.item.take();
        let at = ui.input(|i| i.pointer.latest_pos());
        let (Some(canvas), Some(at)) = (self.carry.canvas, at) else {
            return false;
        };
        if !canvas.contains(at) {
            return false;
        }
        self.carry.dropped = item.map(|i| (i, at));
        true
    }
}
