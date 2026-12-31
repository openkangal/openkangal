// SPDX-License-Identifier: AGPL-3.0-or-later
//! The compass at the top right of the 3D view (the view follows it).
//!
//! Its axes show the world axes. Dragging an axis moves the model along it,
//! dragging an arc turns the model about the axis the arc goes around, dragging
//! the quarter disc inside an arc moves the model in the plane of that disc, and
//! dragging one of the knobs beyond the axis tips turns the view freely.
//!
//! Dragged by its base onto a face of a component, the compass is placed
//! there (`Session::drop_compass`): drawn at its place in space, along its
//! own axes, its arrows, arcs and planes move the component
//! (`Session::move_start` with `Grab::Compass`), docs/design/assembly.md.
//! Dropped on nothing, it goes back to the corner.

use super::{Camera, Viewport};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use glam::{DMat3, DQuat, DVec3};
pub use kangal_core::compass::Handle;

/// Length of a compass axis on screen, in points.
const SIZE: f32 = 52.0;
/// Distance from the top right corner of the view to the compass centre.
const OFFSET: Vec2 = vec2(-78.0, 84.0);
const ARC_RADIUS: f32 = 0.62;
const HIT: f32 = 5.0;
/// The reach of axes and arcs over a quarter disc: shorter, or the lines round
/// it would leave no room to take the plane itself.
const HIT_IN_PLANE: f32 = 3.0;
/// A plane seen more edge on than this (sine of the angle) is not taken: a
/// short drag would send the model far away.
const EDGE_ON: f32 = 0.12;
/// Half the side of the base square at the centre, in points.
const BASE: f32 = 4.0;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

/// The compass as screen geometry, for one camera orientation.
struct Geometry {
    centre: Pos2,
    /// Whether the base is there (in a product: something to drop it on).
    base: bool,
    /// Screen direction of each world axis, `SIZE` long when it lies in the view plane.
    dirs: [Vec2; 3],
}

impl Geometry {
    /// The compass at `centre` with the axes (columns of) `axes`.
    fn new(cam: &Camera, centre: Pos2, axes: DMat3, base: bool) -> Geometry {
        let dirs = [0, 1, 2].map(|i| {
            let v = cam.rot * axes.col(i);
            vec2(v.x as f32, -v.y as f32) * SIZE
        });
        Geometry { centre, base, dirs }
    }

    fn base(&self) -> Rect {
        Rect::from_center_size(self.centre, vec2(BASE, BASE) * 2.0)
    }

    fn tip(&self, axis: usize) -> Pos2 {
        self.centre + self.dirs[axis]
    }

    /// The knob beyond the tip of `axis`.
    fn knob(&self, axis: usize) -> Pos2 {
        self.centre + self.dirs[axis] * 1.18
    }

    /// Whether the knob of `axis` is drawn (and taken): not for an axis
    /// seen end on, whose knob would sit on the compass centre.
    fn shows_knob(&self, axis: usize) -> bool {
        self.dirs[axis].length() > SIZE * 0.2
    }

    /// The quarter arc around `axis`, between the two other axes.
    fn arc(&self, axis: usize) -> Vec<Pos2> {
        let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
        (0..=16)
            .map(|k| {
                let t = k as f32 / 16.0 * std::f32::consts::FRAC_PI_2;
                self.centre + (self.dirs[b] * t.cos() + self.dirs[c] * t.sin()) * ARC_RADIUS
            })
            .collect()
    }

    /// The quarter disc across `axis`: its arc closed over the centre.
    fn plane(&self, axis: usize) -> Vec<Pos2> {
        let mut disc = self.arc(axis);
        disc.push(self.centre);
        disc
    }

    /// How squarely the plane across `axis` is seen: 1 from straight above,
    /// 0 edge on.
    fn faces(&self, axis: usize) -> f32 {
        let (b, c) = (self.dirs[(axis + 1) % 3], self.dirs[(axis + 2) % 3]);
        (b.x * c.y - b.y * c.x).abs() / (SIZE * SIZE)
    }

    /// The plane at `p`. Where two discs cover each other, the one seen more
    /// squarely: it follows the cursor better.
    fn plane_at(&self, p: Pos2) -> Option<usize> {
        (0..3)
            .filter(|&a| self.faces(a) > EDGE_ON && inside(p, &self.plane(a)))
            .max_by(|&a, &b| self.faces(a).total_cmp(&self.faces(b)))
    }

    fn hit(&self, p: Pos2) -> Option<Handle> {
        if self.base && self.base().expand(1.0).contains(p) {
            return Some(Handle::Base);
        }
        // The nearest knob, the one in front when two cover each other.
        let knob = (0..3)
            .filter(|&a| self.shows_knob(a) && p.distance(self.knob(a)) <= HIT + 2.0)
            .min_by(|&a, &b| {
                p.distance(self.knob(a))
                    .total_cmp(&p.distance(self.knob(b)))
            });
        if let Some(axis) = knob {
            return Some(Handle::Knob(axis));
        }
        let plane = self.plane_at(p);
        let reach = if plane.is_some() { HIT_IN_PLANE } else { HIT };
        let near = |a: Pos2, b: Pos2| super::segment_distance(p, a, b).0 <= reach;
        if let Some(axis) = (0..3).find(|&a| near(self.centre, self.tip(a))) {
            return Some(Handle::Axis(axis));
        }
        for axis in 0..3 {
            if self.arc(axis).windows(2).any(|w| near(w[0], w[1])) {
                return Some(Handle::Arc(axis));
            }
        }
        plane.map(Handle::Plane)
    }
}

/// Is `p` inside the convex polygon `q` (either winding)?
fn inside(p: Pos2, q: &[Pos2]) -> bool {
    let sides: Vec<f32> = (0..q.len())
        .map(|i| (q[(i + 1) % q.len()] - q[i]).rot90().dot(p - q[i]))
        .collect();
    sides.iter().all(|&s| s > 0.0) || sides.iter().all(|&s| s < 0.0)
}

impl Viewport {
    fn compass(&self) -> Geometry {
        match &self.placed {
            Some(c) => {
                let centre = self.cam.project(self.rect.center(), c.origin).0;
                Geometry::new(&self.cam, centre, c.axes, true)
            }
            None => Geometry::new(
                &self.cam,
                self.rect.right_top() + OFFSET,
                DMat3::IDENTITY,
                self.compass_base,
            ),
        }
    }

    /// Whether the compass is placed on components (its moving handles
    /// move them).
    pub(super) fn compass_placed(&self) -> bool {
        self.placed.is_some()
    }

    /// The compass handle at screen point `p`, if any.
    pub(super) fn compass_hit(&self, p: Pos2) -> Option<Handle> {
        self.compass().hit(p)
    }

    /// A point on a compass handle, for tests that drag it.
    #[cfg(test)]
    pub fn compass_point(&self, handle: Handle) -> Pos2 {
        let g = self.compass();
        match handle {
            Handle::Axis(a) => g.centre + g.dirs[a] * 0.8,
            Handle::Arc(a) => g.arc(a)[8],
            Handle::Plane(a) => g.centre + (g.arc(a)[8] - g.centre) * 0.55,
            Handle::Knob(a) => g.knob(a),
            Handle::Base => g.centre,
        }
    }

    /// The cursor moved by `delta` to `pos` while dragging `handle`.
    pub(super) fn compass_drag(&mut self, handle: Handle, pos: Pos2, delta: Vec2) {
        let g = self.compass();
        let scale = self.cam.scale;
        // Screen points per millimetre along each world axis, as a screen vector.
        let per_mm = g.dirs.map(|d| d / SIZE * scale as f32);
        match handle {
            Handle::Axis(a) => {
                let d = per_mm[a];
                if d.length_sq() < 1e-6 {
                    return;
                }
                // The model follows the cursor along the axis.
                let mm = delta.dot(d) / d.length_sq();
                self.cam.target -= AXES[a] * mm as f64;
            }
            Handle::Plane(a) => {
                // Solve delta = kx * per_mm[b] + ky * per_mm[c].
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                let (x, y) = (per_mm[b], per_mm[c]);
                let det = x.x * y.y - x.y * y.x;
                if det.abs() < 1e-6 {
                    return;
                }
                let kx = (delta.x * y.y - delta.y * y.x) / det;
                let ky = (x.x * delta.y - x.y * delta.x) / det;
                self.cam.target -= AXES[b] * kx as f64 + AXES[c] * ky as f64;
            }
            Handle::Arc(a) => {
                let (from, to) = (pos - delta - g.centre, pos - g.centre);
                if from.length() < 1.0 || to.length() < 1.0 {
                    return;
                }
                // Counter-clockwise on screen (y up) from `from` to `to`.
                let screen = (-from.x * to.y + from.y * to.x).atan2(from.dot(to)) as f64;
                let toward_viewer = (self.cam.rot * AXES[a]).z >= 0.0;
                let angle = if toward_viewer { screen } else { -screen };
                self.cam.rot = (self.cam.rot * DQuat::from_axis_angle(AXES[a], angle)).normalize();
            }
            // The base is dropped, not dragged (`Session::drop_compass`).
            Handle::Base => {}
            Handle::Knob(_) => {
                let (dx, dy) = (delta.x as f64, delta.y as f64);
                self.cam.rot = (DQuat::from_rotation_y(dx * 0.008)
                    * DQuat::from_rotation_x(dy * 0.008)
                    * self.cam.rot)
                    .normalize();
            }
        }
    }

    /// Draws the compass; `active` is highlighted.
    pub(super) fn paint_compass(
        &self,
        painter: &egui::Painter,
        active: Option<Handle>,
        base: Color32,
        ink: Color32,
    ) {
        let g = self.compass();
        let color = |h: Handle| if active == Some(h) { ink } else { base };
        let width = |h: Handle| if active == Some(h) { 2.5 } else { 1.5 };

        // Each quarter disc is its plane; the arcs over them are the outline.
        for axis in 0..3 {
            let h = Handle::Plane(axis);
            let strength = if active == Some(h) { 0.55 } else { 0.18 };
            painter.add(Shape::convex_polygon(
                g.plane(axis),
                color(h).gamma_multiply(strength),
                Stroke::NONE,
            ));
        }
        for axis in 0..3 {
            let h = Handle::Arc(axis);
            painter.add(Shape::line(g.arc(axis), Stroke::new(width(h), color(h))));
        }
        for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
            let h = Handle::Axis(axis);
            // The conventional axis colours, the same as the origin's arrows.
            let axis_color = if active == Some(h) {
                ink
            } else {
                super::origin::AXIS_COLORS[axis]
            };
            painter.line_segment([g.centre, g.tip(axis)], Stroke::new(width(h), axis_color));
            let dir = g.dirs[axis];
            // Beside the tip: beyond it sits the axis's knob.
            let label = g.tip(axis) + dir.normalized().rot90() * 10.0;
            if dir.length() > SIZE * 0.2 {
                painter.text(
                    label,
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(11.0),
                    axis_color,
                );
            }
        }
        // The base, by which the compass is dropped on a component.
        let h = Handle::Base;
        if g.base {
            let edge = if self.placed.is_some() { ink } else { color(h) };
            painter.rect(
                g.base(),
                0.0,
                color(h).gamma_multiply(0.7),
                Stroke::new(1.0, edge),
                egui::StrokeKind::Middle,
            );
        }
        for axis in 0..3 {
            if !g.shows_knob(axis) {
                continue;
            }
            let h = Handle::Knob(axis);
            painter.circle(
                g.knob(axis),
                4.0,
                color(h).gamma_multiply(0.6),
                Stroke::new(1.0, color(h)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> Viewport {
        Viewport {
            rect: egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)),
            compass_base: true,
            ..Default::default()
        }
    }

    #[test]
    fn handles_are_found_where_they_are_drawn() {
        let vp = view();
        for handle in [
            Handle::Knob(0),
            Handle::Knob(1),
            Handle::Knob(2),
            Handle::Axis(0),
            Handle::Axis(1),
            Handle::Axis(2),
            Handle::Arc(0),
            Handle::Arc(1),
            Handle::Arc(2),
            Handle::Plane(0),
            Handle::Plane(1),
            Handle::Plane(2),
            Handle::Base,
        ] {
            assert_eq!(vp.compass_hit(vp.compass_point(handle)), Some(handle));
        }
        assert_eq!(vp.compass_hit(Pos2::new(400.0, 300.0)), None);
    }

    #[test]
    fn dragging_an_axis_moves_the_model_with_the_cursor() {
        let mut vp = view();
        let before = vp.screen_of(DVec3::ZERO);
        let dir = vp.compass().dirs[0].normalized();
        let delta = dir * 30.0;
        let at = vp.compass_point(Handle::Axis(0));
        vp.compass_drag(Handle::Axis(0), at + delta, delta);
        let moved = vp.screen_of(DVec3::ZERO) - before;
        assert!((moved - delta).length() < 0.01, "{moved:?} vs {delta:?}");
    }

    #[test]
    fn dragging_a_quarter_disc_moves_the_model_in_its_plane() {
        for axis in 0..3 {
            let mut vp = view();
            let before = vp.screen_of(DVec3::ZERO);
            let delta = vec2(12.0, -7.0);
            vp.compass_drag(Handle::Plane(axis), Pos2::ZERO, delta);
            assert!((vp.screen_of(DVec3::ZERO) - before - delta).length() < 0.01);
            assert_eq!(vp.cam.target[axis], 0.0, "only in the plane across {axis}");
        }
    }

    #[test]
    fn a_plane_seen_edge_on_is_not_taken() {
        let mut vp = view();
        // From above: only the disc across z has a face to take.
        vp.cam.rot = DQuat::IDENTITY;
        let g = vp.compass();
        assert_eq!(
            vp.compass_hit(vp.compass_point(Handle::Plane(2))),
            Some(Handle::Plane(2))
        );
        assert!((0..2).all(|a| g.plane_at(vp.compass_point(Handle::Plane(a))) != Some(a)));
    }

    #[test]
    fn dragging_an_arc_turns_about_its_axis() {
        let mut vp = view();
        let z_before = vp.cam.rot * DVec3::Z;
        let at = vp.compass_point(Handle::Arc(2));
        vp.compass_drag(Handle::Arc(2), at + vec2(6.0, 4.0), vec2(6.0, 4.0));
        // Turning about z leaves the z axis where it was on screen.
        assert!((vp.cam.rot * DVec3::Z).abs_diff_eq(z_before, 1e-9));
        assert!(!(vp.cam.rot * DVec3::X).abs_diff_eq(Viewport::default().cam.rot * DVec3::X, 1e-6));
    }

    #[test]
    fn every_knob_turns_the_view_freely_as_the_z_knob_does() {
        let delta = vec2(14.0, -9.0);
        let turned = |axis: usize| {
            let mut vp = view();
            let at = vp.compass_point(Handle::Knob(axis));
            vp.compass_drag(Handle::Knob(axis), at + delta, delta);
            vp.cam.rot
        };
        let z = turned(2);
        assert!(!z.abs_diff_eq(view().cam.rot, 1e-6), "the view turned");
        // Free rotation follows the cursor, whichever knob is held.
        assert!(turned(0).abs_diff_eq(z, 1e-12));
        assert!(turned(1).abs_diff_eq(z, 1e-12));
    }
}
