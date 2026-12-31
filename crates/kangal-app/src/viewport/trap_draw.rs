// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing the selection trap: a rectangle dragged, a polygon clicked corner
//! by corner, a free-hand outline; and what it hands to the session: whole
//! features, or the faces, edges and corners the waiting box takes
//! (docs/design/selection.md).

use super::trap::Area;
use super::*;
use eframe::egui::{Key, Modifiers};
use kangal_core::selecting::{SelectOp, TrapShape};

/// A click this near the first corner closes the polygon (screen points).
const CLOSE: f32 = 8.0;
/// The free-hand outline takes a point every so many screen points.
const TRACE: f32 = 3.0;

/// The kinds of geometry a trap looks for in a waiting box, one after the
/// other: the first the box takes anything of is what it means.
const KINDS: [fn(&SubRef) -> bool; 3] = [
    |s| matches!(s, SubRef::Edge(_)),
    |s| matches!(s, SubRef::Face(_)),
    |s| matches!(s, SubRef::Vertex(_)),
];

fn mode_of(i: &egui::InputState) -> SelectOp {
    SelectOp::of_keys(adds_to_selection(i), i.modifiers.shift)
}

impl Viewport {
    /// Whether a drag that begins now draws a trap: no command runs, or its
    /// box waits for objects and nothing else took the drag.
    pub(super) fn starts_trap(&self, session: &Session) -> bool {
        if session.wants_area() {
            return true;
        }
        if session.cx.selecting.shape == TrapShape::Polygon {
            return false;
        }
        session.active_id().is_none()
            || (session.takes_trap()
                && !self.command_drag
                && !self.model_move
                && self.handle_drag.is_none())
    }

    /// Follows the drag with the free-hand outline.
    pub(super) fn trace_trap(&mut self, session: &Session) {
        if session.cx.selecting.shape != TrapShape::FreeHand || session.wants_area() {
            return;
        }
        if let Some((from, to)) = self.trap {
            if self.outline.is_empty() {
                self.outline.push(from);
            }
            if self.outline.last().is_some_and(|p| p.distance(to) >= TRACE) {
                self.outline.push(to);
            }
        }
    }

    /// The drag of a trap over `drag` ended: what it caught goes to the
    /// session.
    pub(super) fn catch(&mut self, ui: &egui::Ui, session: &mut Session, drag: Rect) {
        let outline = std::mem::take(&mut self.outline);
        let area = if session.cx.selecting.shape == TrapShape::FreeHand && outline.len() > 2 {
            Area::Outline(outline)
        } else {
            Area::Rect(drag)
        };
        self.hand_over(ui, session, &area);
    }

    fn hand_over(&self, ui: &egui::Ui, session: &mut Session, area: &Area) {
        let op = ui.input(mode_of);
        let items = self.trapped_items(session, self.rect.center(), area);
        session.select_items(items, op);
    }

    /// The polygon trap takes the click: a corner, or the end of it (a
    /// double-click, a click on the first corner, Enter). True while the
    /// polygon is being drawn.
    pub(super) fn polygon_trap(
        &mut self,
        ui: &egui::Ui,
        session: &mut Session,
        clicked: bool,
        double: bool,
    ) -> bool {
        let on = session.cx.selecting.shape == TrapShape::Polygon
            && !session.wants_area()
            && (session.active_id().is_none() || session.takes_trap());
        if !on {
            if self.trap.is_none() {
                self.outline.clear();
            }
            return false;
        }
        let at = ui.input(|i| i.pointer.interact_pos());
        let mut close = double
            || (self.outline.len() > 2
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)));
        if let (true, false, Some(p)) = (clicked, close, at) {
            match self.outline.first() {
                Some(first) if self.outline.len() > 2 && first.distance(p) <= CLOSE => close = true,
                _ => self.outline.push(p),
            }
        }
        if close {
            let outline = std::mem::take(&mut self.outline);
            if outline.len() > 2 {
                self.hand_over(ui, session, &Area::Outline(outline));
            }
            session.end_polygon_trap();
        }
        true
    }

    /// What the trap over `area` hands to the session: elements of the open
    /// sketch or whole features as always; while a box waits, the edges, the
    /// faces or the corners it takes (in that order), else the features; with
    /// the Feature Element Filter off, faces, edges and corners.
    pub(super) fn trapped_items(
        &self,
        session: &Session,
        center: Pos2,
        area: &Area,
    ) -> Vec<SelItem> {
        let through = through(session);
        if session.active_id().is_none() {
            let geometry = session.cx.active_sketch.is_none() && !session.cx.filter.feature;
            return if geometry {
                self.trapped_subs(session, center, area, &|_| true)
            } else {
                let mut items = self.trapped(session, center, area);
                if !through {
                    items.retain(|item| self.seen(session, center, item));
                }
                items
            };
        }
        let takes = |item: &SelItem| {
            session.takes_itself(item) && session.pickable(item) && session.prefers(item)
        };
        if session.cx.active_sketch.is_none()
            || session.request().pick.is_some_and(|f| f.picks_model())
        {
            for kind in KINDS {
                let mut subs = self.trapped_subs(session, center, area, &kind);
                subs.retain(takes);
                if !subs.is_empty() {
                    return subs;
                }
            }
        }
        let mut items = self.trapped(session, center, area);
        items.retain(takes);
        items
    }

    /// Whether any part of whole feature `item` can be seen (always true of
    /// what has no faces of its own).
    fn seen(&self, session: &Session, center: Pos2, item: &SelItem) -> bool {
        let SelItem::Feature(id) = item else {
            return true;
        };
        let Some(shape) = session.cx.build.shape(*id) else {
            return true;
        };
        let faces = if shape.feature == *id {
            (0..shape.faces.len()).collect()
        } else {
            shape.faces_of(*id)
        };
        faces.is_empty()
            || shape
                .mesh
                .lent()
                .tris
                .iter()
                .filter(|t| faces.contains(&(t.face as usize)))
                .any(|t| !self.occluded(session, center, middle(&t.p)))
    }

    /// The edges, faces and corners of the shown solids `area` catches, of
    /// the kinds `wanted`.
    fn trapped_subs(
        &self,
        session: &Session,
        center: Pos2,
        area: &Area,
        wanted: &dyn Fn(&SubRef) -> bool,
    ) -> Vec<SelItem> {
        let mode = session.cx.trap;
        let through = through(session) || !session.cx.render_style().hides();
        let at = |p: DVec3| self.cam.project(center, p).0;
        let shown = |p: DVec3| through || !self.occluded(session, center, p);
        let visible = session.visible();
        let mut out = Vec::new();
        for shape in visible.solids.iter().chain(&visible.replaced) {
            if shape.is_mesh() {
                continue;
            }
            let solid = &shape.solid;
            // The drawn segments of each edge, the triangles of each face.
            let mut edges = vec![Vec::new(); solid.edges.len()];
            let mut edge_seen = vec![through; solid.edges.len()];
            for (e, edge) in solid.edges.iter().enumerate().filter(|(_, e)| !e.seam) {
                for w in self.edge_points(session, center, edge).windows(2) {
                    edges[e].push([at(w[0]), at(w[1])]);
                    edge_seen[e] = edge_seen[e] || shown(w[0].lerp(w[1], 0.5));
                }
            }
            let mut subs = Vec::new();
            for (e, segments) in edges.iter().enumerate() {
                let sub = SubRef::Edge(e);
                if wanted(&sub) && edge_seen[e] && area.catches(mode, segments) {
                    subs.push(sub);
                }
            }
            if wanted(&SubRef::Face(0)) {
                let mut faces: Vec<(Vec<[Pos2; 2]>, bool)> =
                    vec![(Vec::new(), through); shape.faces.len()];
                for t in &shape.mesh.lent().tris {
                    if let Some((segments, seen)) = faces.get_mut(t.face as usize) {
                        let p = t.p.map(at);
                        segments.extend([[p[0], p[1]], [p[1], p[2]], [p[2], p[0]]]);
                        *seen = *seen || shown(middle(&t.p));
                    }
                }
                for (f, (segments, seen)) in faces.iter().enumerate() {
                    if *seen && area.catches(mode, segments) {
                        subs.push(SubRef::Face(f));
                    }
                }
            }
            for (v, p) in solid.vertices.iter().enumerate() {
                let sub = SubRef::Vertex(v);
                if wanted(&sub) && area.catches(mode, &[[at(*p); 2]]) && shown(*p) {
                    subs.push(sub);
                }
            }
            out.extend(
                subs.into_iter()
                    .filter_map(|sub| session.sub_item(shape.feature, sub)),
            );
        }
        out
    }

    /// Draws the trap: a full line where objects must lie inside (or
    /// outside) whole, a dashed one where crossing it is enough.
    pub(super) fn paint_trap(
        &self,
        painter: &egui::Painter,
        session: &Session,
        cursor: Option<Pos2>,
    ) {
        let color = Color32::from_rgb(170, 200, 255);
        let stroke = Stroke::new(1.0, color);
        let polygon = session.cx.selecting.shape == TrapShape::Polygon;
        let mut points = match self.trap {
            _ if !self.outline.is_empty() => self.outline.clone(),
            Some((a, b)) => {
                let rect = Rect::from_two_pos(a, b);
                painter.rect_filled(rect, 0.0, color.gamma_multiply(0.12));
                vec![
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                ]
            }
            None => return,
        };
        if polygon {
            points.extend(cursor);
            painter.circle_stroke(points[0], CLOSE * 0.5, stroke);
        }
        points.push(points[0]);
        match session.cx.trap {
            _ if session.wants_area() => {
                painter.add(Shape::line(points, stroke));
            }
            TrapMode::Inside | TrapMode::Outside => {
                painter.add(Shape::line(points, stroke));
            }
            TrapMode::Intersecting | TrapMode::OutsideIntersecting => {
                painter.extend(crate::dashes::shapes(&points, &[6.0, 4.0], stroke));
            }
        }
    }
}

fn middle(p: &[DVec3; 3]) -> DVec3 {
    (p[0] + p[1] + p[2]) / 3.0
}

/// Does the trap catch what a face hides?
fn through(session: &Session) -> bool {
    session
        .options()
        .flag(&kangal_core::selecting::settings::TRAP_THROUGH)
}
