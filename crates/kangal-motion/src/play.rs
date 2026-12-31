// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pin in a hole that is larger than it (docs/design/motion.md, "Play"):
//! the joint no longer holds the pin in the middle; the wall of the hole
//! pushes it back where it gets there.

use crate::bounce::{loss, press};
use crate::contact::Touch;
use crate::force::{Applied, By, Gathered};
use crate::state::State;
use crate::system::System;
use crate::JointKind;
use glam::DVec3;

/// The play of a joint that turns about an axis or a point. Its first body
/// has the hole, its second the pin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    /// The radius of the hole less that of the pin.
    pub clearance: f64,
    /// The radius of the hole.
    pub radius: f64,
    /// How hard the wall is, force per way.
    pub stiffness: f64,
    /// The part of its speed with which the pin leaves the wall, 0 to 1.
    pub bounce: f64,
    pub friction: f64,
}

impl Play {
    /// Which joints can have it.
    pub fn fits(kind: JointKind) -> bool {
        matches!(
            kind,
            JointKind::Revolute | JointKind::Cylindrical | JointKind::Spherical
        )
    }

    pub(crate) fn is_usable(&self) -> bool {
        let sound = |v: f64| v > 0.0 && v.is_finite();
        sound(self.clearance)
            && sound(self.radius)
            && sound(self.stiffness)
            && (0.0..=1.0).contains(&self.bounce)
            && self.friction >= 0.0
            && self.friction.is_finite()
    }

    /// Adds what the wall does in joint `j`. `met`: how fast it was met.
    pub(crate) fn act(
        &self,
        j: usize,
        (sys, s): (&System, &State),
        (met, slow): (f64, f64),
        out: &mut Gathered,
    ) -> Touch {
        let [a, b] = sys.fitted[j].bodies;
        let [hole, pin] = sys.at(s, j);
        let axis = s.places[a].direction(sys.fitted[j].frame[2]);
        let mut off = pin - hole;
        if sys.model.joints[j].kind != JointKind::Spherical {
            off -= axis * off.dot(axis);
        }
        let way = off.normalize_or_zero();
        let depth = off.length() - self.clearance;
        if depth <= 0.0 || way == DVec3::ZERO {
            return Touch::default();
        }
        // Beside the pin, on the wall.
        let at = pin - off + self.radius * way;
        let speed = |i: usize| s.speeds[i].at(at - s.places[i].at);
        let speed = speed(b) - speed(a);
        let approach = speed.dot(way);
        let p = press(
            self.stiffness,
            depth,
            approach,
            loss(self.bounce),
            met,
            slow,
        );
        let along = speed - approach * way;
        let fast = along.length();
        let rubs = match fast > 0.0 {
            true => self.friction * p.force * (fast / slow).tanh() / fast,
            false => 0.0,
        };
        let force = -p.force * way - rubs * along;
        out.flow.stored += p.stored;
        out.flow.lost += p.lost + rubs * fast * fast;
        for (body, force) in [(b, force), (a, -force)] {
            out.applied.push(Applied {
                by: By::Joint(j),
                body,
                at,
                force,
                moment: DVec3::ZERO,
            });
        }
        Touch {
            approach: Some(approach),
        }
    }
}
