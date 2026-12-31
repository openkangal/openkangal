// SPDX-License-Identifier: AGPL-3.0-or-later
//! The boxes of the components that are not loaded (docs/design/
//! large-products.md).

use super::*;

impl Viewport {
    pub(super) fn paint_unloaded(&self, painter: &egui::Painter, session: &Session, center: Pos2) {
        let stroke = Stroke::new(1.0, palette(session).measure);
        for b in &session.assembly.boxes {
            for edge in b.edges() {
                painter.line_segment(edge.map(|p| self.cam.project(center, p).0), stroke);
            }
        }
    }
}
