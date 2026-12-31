// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part on a hinge that the grains move: a flap, an idler, a bucket
//! (docs/design/bulk-grains-in-depth.md).

use super::{Pose, Wall};
use crate::error::ParticleError;
use glam::{DQuat, DVec3};

/// It turns about a line, by its weight and what pushes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hinge {
    pub point: DVec3,
    pub axis: DVec3,
    /// kg, and where its middle is as designed.
    pub mass: f64,
    pub middle: DVec3,
    /// About the line, kg·m².
    pub inertia: f64,
    /// Against turning, N·m·s, and back to where it was designed, N·m by rad.
    pub slows: f64,
    pub spring: f64,
    /// It stops here, rad from where it was designed.
    pub stops: [f64; 2],
}

/// Where it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Swung {
    /// rad and rad/s.
    pub angle: f64,
    pub speed: f64,
    /// N·m from the grains.
    pub pushed: f64,
}

impl Hinge {
    /// On the closed part `wall` of this density, kg/m³, without a spring.
    pub fn of(wall: &Wall, density: f64, point: DVec3, axis: DVec3) -> Hinge {
        let (volume, middle) = wall.volume();
        Hinge {
            point,
            axis,
            mass: volume * density,
            middle,
            inertia: wall.inertia(point, axis) * density,
            slows: 0.0,
            spring: 0.0,
            stops: [f64::NEG_INFINITY, f64::INFINITY],
        }
    }

    /// Turned by `angle`.
    pub fn pose(&self, angle: f64) -> Pose {
        let turn = DQuat::from_axis_angle(self.axis, angle);
        Pose {
            turn,
            shift: self.point - turn * self.point,
        }
    }

    pub(crate) fn check(&self) -> Result<(), ParticleError> {
        let good = self.point.is_finite()
            && self.axis.is_normalized()
            && self.mass > 0.0
            && self.inertia > 0.0
            && self.inertia.is_finite()
            && self.slows >= 0.0
            && self.spring >= 0.0
            && self.stops[0] <= 0.0
            && self.stops[1] >= 0.0;
        match good {
            true => Ok(()),
            false => ParticleError::input(
                "a part that swings needs a closed skin, weight and stops on both sides of where \
                 it hangs",
            ),
        }
    }

    /// N·m about the line.
    fn moment(&self, now: &Swung, gravity: DVec3) -> f64 {
        let arm = self.pose(now.angle).out(self.middle) - self.point;
        let weight = arm.cross(gravity * self.mass).dot(self.axis);
        now.pushed + weight - self.slows * now.speed - self.spring * now.angle
    }

    /// The first half of a step, and all of its way.
    pub(crate) fn set_off(&self, now: &mut Swung, gravity: DVec3, dt: f64) {
        now.speed += self.moment(now, gravity) * 0.5 * dt / self.inertia;
        now.angle += now.speed * dt;
        let [lo, hi] = self.stops;
        // A stop takes all of the speed.
        if now.angle <= lo {
            (now.angle, now.speed) = (lo, now.speed.max(0.0));
        }
        if now.angle >= hi {
            (now.angle, now.speed) = (hi, now.speed.min(0.0));
        }
    }

    /// The second half, with the pushes of its end.
    pub(crate) fn arrive(&self, now: &mut Swung, gravity: DVec3, dt: f64) {
        now.speed += self.moment(now, gravity) * 0.5 * dt / self.inertia;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.2 m long, 1 kg; 2 N level at 0.15 m from the line hold it at 17.00965
    /// degrees.
    #[test]
    fn a_flap_comes_to_rest_where_push_and_weight_balance() {
        let flap = Hinge {
            point: DVec3::ZERO,
            axis: DVec3::NEG_Y,
            mass: 1.0,
            middle: DVec3::NEG_Z * 0.1,
            inertia: 0.04 / 3.0,
            slows: 0.02,
            spring: 0.0,
            stops: [-1.0, 1.0],
        };
        flap.check().unwrap();
        let gravity = DVec3::NEG_Z * 9.80665;
        let push = |now: &Swung| {
            let at = flap.pose(now.angle).out(DVec3::NEG_Z * 0.15);
            at.cross(DVec3::X * 2.0).dot(flap.axis)
        };
        let (mut now, dt) = (Swung::default(), 1e-3);
        now.pushed = push(&now);
        for _ in 0..60_000 {
            flap.set_off(&mut now, gravity, dt);
            now.pushed = push(&now);
            flap.arrive(&mut now, gravity, dt);
        }
        assert!((now.angle.to_degrees() - 17.009_65).abs() < 1e-4, "{now:?}");
        // A stop holds it earlier.
        let held = Hinge {
            stops: [0.0, 0.1],
            ..flap
        };
        now = Swung::default();
        for _ in 0..5_000 {
            held.set_off(&mut now, gravity, dt);
            now.pushed = push(&now);
            held.arrive(&mut now, gravity, dt);
        }
        assert_eq!(now.angle, 0.1);
    }
}
