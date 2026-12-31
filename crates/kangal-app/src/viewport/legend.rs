// SPDX-License-Identifier: AGPL-3.0-or-later
//! The colour scale of a command's picture (`Overlay::legend`), at the
//! right edge of the view below the compass. The view keeps the strip free
//! when it fits the model, so the scale does not cover it.

use super::*;
use kangal_core::command::Legend;
use kangal_core::units::Style;

/// The strip at the edge it stands in.
pub(super) const STRIP: f32 = 156.0;
/// Below the compass.
const TOP: f32 = 164.0;
const BOTTOM: f32 = 48.0;
const MARGIN: f32 = 10.0;
const PADDING: f32 = 8.0;
const BAR: f32 = 20.0;
/// The height of a band when there is room.
const BAND: f32 = 26.0;

impl Viewport {
    /// `rect` without the strip of the scale. The other side loses as much,
    /// so the middle of the view, about which it turns, stays the middle of
    /// what is fitted.
    pub(super) fn clear_of_legend(&self, session: &Session, rect: Rect) -> Rect {
        if session.overlay().legend.is_some() && rect.width() > 4.0 * STRIP {
            rect.shrink2(egui::vec2(STRIP, 0.0))
        } else {
            rect
        }
    }

    pub(super) fn paint_legend(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        legend: &Legend,
        style: Style,
    ) {
        if legend.bands.is_empty() {
            return;
        }
        let ink = Color32::from_gray(240);
        let title = painter.layout(
            style.said(&legend.title).into_owned(),
            egui::FontId::proportional(13.0),
            ink,
            STRIP - MARGIN - 2.0 * PADDING,
        );
        let font = egui::FontId::proportional(12.5);
        let labels: Vec<_> = (legend.labels.iter())
            .map(|t| match t.parse::<f64>() {
                Ok(_) => style.figure(t),
                Err(_) => style.said(t).into_owned(),
            })
            .map(|t| painter.layout_no_wrap(t, font.clone(), ink))
            .collect();
        let line = labels.first().map_or(0.0, |g| g.size().y);
        let bands = legend.bands.len() as f32;
        let head = title.size().y + PADDING + line / 2.0;
        let room = rect.height() - TOP - BOTTOM - head - line / 2.0 - 2.0 * PADDING;
        let band = (room / bands).clamp(4.0, BAND);
        let height = head + band * bands + line / 2.0 + 2.0 * PADDING;
        let plate = Rect::from_min_size(
            rect.right_top() + egui::vec2(-STRIP, TOP),
            egui::vec2(STRIP - MARGIN, height),
        );
        painter.rect_filled(plate, 6.0, Color32::from_black_alpha(170));
        let title_at = plate.min + egui::vec2(PADDING, PADDING);
        painter.galley(title_at, title, ink);

        // The largest value on top.
        let bar = Rect::from_min_size(
            title_at + egui::vec2(0.0, head),
            egui::vec2(BAR, band * bands),
        );
        for (i, [r, g, b]) in legend.bands.iter().enumerate() {
            let bottom = bar.bottom() - i as f32 * band;
            let own = Rect::from_min_max(
                egui::pos2(bar.left(), bottom - band),
                egui::pos2(bar.right(), bottom),
            );
            painter.rect_filled(own, 0.0, Color32::from_rgb(*r, *g, *b));
        }
        // Every label, or every second one when the bands are too low.
        let every = if band < line { 2 } else { 1 };
        for (i, label) in labels.into_iter().enumerate().step_by(every) {
            let y = bar.bottom() - i as f32 * band;
            painter.hline(bar.right()..=bar.right() + 4.0, y, Stroke::new(1.0, ink));
            let at = egui::pos2(bar.right() + 8.0, y - label.size().y / 2.0);
            painter.galley(at, label, ink);
        }
        self.legend_rect = Some(plate);
    }
}
