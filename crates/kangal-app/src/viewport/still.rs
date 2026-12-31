// SPDX-License-Identifier: AGPL-3.0-or-later
//! The view of a document that is not the active one, for a pane beside the
//! active one (docs/design/interface-customize.md, "Documents"): the model
//! from its own camera, without selection, handles or navigation. Also the
//! point under the cursor for the status bar.

use super::*;

/// Paints `session` into `rect` as `memory` shows it; a document never shown
/// is fitted.
pub fn paint_still(
    painter: &egui::Painter,
    session: &Session,
    memory: Option<ViewMemory>,
    rect: Rect,
) {
    let mut view = Viewport::default();
    view.show_document(memory);
    view.rect = rect;
    if !view.fitted {
        view.cam = view.fit(session, rect);
    }
    view.cam.perspective = session.cx.display.perspective;
    let o = session.options();
    let ([tr, tg, tb], [br, bg, bb]) = o.background_colors();
    let mut ground = egui::Mesh::default();
    let (top, bottom) = (Color32::from_rgb(tr, tg, tb), Color32::from_rgb(br, bg, bb));
    ground.colored_vertex(rect.left_top(), top);
    ground.colored_vertex(rect.right_top(), top);
    ground.colored_vertex(rect.right_bottom(), bottom);
    ground.colored_vertex(rect.left_bottom(), bottom);
    ground.add_triangle(0, 1, 2);
    ground.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(ground));
    view.paint_scene_cpu(painter, session, rect.center());
}

impl Viewport {
    /// The point of the sketch plane or of the model under `pos`: two
    /// coordinates in a sketch, three otherwise.
    pub fn cursor_point(&self, session: &Session, pos: Pos2) -> Option<Vec<f64>> {
        if !self.rect.contains(pos) {
            return None;
        }
        let center = self.rect.center();
        let plane = (session.cx.active_sketch).and_then(|s| session.cx.sketch_plane(s));
        if let Some(plane) = plane {
            let p = plane.project(plane.intersect(&self.cam.ray(center, pos))?);
            return Some(vec![p.x, p.y]);
        }
        let ray = self.cam.ray(center, pos);
        let hit = (session.cx.build.shapes.iter())
            .filter(|s| session.shows_solid(s.feature))
            .filter_map(|s| s.index.raycast(&s.mesh, &ray).map(|(d, _)| d))
            .min_by(f64::total_cmp)?;
        let p = ray.origin + ray.dir * hit;
        Some(vec![p.x, p.y, p.z])
    }
}
