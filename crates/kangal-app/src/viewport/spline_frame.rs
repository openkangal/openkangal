// SPDX-License-Identifier: AGPL-3.0-or-later
//! What shapes a spline without lying on it, drawn thin in the sketch being
//! edited: the polygon of the points that control it and the handles of its
//! set tangents.

use super::{Viewport, SELECTED};
use eframe::egui::{Painter, Pos2, Stroke};
use glam::DVec2;
use kangal_core::command::SelItem;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::geom::Plane;
use kangal_core::kernel::spline_shape::SplineForm;
use kangal_core::session::Session;
use kangal_core::sketch::{Sketch, SketchEntity};

impl Viewport {
    pub(super) fn paint_spline_frames(
        &self,
        painter: &Painter,
        session: &Session,
        center: Pos2,
        (id, sketch, plane): (FeatureId, &Sketch, &Plane),
    ) {
        for e in &sketch.elements {
            let SketchEntity::Spline {
                points,
                closed,
                shape,
                ..
            } = &e.curve
            else {
                continue;
            };
            let item = SelItem::Element {
                sketch: id,
                id: e.id,
            };
            let color = if session.cx.lit().any(|i| *i == item) {
                SELECTED
            } else {
                super::palette(session).point
            };
            let stroke = Stroke::new(1.0, color.gamma_multiply(0.6));
            let line = |a: DVec2, b: DVec2| {
                let ends = [a, b].map(|p| self.sketch_screen(plane, center, p));
                painter.line_segment(ends, stroke);
            };
            if shape.form != SplineForm::Through {
                for w in points.windows(2) {
                    line(w[0], w[1]);
                }
                if let (true, Some(first), Some(last)) = (closed, points.first(), points.last()) {
                    line(*last, *first);
                }
            }
            for h in &shape.handles {
                if let Some(p) = points.get(h.point as usize) {
                    line(*p, h.tip);
                }
            }
        }
    }
}
