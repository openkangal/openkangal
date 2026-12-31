// SPDX-License-Identifier: AGPL-3.0-or-later
//! Overlays painted over the scene: highlighted sub-elements, measures,
//! threads, curves and the handles of the running command.

use super::*;
use kangal_core::export::dashes::Dashes;

/// The teeth of a curvature comb and the line through their tips.
pub(super) const COMB_TOOTH: Color32 = Color32::from_rgb(235, 150, 60);

/// The dash-dot pattern of an axis in model units (dash, gap, dot, gap), so it
/// looks the same on screen at any zoom.
pub(super) fn axis_pattern(scale: f64) -> [f64; 4] {
    [12.0 / scale, 3.0 / scale, 2.0 / scale, 3.0 / scale]
}

/// The dashes of a chain of segments (a circle's polyline) for a repeating
/// dash / gap pattern that runs on from one segment to the next, so a curve
/// of many short segments is dashed like a straight line.
pub(super) fn dashed_chain(segments: &[[DVec3; 2]], pattern: &[f64; 4]) -> Vec<[DVec3; 2]> {
    let mut walk = Dashes::new(pattern);
    let mut out = Vec::new();
    for &[a, b] in segments {
        let len = a.distance(b);
        let dir = (b - a) / len;
        let cuts = walk.whole(len).into_iter();
        out.extend(cuts.map(|cut| cut.map(|t| a + dir * t)));
    }
    out
}

/// The dashes of segment `a b` for a repeating dash / gap pattern.
pub(super) fn dashed(a: DVec3, b: DVec3, pattern: &[f64; 4]) -> Vec<[DVec3; 2]> {
    dashed_chain(&[[a, b]], pattern)
}

/// The colours of an overlay: its lines and points lie on the view, the text
/// of its labels is black on plates.
#[derive(Clone, Copy)]
struct OverlayInk {
    line: Color32,
    plate: Color32,
}

impl OverlayInk {
    fn measure(session: &Session) -> OverlayInk {
        OverlayInk {
            line: palette(session).measure,
            plate: MEASURE,
        }
    }

    fn selected(session: &Session) -> OverlayInk {
        let ink = selected_ink(session);
        OverlayInk {
            line: ink,
            plate: ink,
        }
    }
}

impl Viewport {
    /// Outlines a face, edge or vertex on top of the scene.
    fn paint_sub(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        shape: &Built,
        sub: SubRef,
        stroke: Stroke,
    ) {
        let segments = |edges: &[usize]| {
            let edges = edges.iter().filter_map(|&e| shape.solid.edges.get(e));
            for edge in edges.filter(|e| !e.seam) {
                let points = self.edge_points(session, center, edge);
                let at = |p: DVec3| self.cam.project(center, p).0;
                for w in points.windows(2) {
                    painter.line_segment([at(w[0]), at(w[1])], stroke);
                }
            }
        };
        match sub {
            SubRef::Vertex(v) => {
                let at = self.cam.project(center, shape.solid.vertices[v]).0;
                painter.circle_filled(at, stroke.width + 2.5, stroke.color);
            }
            SubRef::Edge(e) => segments(&[e]),
            SubRef::Face(f) => {
                let edges: Vec<usize> = shape.solid.faces[f]
                    .loops
                    .iter()
                    .flatten()
                    .map(|ce| ce.edge)
                    .collect();
                segments(&edges);
            }
        }
    }

    /// Selected faces, edges and vertices, and the element under the cursor.
    pub(super) fn paint_sub_overlays(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        hovered: Option<&Pick>,
    ) {
        // A body shown as a preview instead (an Edge Fillet, a Chamfer) has
        // other edges than the stored one: the picked edges stay listed in
        // the dialog's box, but are not drawn on the old shape.
        for shape in &session.cx.build.shapes {
            if session.preview_shows_instead(shape.feature) {
                continue;
            }
            for sub in selected_refs(session, shape) {
                if !matches!(sub, SubRef::Face(_)) {
                    self.paint_sub(
                        painter,
                        session,
                        center,
                        shape,
                        sub,
                        Stroke::new(2.5, selected_ink(session)),
                    );
                }
            }
        }
        if let Some(Pick::Sub(feature, sub)) = hovered {
            if let Some(shape) = session.cx.build.shape(*feature) {
                self.paint_sub(
                    painter,
                    session,
                    center,
                    shape,
                    *sub,
                    Stroke::new(2.0, preselected_ink(session)),
                );
            }
        }
        // A sketch line offered to a command (Shaft's Axis).
        if let Some(Pick::Element(sketch, id)) = hovered {
            let element = session.cx.doc.sketch(*sketch).and_then(|s| s.element(*id));
            if let (Some(e), Some(plane)) = (element, session.cx.sketch_plane(*sketch)) {
                for [a, b] in self.curve_segments(session, center, &plane, &e.curve) {
                    let a = self.cam.project(center, plane.point(a, 0.0)).0;
                    let b = self.cam.project(center, plane.point(b, 0.0)).0;
                    painter.line_segment([a, b], Stroke::new(2.5, preselected_ink(session)));
                }
            }
        }
    }

    /// What the running command asks to draw over the model
    /// (`Session::overlay`, Measure): its segments as dimension lines with
    /// end ticks, its points as dots, its labels on a plate. Nothing here is
    /// computed: the core describes it.
    pub(super) fn paint_command_overlay(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        let ink = OverlayInk::measure(session);
        self.paint_overlay(painter, session, center, &session.overlay(), ink);
        if let Some(blocks) = self.carry.preview() {
            self.paint_overlay(painter, session, center, blocks, ink);
        }
    }

    /// The labels of the kept measures (measure.md "Keep measure"): each shown
    /// one as Measure draws it while its dialog is open; a selected one in the
    /// selection colour.
    pub(super) fn paint_kept_measures(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        for (id, report) in session.kept_measures() {
            let shown = session
                .cx
                .doc
                .feature(*id)
                .is_some_and(|f| session.space_shows(f.hidden));
            // The dialog draws the measure being redefined.
            if !shown || session.editing() == Some(*id) {
                continue;
            }
            let ink = if session.cx.is_selected(*id) {
                OverlayInk::selected(session)
            } else {
                OverlayInk::measure(session)
            };
            self.paint_overlay(painter, session, center, &report.overlay, ink);
        }
    }

    /// The cosmetic threads (Thread/Tap, thread_tap.md): each shown one's
    /// helix and end circles, as the update placed them; a selected one in
    /// the selection colour. The dialog draws the thread being redefined.
    pub(super) fn paint_threads(&self, painter: &egui::Painter, session: &Session, center: Pos2) {
        for (id, thread) in &session.cx.build.threads {
            let shown = session.is_shown(*id) && session.is_shown(session.cx.build.home(*id));
            if !shown || session.editing() == Some(*id) {
                continue;
            }
            let ink = if session.cx.is_selected(*id) {
                selected_ink(session)
            } else {
                THREAD
            };
            let axis = Some((thread.origin, thread.direction));
            self.paint_curves(painter, session, center, (&thread.lines, axis), ink);
        }
        // The copies a pattern carried with the features it copied: shown
        // with their pattern and their thread.
        for copy in &session.cx.build.thread_copies {
            let shown = session.is_shown(copy.thread)
                && session.is_shown(copy.pattern)
                && session.is_shown(session.cx.build.home(copy.pattern));
            if !shown {
                continue;
            }
            let ink = if session.cx.is_selected(copy.thread) || session.cx.is_selected(copy.pattern)
            {
                selected_ink(session)
            } else {
                THREAD
            };
            let thread = &copy.geometry;
            let axis = Some((thread.origin, thread.direction));
            self.paint_curves(painter, session, center, (&thread.lines, axis), ink);
        }
    }

    /// Draws the segments of a cosmetic curve as thin lines in `ink`,
    /// dimmed where a solid is in front (tested at each segment's middle).
    /// With an axis they are pieces of circles and helices about it, drawn
    /// as round as they are looked at.
    fn paint_curves(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        (segments, axis): (&[[DVec3; 2]], Option<(DVec3, DVec3)>),
        ink: Color32,
    ) {
        let stroke = Stroke::new(1.2, ink);
        let dimmed = Stroke::new(1.0, ink.gamma_multiply(0.35));
        for [a, b] in segments {
            let hidden = self.point_hidden(session, center, a.lerp(*b, 0.5));
            let points = match axis {
                Some(axis) => self.turn_points(session, center, axis, [*a, *b]),
                None => vec![*a, *b],
            };
            for w in points.windows(2) {
                painter.line_segment(
                    [w[0], w[1]].map(|p| self.cam.project(center, p).0),
                    if hidden { dimmed } else { stroke },
                );
            }
        }
    }

    /// Draws an overlay of points, dimension lines and labels in `ink`.
    fn paint_overlay(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        overlay: &kangal_core::command::Overlay,
        OverlayInk { line: ink, plate }: OverlayInk,
    ) {
        if overlay.is_empty() {
            return;
        }
        self.paint_curves(painter, session, center, (&overlay.curves, None), THREAD);
        // Where a solid is in front, the line is dashed and dimmed: the
        // annotation stays on top, the depth stays readable.
        let dim = ink.gamma_multiply(0.45);
        let stroke = Stroke::new(1.6, ink);
        let dimmed = Stroke::new(1.6, dim);
        let at = |p: DVec3| self.cam.project(center, p).0;
        // A surface analysis: its triangles far to near, so the near ones
        // cover the far ones. Those of a body are in the scene already
        // (coloured.rs).
        let in_scene = self.gpu.is_some() && session.preview_replaces().is_some();
        if !overlay.shaded.is_empty() && !in_scene {
            let mut tris: Vec<(f64, [Pos2; 3], [Color32; 3])> = overlay
                .shaded
                .iter()
                .map(|(p, c)| {
                    let q = p.map(|x| self.cam.project(center, x));
                    let colour = c.map(|[r, g, b]| Color32::from_rgba_unmultiplied(r, g, b, 220));
                    (
                        (q[0].1 + q[1].1 + q[2].1) / 3.0,
                        [q[0].0, q[1].0, q[2].0],
                        colour,
                    )
                })
                .collect();
            tris.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut mesh = egui::epaint::Mesh::default();
            for (_, p, c) in tris {
                let i = mesh.vertices.len() as u32;
                for k in 0..3 {
                    mesh.colored_vertex(p[k], c[k]);
                }
                mesh.add_triangle(i, i + 1, i + 2);
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        for (seg, c) in &overlay.coloured {
            let colour = Color32::from_rgb(c[0], c[1], c[2]);
            painter.line_segment([at(seg[0]), at(seg[1])], Stroke::new(1.4, colour));
        }
        for [a3, b3] in &overlay.lines {
            let (a, b) = (at(*a3), at(*b3));
            // Sample the segment; runs of equal visibility share a style.
            let hidden: Vec<bool> = (0..=MEASURE_SAMPLES)
                .map(|i| {
                    let t = i as f64 / MEASURE_SAMPLES as f64;
                    self.point_hidden(session, center, a3.lerp(*b3, t))
                })
                .collect();
            let mut start = 0;
            for i in 1..=MEASURE_SAMPLES {
                if i == MEASURE_SAMPLES || hidden[i] != hidden[start] {
                    let t = |k: usize| a3.lerp(*b3, k as f64 / MEASURE_SAMPLES as f64);
                    let (from, to) = (at(t(start)), at(t(i)));
                    if hidden[start] {
                        painter.extend(crate::dashes::shapes(&[from, to], &[5.0, 4.0], dimmed));
                    } else {
                        painter.line_segment([from, to], stroke);
                    }
                    start = i;
                }
            }
            let d = b - a;
            if d.length() > 1.0 {
                let n = egui::vec2(-d.y, d.x).normalized() * 6.0;
                for (p, hid) in [(a, hidden[0]), (b, hidden[MEASURE_SAMPLES])] {
                    painter.line_segment([p - n, p + n], if hid { dimmed } else { stroke });
                }
            }
        }
        for p3 in &overlay.points {
            let p = at(*p3);
            let colour = if self.point_hidden(session, center, *p3) {
                dim
            } else {
                ink
            };
            painter.circle_filled(p, 4.0, colour);
            painter.circle_stroke(p, 4.0, Stroke::new(1.0, Color32::BLACK));
        }
        // Points the command takes clicks on (a pattern's instances): a
        // ring around each; a removed instance has the ring alone.
        for p3 in &overlay.handles {
            painter.circle_stroke(at(*p3), HANDLE_RADIUS, Stroke::new(1.4, ink));
        }
        for (p, text) in &overlay.labels {
            let p = at(*p) + egui::vec2(8.0, -8.0);
            let galley = painter.layout_no_wrap(
                session.said(text),
                egui::FontId::proportional(13.0),
                Color32::BLACK,
            );
            let rect = Rect::from_min_size(p - egui::vec2(0.0, galley.size().y), galley.size())
                .expand2(egui::vec2(5.0, 2.0));
            painter.rect_filled(rect, 3.0, plate);
            painter.rect_stroke(
                rect,
                3.0,
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            painter.galley(rect.min + egui::vec2(5.0, 2.0), galley, Color32::BLACK);
        }
    }
}
