// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plane of the sketch being edited, shaded round its geometry when the
//! user wants it (Options > Sketcher).

use super::*;

/// How far the shade reaches over the geometry, as a share of its size, and
/// at least, in mm.
const MARGIN: (f64, f64) = (0.2, 10.0);
/// The half side of the shade of an empty sketch, mm.
const EMPTY: f64 = 50.0;

impl Viewport {
    pub(super) fn paint_sketch_plane(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        use kangal_core::options::sketcher::SHADED_PLANE;
        let Some(id) = session.cx.active_sketch else {
            return;
        };
        let (Some(sketch), Some(plane)) = (session.cx.doc.sketch(id), session.cx.sketch_plane(id))
        else {
            return;
        };
        if !session.options().flag(&SHADED_PLANE) {
            return;
        }
        let ids: Vec<_> = sketch.elements.iter().map(|e| e.id).collect();
        let (lo, hi) = if ids.is_empty() {
            (DVec2::splat(-EMPTY), DVec2::splat(EMPTY))
        } else {
            let (lo, hi) = kangal_core::sketch_analysis::bounds(sketch, &ids, &[]);
            let more = DVec2::splat(((hi - lo).max_element() * MARGIN.0).max(MARGIN.1));
            (lo - more, hi + more)
        };
        let corners =
            [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)].map(|p| plane.point(p, 0.0));
        // Both ends of every side: a side cut at the eye gives its cut end.
        let sides =
            (0..4).filter_map(|i| self.cam.segment(center, corners[i], corners[(i + 1) % 4]));
        let outline: Vec<Pos2> = sides.flatten().collect();
        if outline.len() < 3 {
            return;
        }
        let c = palette(session).plane;
        let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 28);
        painter.add(Shape::convex_polygon(outline, fill, Stroke::NONE));
    }
}
