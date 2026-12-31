// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reference elements in the 3D view (docs/design/features.md §16): points
//! as a cross, lines with end marks, planes as a frame sized to the part,
//! each in its graphic properties, with its name beside the cursor while it
//! is under it. The core says what to draw (`Visible::elements`); this
//! draws it over the scene, depth-tested against the solids like any other
//! wireframe (a point is hidden behind a face, a line or a plane's outline
//! is cut where a face hides it), and picks it. A selected or
//! pre-highlighted element stays visible through solids.

use super::{
    dist_to_segment, line_styles, pick_radius, preselected_ink, selected_ink, Pick, Viewport, WIRE,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Stroke};
use kangal_core::doc::FeatureId;
use kangal_core::graphics::{LineType, LineWidth};
use kangal_core::kernel::brep::BodyKind;
use kangal_core::reference::Resolved;
use kangal_core::session::{Session, ShownElement, Visible};
use kangal_core::DVec3;

/// Half the size of a point's cross, in screen points.
const CROSS: f32 = 5.0;
/// Half the length of a line's end marks, in screen points.
const TICK: f32 = 3.5;

/// The model segments that draw `e` (a point: one of no length).
pub(super) fn element_segments(e: &ShownElement) -> Vec<[DVec3; 2]> {
    match (e.geometry, e.corners) {
        (Resolved::Point(p), _) => vec![[p, p]],
        (Resolved::Line { start, end }, _) => vec![[start, end]],
        (Resolved::Plane(_), Some(c)) => (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect(),
        (Resolved::Plane(_), None) => Vec::new(),
        // Drawn and picked with the origin's arrows (origin.rs).
        (Resolved::Frame { .. }, _) => Vec::new(),
    }
}

/// `a`..`b` cut into the dashes of `line_type` (screen points).
fn dashes(a: Pos2, b: Pos2, line_type: LineType) -> Vec<[Pos2; 2]> {
    let (on, off) = match line_type {
        LineType::Solid => return vec![[a, b]],
        LineType::Dashed => (7.0, 4.0),
        LineType::Dotted => (1.5, 3.0),
    };
    if a.distance(b) <= f32::EPSILON {
        return vec![[a, b]];
    }
    crate::dashes::straight(&[a, b], &[on, off])
}

impl Viewport {
    fn screen(&self, center: Pos2, p: DVec3) -> Pos2 {
        self.cam.project(center, p).0
    }

    /// Draws the shown reference elements; the one under the cursor is
    /// pre-highlighted and named.
    pub(super) fn paint_reference_elements(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        hovered: Option<&Pick>,
        cursor: Option<Pos2>,
    ) {
        let shown = session.visible();
        for e in &shown.elements {
            let hot = hovered == Some(&Pick::Feature(e.id));
            let color = if session.cx.is_selected(e.id)
                || session
                    .cx
                    .held
                    .contains(&kangal_core::command::SelItem::Feature(e.id))
            {
                selected_ink(session)
            } else if hot {
                preselected_ink(session)
            } else {
                e.look
                    .color
                    .map_or(super::palette(session).element, |[r, g, b]| {
                        Color32::from_rgb(r, g, b)
                    })
            };
            let width = match e.look.width {
                LineWidth::Thin => 1.0,
                LineWidth::Medium => 1.5,
                LineWidth::Thick => 2.5,
            };
            let stroke = Stroke::new(if hot { width + 1.0 } else { width }, color);
            let lit = color == selected_ink(session) || hot;
            // The pieces of a model segment to draw: all of it when lit.
            let pieces = |a: DVec3, b: DVec3| {
                if lit {
                    vec![[a, b]]
                } else {
                    self.visible_pieces(session, center, a, b)
                }
            };
            match e.geometry {
                Resolved::Point(p) => {
                    if !lit && self.occluded(session, center, p) {
                        continue;
                    }
                    let c = self.screen(center, p);
                    let d = CROSS;
                    painter.line_segment([c + egui::vec2(-d, 0.0), c + egui::vec2(d, 0.0)], stroke);
                    painter.line_segment([c + egui::vec2(0.0, -d), c + egui::vec2(0.0, d)], stroke);
                }
                Resolved::Line { start, end } => {
                    let (a, b) = (self.screen(center, start), self.screen(center, end));
                    for [p, q] in pieces(start, end) {
                        let (p, q) = (self.screen(center, p), self.screen(center, q));
                        for seg in dashes(p, q, e.look.line_type) {
                            painter.line_segment(seg, stroke);
                        }
                    }
                    // End marks across the line, where its end is seen.
                    let along = (b - a).normalized();
                    let across = egui::vec2(-along.y, along.x) * TICK;
                    for (q, q3) in [(a, start), (b, end)] {
                        if lit || !self.occluded(session, center, q3) {
                            painter.line_segment([q - across, q + across], stroke);
                        }
                    }
                }
                Resolved::Frame { .. } => {}
                Resolved::Plane(_) => {
                    for [a, b] in element_segments(e) {
                        for [p, q] in pieces(a, b) {
                            let (p, q) = (self.screen(center, p), self.screen(center, q));
                            for seg in dashes(p, q, e.look.line_type) {
                                painter.line_segment(seg, stroke);
                            }
                        }
                    }
                }
            }
            if let (true, Some(at)) = (hot, cursor) {
                let name = session.cx.doc.feature(e.id).map_or("", |f| f.name.as_str());
                painter.text(
                    at + egui::vec2(12.0, -12.0),
                    Align2::LEFT_BOTTOM,
                    name,
                    FontId::proportional(13.0),
                    preselected_ink(session),
                );
            }
        }
    }

    /// The points of point bodies (an Extract of vertices, open-bodies.md):
    /// a cross at each, like a reference point, in the colour of open
    /// bodies' wireframe, hidden where a face lies in front. They are picked
    /// as vertices of their body (`pick`); the one under the cursor is
    /// outlined by `paint_sub_overlays`.
    pub(super) fn paint_point_bodies(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        let shown = session.visible();
        for (shape, line) in shown.solids.iter().zip(&shown.solid_lines) {
            if shape.solid.kind() != Some(BodyKind::Point) {
                continue;
            }
            let lit = session.cx.is_selected(shape.feature)
                || session
                    .cx
                    .held
                    .contains(&kangal_core::command::SelItem::Feature(shape.feature));
            let stroke = Stroke::new(
                1.5,
                if lit {
                    selected_ink(session)
                } else {
                    line_styles::color(line, WIRE)
                },
            );
            for &p in &shape.solid.vertices {
                if !lit && self.occluded(session, center, p) {
                    continue;
                }
                let c = self.screen(center, p);
                let d = CROSS;
                painter.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
                painter.line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
            }
        }
    }

    /// The reference element under the cursor: a point or a line (or a
    /// plane's frame) within the pick radius; with `inside`, also a plane
    /// whose frame holds the cursor.
    pub(super) fn pick_reference(
        &self,
        session: &Session,
        shown: &Visible,
        center: Pos2,
        pos: Pos2,
        inside: bool,
    ) -> Option<FeatureId> {
        let pickable =
            |id: FeatureId| session.pickable(&kangal_core::command::SelItem::Feature(id));
        let mut best: Option<(f32, FeatureId)> = None;
        for e in &shown.elements {
            // The nearest point of the element on screen, and where it is in
            // the model: an element hidden there by a solid is not picked.
            let (d, at) = element_segments(e)
                .into_iter()
                .map(|[a, b]| {
                    let (sa, sb) = (self.screen(center, a), self.screen(center, b));
                    let ab = sb - sa;
                    let t = if ab.length_sq() > 0.0 {
                        ((pos - sa).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (dist_to_segment(pos, sa, sb), a.lerp(b, f64::from(t)))
                })
                .fold((f32::INFINITY, DVec3::ZERO), |best, c| {
                    if c.0 < best.0 {
                        c
                    } else {
                        best
                    }
                });
            if d > pick_radius(session) || self.occluded(session, center, at) {
                continue;
            }
            // A point wins a tie: it is the smallest target.
            let d = if matches!(e.geometry, Resolved::Point(_)) {
                d - 1.0
            } else {
                d
            };
            if d <= pick_radius(session) && best.is_none_or(|b| d < b.0) && pickable(e.id) {
                best = Some((d, e.id));
            }
        }
        if best.is_some() || !inside {
            return best.map(|b| b.1);
        }
        shown.elements.iter().find_map(|e| {
            let c = e.corners?.map(|p| self.screen(center, p));
            let side = |i: usize| {
                let (a, b) = (c[i], c[(i + 1) % 4]);
                (b - a).x * (pos - a).y - (b - a).y * (pos - a).x
            };
            let signs: Vec<f32> = (0..4).map(side).collect();
            let inside = signs.iter().all(|s| *s >= 0.0) || signs.iter().all(|s| *s <= 0.0);
            (inside && pickable(e.id)).then_some(e.id)
        })
    }
}
