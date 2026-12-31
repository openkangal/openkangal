// SPDX-License-Identifier: AGPL-3.0-or-later
//! Input on what is drawn over the model: command handles, sketch elements
//! and the points a sketch drag may grab.

use super::*;

/// The points to drag when a drag starts on `picked` at sketch position
/// `grab`: a point itself; both ends of a line; a circle's centre.
pub(super) fn sketch_grabs(
    session: &Session,
    picked: SketchPick,
    grab: DVec2,
) -> Option<Vec<(kangal_core::sketch::Ref, DVec2)>> {
    use kangal_core::options::sketcher::{together, DRAGGING};
    use kangal_core::sketch::Ref;
    let sketch = session.cx.doc.sketch(session.cx.active_sketch?)?;
    // Projected and intersected elements follow the solid: not dragged.
    let linked = match picked {
        SketchPick::Point(r) => r.element(),
        SketchPick::Element(id) => Some(id),
        SketchPick::Constraint(_) => None,
    };
    if linked.is_some_and(|id| sketch.is_linked(id)) {
        return None;
    }
    match (session.options().choice(&DRAGGING), linked) {
        (1, Some(id)) => return Some(together(sketch, id, grab)),
        (2, _) => return None,
        _ => {}
    }
    Some(match picked {
        // The origin and axes are fixed: nothing to drag.
        SketchPick::Point(r) if r.element().is_none() => return None,
        SketchPick::Point(r) => vec![(r, DVec2::ZERO)],
        SketchPick::Element(id) => match &sketch.element(id)?.curve {
            SketchEntity::Line { a, b } => {
                vec![(Ref::start(id), *a - grab), (Ref::end(id), *b - grab)]
            }
            SketchEntity::Circle { center, .. } => vec![(Ref::center(id), *center - grab)],
            // The whole arc moves with the cursor.
            SketchEntity::Arc { center, start, end } => vec![
                (Ref::center(id), *center - grab),
                (Ref::start(id), *start - grab),
                (Ref::end(id), *end - grab),
            ],
            SketchEntity::Point { p } => vec![(Ref::start(id), *p - grab)],
            // The whole ellipse moves with the cursor: its centre (and an
            // elliptic arc's ends).
            SketchEntity::Ellipse { center, arc, .. } => {
                let mut out = vec![(Ref::center(id), *center - grab)];
                if let Some([s, e]) = arc {
                    out.push((Ref::start(id), *s - grab));
                    out.push((Ref::end(id), *e - grab));
                }
                out
            }
            // The whole spline moves with the cursor: every point.
            SketchEntity::Spline { points, closed, .. } => {
                kangal_core::spline::point_refs(id, points, *closed)
                    .into_iter()
                    .map(|(r, p)| (r, p - grab))
                    .collect()
            }
        },
        SketchPick::Constraint(_) => return None,
    })
}

/// The pace of a drag while Shift is held.
const SLOW: f64 = 0.1;

impl Viewport {
    /// How far a handle at `at` moves when dragged on screen from `from`
    /// to `to`: in the plane through it square to the view, so the handle
    /// stays under the cursor in parallel and perspective views alike.
    pub(super) fn handle_move(&self, center: Pos2, at: DVec3, from: Pos2, to: Pos2) -> DVec3 {
        let (a, b) = (self.cam.ray(center, from), self.cam.ray(center, to));
        let n = a.dir;
        let on_plane = |r: &Ray| {
            let d = r.dir.dot(n);
            (d.abs() > 1e-12).then(|| r.origin + r.dir * ((at - r.origin).dot(n) / d))
        };
        match (on_plane(&a), on_plane(&b)) {
            (Some(p), Some(q)) => q - p,
            _ => DVec3::ZERO,
        }
    }

    /// The same for the drag that runs, with what it moved before Shift was
    /// pressed or let go.
    pub(super) fn handle_moved(&self, center: Pos2, at: DVec3, from: Pos2, to: Pos2) -> DVec3 {
        let pace = if self.handle_slow { SLOW } else { 1.0 };
        self.handle_base + self.handle_move(center, at, from, to) * pace
    }

    /// Shift pressed or let go during a drag of a handle: from here on it is
    /// slow, or as fast as the cursor again.
    pub(super) fn handle_pace(&mut self, ui: &egui::Ui, center: Pos2) {
        let Some((index, at, from)) = self.handle_drag else {
            return;
        };
        let (slow, to) = ui.input(|i| (i.modifiers.shift, i.pointer.latest_pos()));
        if let Some(to) = to.filter(|_| slow != self.handle_slow) {
            self.handle_base = self.handle_moved(center, at, from, to);
            self.handle_slow = slow;
            self.handle_drag = Some((index, at, to));
        }
    }

    /// The arrow keys move what the running command has picked by its step,
    /// while no field is typed in.
    pub(super) fn handle_steps(&mut self, ui: &egui::Ui, session: &mut Session) {
        if self.navigating
            || self.handle_drag.is_some()
            || !session.drags_handles()
            || ui.ctx().memory(|m| m.focused().is_some())
        {
            return;
        }
        use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
        // The axes of the view: x right, y up.
        let ways = [
            (ArrowRight, DVec3::X),
            (ArrowLeft, -DVec3::X),
            (ArrowUp, DVec3::Y),
            (ArrowDown, -DVec3::Y),
        ];
        for (key, way) in ways {
            let times = ui.input(|i| i.num_presses(key));
            for _ in 0..times {
                session.step_handle(self.cam.rot.inverse() * way);
            }
        }
    }

    /// The overlay handle of the running command under the cursor (the
    /// nearest within the ring's reach), by its index.
    pub(super) fn overlay_handle(
        &self,
        session: &Session,
        center: Pos2,
        pos: Pos2,
    ) -> Option<usize> {
        session
            .overlay()
            .handles
            .iter()
            .enumerate()
            .map(|(i, p)| (i, self.cam.project(center, *p).0.distance(pos)))
            .filter(|(_, d)| *d <= HANDLE_RADIUS + 3.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The element of the sketch being edited that lies under the cursor.
    pub(super) fn pick_element(
        &self,
        session: &Session,
        center: Pos2,
        pos: Pos2,
    ) -> Option<ElementId> {
        let id = session.cx.active_sketch?;
        let sketch = session.cx.doc.sketch(id)?;
        let plane = session.cx.sketch_plane(id)?;
        let dist = |e: &SketchEntity| {
            self.curve_near(center, &plane, e, pos, pick_radius(session))
                .into_iter()
                .map(|[a, b]| {
                    let a = self.cam.project(center, plane.point(a, 0.0)).0;
                    let b = self.cam.project(center, plane.point(b, 0.0)).0;
                    dist_to_segment(pos, a, b)
                })
                .fold(f32::INFINITY, f32::min)
        };
        sketch
            .elements
            .iter()
            .map(|e| (e.id, dist(&e.curve)))
            .filter(|(_, d)| *d <= pick_radius(session))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}
