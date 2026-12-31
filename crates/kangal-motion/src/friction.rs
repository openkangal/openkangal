// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction in a joint: Coulomb's law on the forces the joint carries, with
//! a steady drag and a damper beside it (docs/design/motion.md, "Friction").

use crate::force::{Applied, By, Gathered};
use crate::{Joint, JointKind};
use glam::DVec3;

/// What a joint takes from the motion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Friction {
    /// Of the surfaces that slide; standing and sliding alike.
    pub coefficient: f64,
    /// Of the pin, ball or thread: how far from the axis they slide.
    pub radius: f64,
    /// Of the bearing or guide: what is bent in it presses at its two ends.
    /// 0: moments across the axis press nothing.
    pub length: f64,
    /// A moment (of a slide a force) against the motion, whatever the joint
    /// carries.
    pub drag: f64,
    /// The same per speed.
    pub damping: f64,
}

/// The rim of a pin whose radius is not told.
const RIM: f64 = 100.0;

/// What a joint carries and how it moves: on its second body, in the
/// directions of the space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rubbing {
    pub at: DVec3,
    pub axis: DVec3,
    pub force: DVec3,
    pub moment: DVec3,
    pub sliding: DVec3,
    pub turning: DVec3,
}

impl Friction {
    pub(crate) fn is_usable(&self) -> bool {
        let all = [
            self.coefficient,
            self.radius,
            self.length,
            self.drag,
            self.damping,
        ];
        all.iter().all(|v| v.is_finite() && *v >= 0.0)
    }

    /// Does it depend on what the joint carries?
    pub(crate) fn is_of_load(&self) -> bool {
        self.coefficient > 0.0
    }

    /// The force between the surfaces, taken together.
    fn pressing(&self, kind: JointKind, r: &Rubbing) -> f64 {
        let across = |v: DVec3| (v - r.axis * v.dot(r.axis)).length();
        let ends = |arm: f64, moment: f64| if arm > 0.0 { moment / arm } else { 0.0 };
        let bent = ends(0.5 * self.length, across(r.moment));
        match kind {
            JointKind::Rigid => 0.0,
            JointKind::Spherical | JointKind::Universal => r.force.length(),
            JointKind::Planar => r.force.dot(r.axis).abs(),
            JointKind::Cylindrical => across(r.force) + bent,
            JointKind::Prismatic => {
                across(r.force) + bent + ends(self.radius, r.moment.dot(r.axis).abs())
            }
            JointKind::Revolute | JointKind::Screw { .. } => {
                across(r.force) + r.force.dot(r.axis).abs() + bent
            }
        }
    }

    /// Adds what joint `i` takes. `slow`: see [`crate::Model::slow`].
    pub(crate) fn act(&self, i: usize, joint: &Joint, r: &Rubbing, slow: f64, out: &mut Gathered) {
        // Against the motion, of full size once it is faster than `slow`.
        let against = |v: DVec3, speed: f64| {
            if speed > 0.0 {
                -v * ((speed / slow).tanh() / speed)
            } else {
                DVec3::ZERO
            }
        };
        let rim = self.radius * r.turning;
        let speed = (r.sliding.length_squared() + rim.length_squared()).sqrt();
        let size = self.coefficient * self.pressing(joint.kind, r);
        let mut force = size * against(r.sliding, speed);
        let mut moment = size * self.radius * against(rim, speed);
        // A turn is compared with `slow` as a way on the rim.
        let arm = if self.radius > 0.0 { self.radius } else { RIM };
        match joint.kind {
            JointKind::Rigid => {}
            JointKind::Prismatic => {
                let v = r.sliding;
                force += self.drag * against(v, v.length()) - self.damping * v;
            }
            _ => {
                let w = r.turning;
                let turned = against(w, arm * w.length()) * arm;
                moment += self.drag * turned - self.damping * w;
            }
        }
        out.flow.lost -= force.dot(r.sliding) + moment.dot(r.turning);
        for (body, sign) in [(joint.bodies[1], 1.0), (joint.bodies[0], -1.0)] {
            out.applied.push(Applied {
                by: By::Friction(i),
                body,
                at: r.at,
                force: sign * force,
                moment: sign * moment,
            });
        }
    }
}
