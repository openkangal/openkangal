// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which part of a canvas is seen, and how it is moved.

use eframe::egui::{self, PointerButton, Pos2, Rect, Response, Vec2};
use kangal_core::artisan::engine::place::{nearest, REACH};

/// Room left around the boxes when all are shown, in pixels.
const MARGIN: f32 = 12.0;

/// The view: graph units to screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    /// The canvas rectangle's top left on screen.
    pub origin: Pos2,
    /// Where graph (0, 0) is, from `origin`, in pixels.
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            origin: Pos2::ZERO,
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    pub const MIN_ZOOM: f32 = 0.25;
    pub const MAX_ZOOM: f32 = 3.0;

    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        self.origin + self.pan + p.to_vec2() * self.zoom
    }

    pub fn to_graph(&self, s: Pos2) -> Pos2 {
        ((s - self.origin - self.pan) / self.zoom).to_pos2()
    }

    /// The view stays over the canvas.
    fn hold(&mut self) {
        let pan = nearest(self.pan.into(), REACH as f32 * self.zoom);
        self.pan = pan.into();
    }

    /// Zooms by `factor` keeping the graph point under `at` in place.
    pub fn zoom_about(&mut self, at: Pos2, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let before = self.to_graph(at);
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let after = self.to_screen(before);
        self.pan += at - after;
        self.hold();
    }

    /// Shows all of `bounds` (graph units) in `rect`, or the beginning when
    /// there is nothing.
    pub fn fit(&mut self, bounds: Option<Rect>, rect: Rect) {
        let Some(b) = bounds else {
            self.zoom = 1.0;
            self.pan = egui::vec2(40.0, 40.0);
            return;
        };
        let zoom = ((rect.width() - 2.0 * MARGIN) / b.width())
            .min((rect.height() - 2.0 * MARGIN) / b.height())
            .clamp(Self::MIN_ZOOM, 1.2);
        self.zoom = if zoom.is_finite() { zoom } else { 1.0 };
        self.pan = rect.size() * 0.5 - b.center().to_vec2() * self.zoom;
        self.hold();
    }

    /// Shows the beginning of `bounds` at `zoom`, for boxes too many to be
    /// read when all are shown.
    pub fn begin(&mut self, bounds: Rect, zoom: f32) {
        self.zoom = zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        self.pan = Vec2::splat(MARGIN) - bounds.min.to_vec2() * self.zoom;
        self.hold();
    }

    /// The middle button pans, as the first one does while `panning`; the
    /// wheel zooms about the pointer.
    pub fn navigate(&mut self, ui: &egui::Ui, canvas: &Response, panning: bool) {
        if canvas.dragged_by(PointerButton::Middle)
            || (panning && canvas.dragged_by(PointerButton::Primary))
        {
            self.pan += canvas.drag_delta();
            self.hold();
        }
        let Some(p) = canvas.hover_pos() else {
            return;
        };
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = (scroll * 0.0025).exp() * zoom;
        if factor != 1.0 {
            self.zoom_about(p, factor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn the_view_stays_over_the_canvas_whatever_it_is_to_show() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let mut cam = Camera::default();
        cam.fit(
            Some(Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0))),
            rect,
        );
        assert!((cam.to_screen(pos2(200.0, 100.0)) - rect.center()).length() < 1.0);
        for v in [1.0e9, f32::MAX, f32::INFINITY, f32::NAN] {
            cam.fit(Some(Rect::from_min_max(Pos2::ZERO, pos2(v, v))), rect);
            assert!(cam.zoom.is_finite() && cam.pan.is_finite(), "{v}: {cam:?}");
            cam.pan = vec2(v, -v);
            cam.zoom_about(pos2(10.0, 10.0), 1.5);
            let middle = cam.to_graph(rect.center());
            let far = middle.x.abs().max(middle.y.abs());
            assert!(far <= 1.01 * REACH as f32, "{v}: {cam:?}");
        }
    }
}
