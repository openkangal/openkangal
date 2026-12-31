// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mouse navigation of the view: pan, turn, zoom and the rotation disc.

use super::*;
use kangal_core::interface::navigation::{Gesture, Held};

impl Viewport {
    /// The mouse scheme. Middle drag pans; middle + left (or right) rotates
    /// about the centre of the view, shown by the rotation disc; Ctrl + middle
    /// zooms about the point where the drag began; the wheel zooms about the
    /// cursor. Alt + left rotates and Alt + right pans, for devices without a
    /// middle button. Other styles and what one finger does are the
    /// user's choice (`kangal_core::interface::navigation`).
    pub(super) fn navigate(&mut self, ui: &egui::Ui, hovered: bool, rect: Rect, session: &Session) {
        let (options, interface) = (session.options(), session.interface());
        if self.two_fingers(ui, hovered, rect.center()) {
            return;
        }
        let (mid, left, right, delta, scroll, mods, pos, origin) = ui.input(|i| {
            (
                i.pointer.button_down(egui::PointerButton::Middle),
                i.pointer.button_down(egui::PointerButton::Primary),
                i.pointer.button_down(egui::PointerButton::Secondary),
                i.pointer.delta(),
                i.smooth_scroll_delta.y,
                i.modifiers,
                i.pointer.latest_pos(),
                i.pointer.press_origin(),
            )
        });
        if !(mid || left || right) {
            self.navigating = false;
        }
        if !hovered && !self.navigating {
            self.rotation = None;
            return;
        }
        let center = rect.center();
        let held = Held {
            left,
            middle: mid,
            right,
            shift: mods.shift,
            ctrl: mods.ctrl,
            alt: mods.alt,
        };
        // A finger that has moved; a tap stays a click.
        let finger = left && ui.input(|i| i.any_touches() && i.pointer.is_decidedly_dragging());
        let gesture = interface
            .gesture(held)
            .or_else(|| interface.touch_gesture().filter(|_| finger));
        let rotate = gesture == Some(Gesture::Rotate);
        let zoom = gesture == Some(Gesture::Zoom);
        let pan = gesture == Some(Gesture::Pan);
        if rotate || zoom || pan {
            self.navigating = true;
            self.goal = None;
        }
        let fly = session.cx.display.fly && self.cam.perspective;
        if fly {
            let wheel = if hovered { scroll } else { 0.0 };
            self.fly(ui, rotate.then_some(delta), wheel);
        }
        if rotate && !fly {
            // The disc decides once per rotation, from where the drag began.
            let start = origin.or(pos).unwrap_or(center);
            let mode =
                *self
                    .rotation
                    .get_or_insert(if start.distance(center) > Self::disc_radius(rect) {
                        Rotation::Roll
                    } else {
                        Rotation::Free
                    });
            match (mode, pos) {
                (Rotation::Roll, Some(pos)) => self.roll(center, pos, delta),
                _ => self.turn(delta * options.rotation_factor() as f32),
            }
        } else {
            self.rotation = None;
            if zoom {
                let at = origin.or(pos).unwrap_or(center);
                self.zoom_at(
                    center,
                    at,
                    (-delta.y as f64 * 0.01 * options.zoom_sign()).exp(),
                );
            } else if pan {
                let (dx, dy) = (delta.x as f64, delta.y as f64);
                self.cam.target -=
                    self.cam.rot.inverse() * DVec3::new(dx, -dy, 0.0) / self.cam.scale;
            }
        }
        if hovered && scroll != 0.0 && !fly {
            self.goal = None;
            let at = match interface.choice("wheel_centre") {
                "centre" => center,
                _ => pos.unwrap_or(center),
            };
            let step = scroll as f64 * 0.002 * interface.wheel_factor();
            self.zoom_at(center, at, (step * options.zoom_sign()).exp());
        }
    }

    /// Two fingers pan and zoom the view, in every style. True while they do.
    fn two_fingers(&mut self, ui: &egui::Ui, hovered: bool, center: Pos2) -> bool {
        let Some(touch) = ui.input(|i| i.multi_touch()) else {
            return false;
        };
        if !hovered && !self.navigating {
            return false;
        }
        self.navigating = true;
        self.goal = None;
        self.rotation = None;
        self.zoom_at(center, touch.center_pos, f64::from(touch.zoom_delta));
        let d = touch.translation_delta;
        let by = DVec3::new(f64::from(d.x), -f64::from(d.y), 0.0);
        self.cam.target -= self.cam.rot.inverse() * by / self.cam.scale;
        true
    }

    /// The point under the cursor that a middle click centres on: the nearest
    /// solid surface, else the plane of the sketch being edited, else the plane
    /// through the current centre facing the viewer.
    pub(super) fn centre_point(&self, session: &Session, center: Pos2, pos: Pos2) -> Option<DVec3> {
        let ray = self.cam.ray(center, pos);
        let hit = session
            .cx
            .build
            .shapes
            .iter()
            .filter(|s| session.shows_solid(s.feature))
            .filter_map(|s| cut::cast(session, &self.finers, s, &ray).map(|(d, _)| d))
            .min_by(f64::total_cmp);
        if let Some(d) = hit {
            return Some(ray.origin + ray.dir * d);
        }
        if let Some(plane) = session
            .cx
            .active_sketch
            .and_then(|s| session.cx.sketch_plane(s))
        {
            if let Some(p) = plane.intersect(&ray) {
                return Some(p);
            }
        }
        let normal = self.cam.rot.inverse() * DVec3::Z;
        let along = ray.dir.dot(normal);
        (along.abs() > 1e-12)
            .then(|| ray.origin + ray.dir * ((self.cam.target - ray.origin).dot(normal) / along))
    }

    /// Draws the rotation disc and the centre of rotation while rotating.
    pub(super) fn paint_rotation_disc(&self, painter: &egui::Painter, rect: Rect, ink: Color32) {
        let Some(mode) = self.rotation else {
            return;
        };
        let center = rect.center();
        let color = Color32::from_rgb(170, 200, 255);
        // Discreet: a faint hint of where the roll zone begins.
        let (disc, width) = match mode {
            Rotation::Free => (color.gamma_multiply(0.18), 1.0),
            Rotation::Roll => (ink.gamma_multiply(0.4), 1.0),
        };
        painter.circle_stroke(center, Self::disc_radius(rect), Stroke::new(width, disc));
        painter.circle_filled(
            center,
            2.5,
            Color32::from_rgb(235, 80, 60).gamma_multiply(0.8),
        );
    }
}
