// SPDX-License-Identifier: AGPL-3.0-or-later
//! Previous and Next View (docs/design/view-display.md, "Camera"): the
//! views the camera rested at.

use super::Camera;

/// Changes that follow each other within this time (s) are one.
const REST: f64 = 0.6;
const MOST: usize = 50;

#[derive(Clone, Default)]
pub(super) struct History {
    back: Vec<Camera>,
    ahead: Vec<Camera>,
    /// The view as of the last frame, and when it last changed.
    now: Option<Camera>,
    at: f64,
}

fn same(a: &Camera, b: &Camera) -> bool {
    a.rot.dot(b.rot).abs() > 1.0 - 1e-12
        && a.target.distance(b.target) * a.scale < 0.01
        && (a.scale / b.scale - 1.0).abs() < 1e-9
}

impl History {
    /// The camera goes to, or is at, `cam` at time `at`.
    pub fn see(&mut self, cam: Camera, at: f64) {
        match self.now {
            Some(now) if same(&now, &cam) => return,
            // A new movement: the view it leaves is one to come back to.
            Some(now) if at - self.at > REST => {
                self.back.push(now);
                self.ahead.clear();
                if self.back.len() > MOST {
                    self.back.remove(0);
                }
            }
            _ => {}
        }
        self.now = Some(cam);
        self.at = at;
    }

    /// The window's clock starts anew: the next change is a movement of its
    /// own.
    pub fn rest(&mut self) {
        self.at = f64::NEG_INFINITY;
    }

    /// Goes one view back (`true`) or forward.
    pub fn step(&mut self, back: bool) -> Option<Camera> {
        let (from, to) = match back {
            true => (&mut self.back, &mut self.ahead),
            false => (&mut self.ahead, &mut self.back),
        };
        let cam = from.pop()?;
        to.extend(self.now);
        self.now = Some(cam);
        self.rest();
        Some(cam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DQuat, DVec3};

    fn cam(x: f64) -> Camera {
        Camera {
            target: DVec3::new(x, 0.0, 0.0),
            rot: DQuat::IDENTITY,
            scale: 2.0,
            eye: super::super::EYE_DISTANCE,
            perspective: false,
        }
    }

    #[test]
    fn a_movement_is_one_step_and_a_new_one_drops_those_ahead() {
        let mut h = History::default();
        h.see(cam(0.0), 0.0);
        // A pan over many frames, a rest, then another.
        for i in 1..=10 {
            h.see(cam(i as f64), 5.0 + 0.02 * i as f64);
        }
        for i in 1..=10 {
            h.see(cam(10.0 + i as f64), 9.0 + 0.02 * i as f64);
        }
        assert_eq!(h.step(true).unwrap().target.x, 10.0);
        h.see(cam(10.0), 9.3);
        assert_eq!(h.step(true).unwrap().target.x, 0.0);
        assert!(h.step(true).is_none());
        assert_eq!(h.step(false).unwrap().target.x, 10.0);
        h.see(cam(-5.0), 9.5);
        assert!(h.step(false).is_none(), "a new movement drops them");
        assert_eq!(h.step(true).unwrap().target.x, 10.0);
    }

    #[test]
    fn a_movement_in_the_next_window_is_a_step_though_its_clock_is_behind() {
        let mut h = History::default();
        h.see(cam(0.0), 9000.0);
        h.rest();
        h.see(cam(1.0), 2.0);
        assert_eq!(h.step(true).unwrap().target.x, 0.0);
    }
}
