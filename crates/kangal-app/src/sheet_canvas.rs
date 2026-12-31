// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheet canvas (docs/design/drafting.md §4): what the central area shows
//! instead of the 3D view while a drawing is active.
//!
//! It paints the active sheet (`Session::drawing_sheet`) as paper on a grey
//! background with egui painter strokes: ISO 128 dash patterns scaled with
//! the zoom, arcs and circles cut into chords no further than a quarter
//! pixel from the curve, hatch lines clipped to their areas, solid areas as
//! one-pixel scan lines, and text turned about its anchor.
//!
//! Navigation: drag with the middle button to pan, the wheel
//! zooms about the cursor, Fit All In (or a new paper size) shows the whole
//! sheet. The stroke under the cursor is pre-highlighted; a click selects
//! the view whose frame is under it (or clears the selection), and dragging
//! a view moves it. The canvas only reports these to the session
//! (`drawing_click`, `drawing_pick`, `drawing_move_view`,
//! `drawing_move_end`), and gives the cursor to `drawing_hover` while a
//! command takes sheet points.

use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, Sense, Shape, Vec2};
use kangal_core::drawing_display::SheetView;
use kangal_core::drawing_pointer::smallest_at;
use kangal_core::export::sheet2d;
use kangal_core::kernel::draw2d::{Anchor, Pen, Prim, Sheet, Stroke};
use kangal_core::session::Session;
use kangal_core::DVec2;

/// How close the cursor must come to a stroke to highlight it, in pixels.
const PICK_PX: f64 = 5.0;
/// The largest gap between a curve and its chords, in pixels.
const SAG_PX: f64 = 0.25;
/// A dash pattern shorter than this on screen is drawn continuous.
const MIN_PATTERN_PX: f32 = 4.0;
/// Text smaller than this on screen is not drawn.
const MIN_TEXT_PX: f32 = 2.0;
/// The cap height of the interface font as a fraction of its size.
const UI_CAP_HEIGHT: f64 = 0.7;
/// Zoom limits, pixels per millimetre.
const MIN_ZOOM: f64 = 0.02;
const MAX_ZOOM: f64 = 400.0;

/// `zoom` within the limits; `fallback` when it is not a finite number
/// (`f64::clamp` lets NaN through).
fn limited_zoom(zoom: f64, fallback: f64) -> f64 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        fallback
    }
}
/// The share of the area the paper takes after Fit All In.
const FIT_MARGIN: f64 = 0.92;

const BACKGROUND: Color32 = Color32::from_gray(96);
const SHADOW: Color32 = Color32::from_gray(48);
const PAPER: Color32 = Color32::WHITE;
/// The pre-highlight and selection colour.
const HIGHLIGHT: Color32 = Color32::from_rgb(255, 128, 0);
const VIEW_FRAME: Color32 = Color32::from_rgb(110, 140, 200);

/// What the user did on the canvas this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasEvents {
    /// A click (or the start of a drag): on a view, or on no view.
    pub pick: Option<Option<usize>>,
    /// A view dragged by this step, in millimetres.
    pub moved: Option<(usize, DVec2)>,
    /// A view drag ended.
    pub move_end: bool,
    /// Where the click was, in sheet millimetres.
    pub point: Option<DVec2>,
    /// Where the cursor is over the canvas, in sheet millimetres.
    pub hover: Option<DVec2>,
    /// A double-click on a view or a thing on the sheet: edit it.
    pub edit: Option<usize>,
}

/// The canvas's own state: where it looks and what is under the cursor.
#[derive(Debug)]
pub struct SheetCanvas {
    /// The sheet point at the centre of the area.
    center: DVec2,
    /// Pixels per millimetre; 0 until the first fit.
    zoom: f64,
    /// The paper size last fitted.
    fitted: Option<DVec2>,
    fit_asked: bool,
    rect: Rect,
    hover: Option<usize>,
    drag: Option<usize>,
    /// How far the pieces of an arc may stand off it, points: by the
    /// Smoothness of the view.
    sag: f64,
}

impl Default for SheetCanvas {
    fn default() -> Self {
        SheetCanvas {
            center: DVec2::ZERO,
            zoom: 0.0,
            fitted: None,
            fit_asked: false,
            rect: Rect::NOTHING,
            hover: None,
            drag: None,
            sag: SAG_PX,
        }
    }
}

fn colour(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Pieces of `path` that a dash pattern (`on, off, on, off ...` in pixels)
/// keeps, walking along it from its start.
fn dashed(path: &[Pos2], pattern: &[f32]) -> Vec<Vec<Pos2>> {
    let total: f32 = pattern.iter().sum();
    if pattern.is_empty() || total < MIN_PATTERN_PX {
        return vec![path.to_vec()];
    }
    // Dots of the chain lines stay visible: at least a pixel.
    let wide = |(k, p): (usize, &f32)| f64::from(if k % 2 == 0 { p.max(1.0) } else { *p });
    let pattern: Vec<f64> = pattern.iter().enumerate().map(wide).collect();
    crate::dashes::joined(path, &pattern)
}

impl SheetCanvas {
    /// Shows the whole sheet on the next frame (Fit All In).
    pub fn fit(&mut self) {
        self.fit_asked = true;
    }

    /// The area the canvas took last frame.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    fn to_screen(&self, p: DVec2) -> Pos2 {
        let c = self.rect.center();
        Pos2::new(
            c.x + ((p.x - self.center.x) * self.zoom) as f32,
            c.y - ((p.y - self.center.y) * self.zoom) as f32,
        )
    }

    fn to_sheet(&self, p: Pos2) -> DVec2 {
        let c = self.rect.center();
        let at = self.center
            + DVec2::new((p.x - c.x) as f64, (c.y - p.y) as f64) / self.zoom.max(MIN_ZOOM);
        // A degenerate area (NaN size before the first layout) maps to the
        // view centre rather than spreading NaN into picks and edits.
        if at.is_finite() {
            at
        } else {
            self.center
        }
    }

    fn fit_now(&mut self, size: DVec2) {
        let (w, h) = (self.rect.width() as f64, self.rect.height() as f64);
        // The margin is part of the limit: never below the smallest zoom.
        self.zoom = limited_zoom(
            (w / size.x).min(h / size.y) * FIT_MARGIN,
            self.zoom.max(MIN_ZOOM),
        );
        self.center = size / 2.0;
        self.fitted = Some(size);
        self.fit_asked = false;
    }

    /// The paths a line-like primitive draws, in pixels, closed paths with
    /// their first point repeated.
    fn paths(&self, prim: &Prim) -> Vec<Vec<Pos2>> {
        let arc = |center: DVec2, radius: f64, start: f64, sweep: f64| {
            let n = sheet2d::arc_segments(radius * self.zoom, sweep, self.sag);
            sheet2d::arc_points(center, radius, start, sweep, n)
                .into_iter()
                .map(|p| self.to_screen(p))
                .collect::<Vec<_>>()
        };
        match prim {
            Prim::Line { a, b } => vec![vec![self.to_screen(*a), self.to_screen(*b)]],
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => vec![arc(*center, *radius, *start, sheet2d::sweep(*start, *end))],
            Prim::Circle { center, radius } => {
                vec![arc(*center, *radius, 0.0, std::f64::consts::TAU)]
            }
            Prim::Polyline { points, closed } => {
                let mut path: Vec<Pos2> = points.iter().map(|p| self.to_screen(*p)).collect();
                if *closed && path.len() > 2 {
                    path.push(path[0]);
                }
                vec![path]
            }
            Prim::Text { .. } | Prim::Area { .. } => Vec::new(),
        }
    }

    fn width_px(&self, pen: &Pen) -> f32 {
        ((pen.width * self.zoom) as f32).max(1.0)
    }

    fn paint(&self, painter: &egui::Painter, stroke: &Stroke, color: Color32, extra: f32) {
        let pen = &stroke.pen;
        let width = self.width_px(pen) + extra;
        let line = egui::Stroke::new(width, color);
        match &stroke.prim {
            Prim::Area { loops, pattern } => {
                let lines = match pattern {
                    Some((angle, spacing)) => sheet2d::hatch_lines(loops, *angle, *spacing),
                    // Solid: scan lines one pixel apart.
                    None => sheet2d::hatch_lines(loops, 0.0, 1.0 / self.zoom.max(MIN_ZOOM)),
                };
                let line = if pattern.is_some() {
                    line
                } else {
                    egui::Stroke::new(1.0 + extra, color)
                };
                for (a, b) in lines {
                    painter.line_segment([self.to_screen(a), self.to_screen(b)], line);
                }
            }
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => self.text(painter, *at, *height, *angle, *anchor, text, color),
            prim => {
                let pattern: Vec<f32> = sheet2d::dash_pattern(pen.line, pen.width)
                    .iter()
                    .map(|d| (d * self.zoom) as f32)
                    .collect();
                for path in self.paths(prim) {
                    for piece in dashed(&path, &pattern) {
                        painter.add(Shape::line(piece, line));
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        painter: &egui::Painter,
        at: DVec2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: &str,
        color: Color32,
    ) {
        let size = (height * self.zoom / UI_CAP_HEIGHT) as f32;
        if size < MIN_TEXT_PX || text.is_empty() {
            return;
        }
        let galley =
            painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), color);
        // The baseline of the first row, from the galley's top.
        let ascent = galley
            .rows
            .first()
            .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(size * 0.8);
        let width = galley.size().x as f64 / self.zoom;
        let origin = self.to_screen(sheet2d::text_origin(at, height, angle, anchor, width));
        // Screen angles turn clockwise (y down).
        let turn = -angle as f32;
        let top_left = origin + egui::emath::Rot2::from_angle(turn) * Vec2::new(0.0, -ascent);
        painter.add(egui::epaint::TextShape::new(top_left, galley, color).with_angle(turn));
    }

    /// The stroke nearest `p` within the pick distance.
    fn stroke_at(&self, sheet: &Sheet, p: DVec2) -> Option<usize> {
        let reach = PICK_PX / self.zoom.max(MIN_ZOOM);
        sheet
            .strokes
            .iter()
            .enumerate()
            .map(|(i, s)| (i, sheet2d::distance(&s.prim, p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Shows `sheet` in all the space left in `ui`, with the frames of
    /// `views` (`selected` highlighted), and returns what the user did.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        sheet: &Sheet,
        views: &[SheetView],
        selected: Option<usize>,
    ) -> CanvasEvents {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.rect = rect;
        let size = if sheet.size.x > 0.0 && sheet.size.y > 0.0 {
            sheet.size
        } else {
            DVec2::new(297.0, 210.0)
        };
        if rect.width() >= 1.0
            && rect.height() >= 1.0
            && (self.fit_asked || self.fitted != Some(size) || self.zoom <= 0.0)
        {
            self.fit_now(size);
        }

        // Navigation: middle drag pans, the wheel zooms about the cursor.
        if resp.dragged_by(PointerButton::Middle) {
            let d = resp.drag_delta();
            let step = DVec2::new(d.x as f64, -d.y as f64) / self.zoom.max(MIN_ZOOM);
            if step.is_finite() {
                self.center -= step;
            }
        }
        let pointer = resp.hover_pos();
        if let Some(p) = pointer {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 && scroll.is_finite() {
                let before = self.to_sheet(p);
                let zoomed = limited_zoom(
                    self.zoom.max(MIN_ZOOM) * (scroll as f64 * 0.0025).exp(),
                    self.zoom,
                );
                let moved = before - {
                    self.zoom = zoomed;
                    self.to_sheet(p)
                };
                if moved.is_finite() {
                    self.center += moved;
                }
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        let paper = Rect::from_two_pos(self.to_screen(DVec2::ZERO), self.to_screen(size));
        painter.rect_filled(paper.translate(Vec2::splat(4.0)), 0.0, SHADOW);
        painter.rect_filled(paper, 0.0, PAPER);
        for s in &sheet.strokes {
            self.paint(&painter, s, colour(s.pen.color), 0.0);
        }

        let at = pointer.map(|p| self.to_sheet(p));
        self.hover = match (at, self.drag) {
            (Some(p), None) => self.stroke_at(sheet, p),
            _ => None,
        };
        if let Some(s) = self.hover.and_then(|i| sheet.strokes.get(i)) {
            self.paint(&painter, s, HIGHLIGHT, 1.5);
        }
        for (i, v) in views.iter().enumerate() {
            let r = Rect::from_two_pos(self.to_screen(v.min), self.to_screen(v.max));
            let path = vec![
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            if Some(i) == selected {
                painter.add(Shape::line(path, egui::Stroke::new(1.5, HIGHLIGHT)));
            } else if v.framed {
                for piece in dashed(&path, &[6.0, 4.0]) {
                    painter.add(Shape::line(piece, egui::Stroke::new(1.0, VIEW_FRAME)));
                }
            }
        }

        // Picking and moving views.
        let mut events = CanvasEvents {
            hover: at,
            ..CanvasEvents::default()
        };
        if resp.clicked() {
            events.pick = Some(at.and_then(|p| smallest_at(views, p)));
            events.point = at;
        }
        if resp.double_clicked() {
            events.edit = at.and_then(|p| smallest_at(views, p));
        }
        if resp.drag_started_by(PointerButton::Primary) {
            let start = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| self.to_sheet(p))
                .or(at);
            self.drag = start.and_then(|p| smallest_at(views, p));
            if let Some(v) = self.drag {
                events.pick = Some(Some(v));
            }
        }
        if let Some(v) = self.drag {
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                if d != Vec2::ZERO {
                    events.moved = Some((
                        v,
                        DVec2::new(d.x as f64, -d.y as f64) / self.zoom.max(MIN_ZOOM),
                    ));
                }
            }
            if resp.drag_stopped() {
                self.drag = None;
                events.move_end = true;
            }
        }
        events
    }
}

/// The canvas in the central area for the active drawing: shows the sheet,
/// answers Fit All In, and reports the user's picks and drags.
pub fn show_for_session(
    canvas: &mut SheetCanvas,
    ui: &mut egui::Ui,
    session: &mut Session,
    sheet: &Sheet,
) {
    let pixels = f64::from(ui.ctx().pixels_per_point());
    canvas.sag = (session.cx.view.curve_pixels() / pixels).min(SAG_PX);
    // The 3D view is not shown: its camera requests are the canvas's.
    for request in std::mem::take(&mut session.cx.view_requests) {
        if matches!(request, kangal_core::command::ViewRequest::FitAll) {
            canvas.fit();
        }
    }
    let views = session.drawing_views();
    let selected = session.drawing_selected_view();
    let events = canvas.show(ui, sheet, &views, selected);
    // A command that takes points on the sheet follows the cursor (a
    // dimension being placed is previewed where it would go).
    if let Some(p) = events.hover {
        session.drawing_hover(p);
    }
    if let Some(p) = events.point {
        session.drawing_click(p);
    } else if let Some(pick) = events.pick {
        session.drawing_pick(pick);
    }
    if let Some((view, by)) = events.moved {
        session.drawing_move_view(view, by);
    }
    if events.move_end {
        session.drawing_move_end();
    }
    if let Some(index) = events.edit {
        session.drawing_edit(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_stays_inside_its_limits_and_finite() {
        for z in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(limited_zoom(z, 3.0), 3.0);
        }
        assert_eq!(limited_zoom(0.0, 3.0), MIN_ZOOM);
        assert_eq!(limited_zoom(1e9, 3.0), MAX_ZOOM);
        assert_eq!(limited_zoom(2.0, 3.0), 2.0);
    }

    #[test]
    fn a_fit_never_goes_below_the_smallest_zoom() {
        let mut c = SheetCanvas::default();
        // A huge sheet in a small area: the margin must not push under MIN.
        c.rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.0, 10.0));
        c.fit_now(DVec2::new(1e6, 1e6));
        assert!(c.zoom >= MIN_ZOOM, "{}", c.zoom);
        // A NaN area leaves a usable zoom.
        c.rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(f32::NAN, 10.0));
        c.fit_now(DVec2::new(297.0, 210.0));
        assert!(c.zoom.is_finite() && c.zoom >= MIN_ZOOM);
        // The conversion never divides by zero.
        c.zoom = 0.0;
        assert!(c.to_sheet(Pos2::new(5.0, 5.0)).is_finite());
    }

    #[test]
    fn dashes_follow_the_pattern_along_a_path() {
        let path = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
        ];
        let pieces = dashed(&path, &[4.0, 2.0]);
        // 0-4, 6-10, then round the corner 2..6 and 8..10 down the side.
        assert_eq!(pieces.len(), 4);
        assert_eq!(pieces[0], vec![Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0)]);
        assert_eq!(pieces[1].first(), Some(&Pos2::new(6.0, 0.0)));
        assert_eq!(pieces[2].last(), Some(&Pos2::new(10.0, 6.0)));
        // Too fine to see: continuous.
        assert_eq!(dashed(&path, &[1.0, 1.0]).len(), 1);
    }
}
