// SPDX-License-Identifier: AGPL-3.0-or-later
//! Painting one picture of the view: background, grid, scene and what lies
//! over it. Several views and the magnifier are painted by the same code
//! (docs/design/view-display.md).

use super::*;
use kangal_core::command::Symbol;

/// What the pointer means to the picture being painted.
pub(super) struct Seen<'a> {
    pub hover: Option<Pos2>,
    pub hovered: Option<&'a Pick>,
    pub symbols: &'a [Symbol],
    pub symbol: Option<FeatureId>,
    pub compass: Option<CompassHandle>,
    /// The picture the GPU draws it in.
    pub slot: usize,
    /// The view being worked in: with compass, trap and rotation disc.
    pub active: bool,
}

impl Seen<'_> {
    /// A picture the pointer has nothing to do with.
    pub fn nothing(slot: usize) -> Seen<'static> {
        Seen {
            hover: None,
            hovered: None,
            symbols: &[],
            symbol: None,
            compass: None,
            slot,
            active: false,
        }
    }
}

impl Viewport {
    /// Paints the model as `cam` sees it into `rect`.
    pub(super) fn paint_view(&mut self, ui: &egui::Ui, session: &mut Session, seen: &Seen) {
        let rect = self.rect;
        let painter = ui.painter_at(rect);
        self.pixels = ui.ctx().pixels_per_point();
        let (center, cam, hover) = (rect.center(), self.cam, seen.hover);
        let sketch_plane = session
            .cx
            .active_sketch
            .and_then(|s| session.cx.sketch_plane(s));
        let on_plane = |pos: Pos2| {
            let plane = sketch_plane?;
            Some(plane.project(plane.intersect(&cam.ray(center, pos))?))
        };
        let tol = SNAP_RADIUS / self.cam.scale;

        // ---- background -----------------------------------------------------------
        let mut bg = egui::Mesh::default();
        let [top, bottom] = background(session);
        bg.colored_vertex(rect.left_top(), top);
        bg.colored_vertex(rect.right_top(), top);
        bg.colored_vertex(rect.right_bottom(), bottom);
        bg.colored_vertex(rect.left_bottom(), bottom);
        bg.add_triangle(0, 1, 2);
        bg.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(bg));

        // ---- sketcher grid --------------------------------------------------------
        let line3 = |a: DVec3, b: DVec3| {
            cam.segment(center, a, b)
                .unwrap_or([Pos2::ZERO, Pos2::ZERO])
        };
        if let Some(plane) = sketch_plane.filter(|_| session.cx.grid.display) {
            // The configured grid (primary spacing and graduations), with
            // the lines thinned out when they would be denser than a few pixels.
            // Snapping keeps the configured step whatever is drawn.
            let grid = session.cx.grid;
            let step = grid.drawn_step(self.cam.scale);
            let per_major = (grid.primary / step).round().max(1.0) as i64;
            let o = plane.project(self.cam.target);
            let half = (rect.width().max(rect.height()) as f64 / self.cam.scale / step)
                .ceil()
                .min(400.0) as i64;
            let (ox, oy) = ((o.x / step).round() as i64, (o.y / step).round() as i64);
            let ext = half as f64 * step;
            for i in -half..=half {
                let (gx, gy) = ((ox + i) as f64 * step, (oy + i) as f64 * step);
                let pal = palette(session);
                let [gr, gg, gb] = pal.grid;
                let major = |k: i64| {
                    let a = if k % per_major == 0 {
                        pal.grid_alpha.0
                    } else {
                        pal.grid_alpha.1
                    };
                    Color32::from_rgba_unmultiplied(gr, gg, gb, a)
                };
                let (cx, cy) = (ox as f64 * step, oy as f64 * step);
                let sx = Stroke::new(1.0, major(ox + i));
                let sy = Stroke::new(1.0, major(oy + i));
                painter.line_segment(
                    line3(
                        plane.point(DVec2::new(gx, cy - ext), 0.0),
                        plane.point(DVec2::new(gx, cy + ext), 0.0),
                    ),
                    sx,
                );
                painter.line_segment(
                    line3(
                        plane.point(DVec2::new(cx - ext, gy), 0.0),
                        plane.point(DVec2::new(cx + ext, gy), 0.0),
                    ),
                    sy,
                );
            }
        }
        if let Some(plane) = sketch_plane {
            let axis = Stroke::new(1.5, palette(session).sketch_axis);
            let far = 1.0e5;
            painter.line_segment(
                line3(
                    plane.point(DVec2::new(-far, 0.0), 0.0),
                    plane.point(DVec2::new(far, 0.0), 0.0),
                ),
                axis,
            );
            painter.line_segment(
                line3(
                    plane.point(DVec2::new(0.0, -far), 0.0),
                    plane.point(DVec2::new(0.0, far), 0.0),
                ),
                axis,
            );
        }

        self.paint_sketch_plane(&painter, session, center);

        // ---- the scene ------------------------------------------------------------
        if self.gpu.is_some() {
            let ppp = ui.ctx().pixels_per_point();
            self.paint_scene_gpu(&painter, session, rect, ppp, seen.slot);
            self.paint_active_sketch(&painter, session, center);
        } else {
            if self.paint_scene_cpu(&painter, session, center) {
                session.display_failed("note_view_plainer");
            }
            self.paint_active_sketch(&painter, session, center);
        }

        self.paint_origin_overlay(&painter, session, center, seen.hovered);
        self.paint_point_bodies(&painter, session, center);
        self.paint_sub_overlays(&painter, session, center, seen.hovered);
        self.paint_reference_elements(&painter, session, center, seen.hovered, hover);
        self.paint_frames(&painter, session, center, seen.hovered, hover);
        self.paint_sketch_overlay(&painter, session, center);
        self.paint_kept_measures(&painter, session, center);
        self.paint_part_notes(&painter, session, center);
        self.paint_unloaded(&painter, session, center);
        self.paint_threads(&painter, session, center);
        self.paint_command_overlay(&painter, session, center);
        if seen.active {
            self.paint_grips(&painter, session, center, hover);
        }
        self.paint_symbols(&painter, session, center, seen.symbols, seen.symbol);
        self.legend_rect = None;
        if let Some(legend) = &session.overlay().legend {
            self.paint_legend(&painter, rect, legend, session.number_format().style);
        }

        // ---- sketcher overlay: rubber band and snap marker ------------------------
        if let Some(plane) = sketch_plane {
            let rubber = Stroke::new(2.0, selected_ink(session));
            let rubber_line = session.rubber();
            let pieces =
                (rubber_line.iter()).flat_map(|e| self.curve_segments(session, center, &plane, e));
            for [a, b] in pieces {
                painter.line_segment(line3(plane.point(a, 0.0), plane.point(b, 0.0)), rubber);
            }
            if let (true, Some(p)) = (session.request().point, hover.and_then(on_plane)) {
                // A ring on an existing point, a small cross on a grid
                // intersection. (The values are in the value bar.)
                use kangal_core::session_projection::SnapTarget;
                let (snapped, target) = session.snap_hit(p, tol);
                for (a, b) in session.line_up_marks(p, tol) {
                    let [a, b] = [a, b].map(|q| self.cam.project(center, plane.point(q, 0.0)).0);
                    let line = Stroke::new(1.0, Color32::from_rgb(80, 220, 255));
                    painter.extend(crate::dashes::shapes(&[a, b], &[6.0, 4.0], line));
                }
                // The constraints SmartPick would add here.
                let at = self.cam.project(center, plane.point(snapped, 0.0)).0;
                sketcher::paint_hints(&painter, session, at, Color32::from_rgb(80, 220, 255));
                if snapped != p || target.is_geometry() {
                    let at = self.cam.project(center, plane.point(snapped, 0.0)).0;
                    let stroke = Stroke::new(1.5, Color32::from_rgb(80, 220, 255));
                    match target {
                        SnapTarget::Sketch(_) => {
                            painter.circle_stroke(at, 5.0, stroke);
                        }
                        SnapTarget::Curve(_) => {
                            painter.circle_filled(at, 3.0, stroke.color);
                        }
                        SnapTarget::Corner(_) => {
                            let r = egui::vec2(5.0, 5.0);
                            painter.rect_stroke(
                                Rect::from_min_max(at - r, at + r),
                                0.0,
                                Stroke::new(1.5, sketcher::PROJECTED),
                                egui::StrokeKind::Middle,
                            );
                        }
                        // A triangle: the middle of an edge or a centre.
                        SnapTarget::Middle(_) | SnapTarget::Half(_) => {
                            let r = egui::vec2(6.0, 5.0);
                            painter.add(egui::Shape::closed_line(
                                vec![
                                    at - egui::vec2(0.0, 6.0),
                                    at + r,
                                    at + egui::vec2(-r.x, r.y),
                                ],
                                Stroke::new(1.5, sketcher::PROJECTED),
                            ));
                        }
                        SnapTarget::Edge(_) => {
                            painter.circle_filled(at, 3.0, sketcher::PROJECTED);
                            painter.circle_stroke(at, 6.0, Stroke::new(1.5, sketcher::PROJECTED));
                        }
                        SnapTarget::Grid | SnapTarget::None => {
                            let r = egui::vec2(4.0, 0.0);
                            painter.line_segment([at - r, at + r], stroke);
                            painter.line_segment([at - r.yx(), at + r.yx()], stroke);
                        }
                    }
                }
            }
        }

        if !seen.active {
            return;
        }
        if session.cx.view.frame_time {
            let ms = ui.input(|i| i.unstable_dt) * 1000.0;
            painter.text(
                rect.left_bottom() + egui::vec2(10.0, -10.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{ms:.1} ms"),
                egui::FontId::monospace(12.0),
                palette(session).compass,
            );
        }
        self.paint_trap(&painter, session, hover);
        self.paint_rotation_disc(&painter, rect, selected_ink(session));
        self.paint_compass(
            &painter,
            self.compass_drag.or(seen.compass),
            palette(session).compass,
            selected_ink(session),
        );
    }
}
