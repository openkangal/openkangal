// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fly (docs/design/view-display.md, "Fly"): the viewer moves through the
//! model instead of the model turning before them. The gesture that turns
//! the view turns the head; the arrow keys and the wheel go on.

use super::*;

/// Radians the head turns for a point of the mouse.
const TURN: f64 = 0.004;
/// How much of the distance to the middle of the view is flown in a second,
/// and with Shift.
const SPEED: [f64; 2] = [0.6, 2.4];

impl Camera {
    fn eye_point(&self) -> DVec3 {
        self.target + self.rot.inverse() * DVec3::new(0.0, 0.0, self.eye_distance())
    }

    /// Turns the head to the right and down, radians; the horizon stays
    /// level.
    pub(super) fn look_around(&mut self, right: f64, down: f64) {
        let eye = self.eye_point();
        // Upside down the model's Z turns the other way round.
        let level = if (self.rot * DVec3::Z).y < 0.0 {
            -right
        } else {
            right
        };
        self.rot =
            (DQuat::from_rotation_x(down) * self.rot * DQuat::from_rotation_z(level)).normalize();
        self.target = eye - self.rot.inverse() * DVec3::new(0.0, 0.0, self.eye_distance());
    }

    /// Goes by `v`, in the axes of the view (x right, y up, z back), as
    /// shares of the distance to the middle of the view.
    pub(super) fn go(&mut self, v: DVec3) {
        self.target += self.rot.inverse() * v * self.eye_distance();
    }
}

impl Viewport {
    /// The input of a frame while Fly is on. `turned` is the movement of the
    /// mouse while it turns the view.
    pub(super) fn fly(&mut self, ui: &egui::Ui, turned: Option<egui::Vec2>, wheel: f32) {
        if let Some(d) = turned {
            (self.cam).look_around(f64::from(d.x) * TURN, f64::from(d.y) * TURN);
        }
        // The keys belong to a field that is typed in.
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        let (keys, dt, fast) = ui.input(|i| {
            use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, PageDown, PageUp};
            let down = |k| f64::from(u8::from(i.key_down(k)));
            let keys = DVec3::new(
                down(ArrowRight) - down(ArrowLeft),
                down(PageUp) - down(PageDown),
                down(ArrowDown) - down(ArrowUp),
            );
            (keys, f64::from(i.stable_dt.min(0.1)), i.modifiers.shift)
        });
        if !typing && keys != DVec3::ZERO {
            self.goal = None;
            self.cam.go(keys * SPEED[usize::from(fast)] * dt);
            ui.ctx().request_repaint();
        }
        if wheel != 0.0 {
            self.goal = None;
            let step = f64::from(wheel) * 0.002;
            self.cam.go(DVec3::new(0.0, 0.0, -step.clamp(-0.5, 0.5)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_turns_where_it_stands_and_goes_where_it_looks() {
        let mut cam = Camera {
            target: DVec3::ZERO,
            // From the front: X right, Z up.
            rot: looking(DVec3::X, DVec3::Z),
            scale: 2.0,
            eye: 1000.0,
            perspective: true,
        };
        let eye = cam.eye_point();
        assert!(eye.abs_diff_eq(DVec3::new(0.0, -500.0, 0.0), 1e-9));
        // To the right by a quarter: along +X.
        cam.look_around(std::f64::consts::FRAC_PI_2, 0.0);
        assert!(cam.eye_point().abs_diff_eq(eye, 1e-9));
        let ahead = cam.rot.inverse() * DVec3::NEG_Z;
        assert!(ahead.abs_diff_eq(DVec3::X, 1e-9), "{ahead}");
        cam.go(DVec3::new(0.0, 0.0, -0.1));
        assert!((cam.eye_point() - eye).abs_diff_eq(DVec3::X * 50.0, 1e-9));
        // Down: the horizon stays level.
        cam.look_around(0.0, 0.3);
        let (ahead, right) = (
            cam.rot.inverse() * DVec3::NEG_Z,
            cam.rot.inverse() * DVec3::X,
        );
        assert!(ahead.z < -0.2 && right.z.abs() < 1e-9);
    }
}
