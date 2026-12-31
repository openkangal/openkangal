// SPDX-License-Identifier: AGPL-3.0-or-later
//! What pushes on the bodies besides the joints: forces, springs, dampers
//! and the stops of joints.

use crate::belt::BeltNow;
use crate::bounce::{loss, press};
use crate::equation::Measure;
use crate::state::State;
use crate::{Along, Effort, Now};
use glam::DVec3;

/// What a force comes from; the number is the place in the list of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Joint(usize),
    Coupling(usize),
    Drive(usize),
    Push(usize),
    Spring(usize),
    JointSpring(usize),
    /// Of the joint with this number.
    Friction(usize),
    Stop(usize),
    Contact(usize),
    /// The flanks of two wheels.
    Teeth(usize),
    Belt(usize),
    Cam(usize),
}

/// A force and a moment on a body, in the directions of the space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Applied {
    pub by: By,
    pub body: usize,
    /// Where it acts now.
    pub at: DVec3,
    pub force: DVec3,
    /// About `at`.
    pub moment: DVec3,
}

/// A force and a moment on a body from outside.
#[derive(Clone, Debug)]
pub struct Push {
    pub name: String,
    pub body: usize,
    /// Where, in the position of the model; it moves with the body.
    pub at: DVec3,
    pub force: DVec3,
    pub moment: DVec3,
    /// The directions turn with the body.
    pub turns: bool,
    /// How many times it acts.
    pub course: Effort,
    /// The motion of a joint `course` goes by, besides the time.
    pub by: Option<(usize, Along)>,
}

/// A spring with a damper between a point of each of two bodies.
#[derive(Clone, Debug)]
pub struct Spring {
    pub name: String,
    pub bodies: [usize; 2],
    /// In the position of the model.
    pub points: [DVec3; 2],
    pub stiffness: f64,
    pub damping: f64,
    /// Its length without force.
    pub length: f64,
}

/// A spring with a damper about or along the axis of a joint.
#[derive(Clone, Debug)]
pub struct JointSpring {
    pub name: String,
    pub joint: usize,
    pub along: Along,
    pub stiffness: f64,
    pub damping: f64,
    /// The value of the joint without force.
    pub free_at: f64,
}

/// How far a joint goes: from there on it meets a spring.
#[derive(Clone, Debug)]
pub struct Stop {
    pub name: String,
    pub joint: usize,
    pub along: Along,
    /// Infinite: none on this side.
    pub lower: f64,
    pub upper: f64,
    pub stiffness: f64,
    /// The part of its speed with which it leaves, 0 to 1.
    pub bounce: f64,
}

/// Energies and powers that go with forces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Flow {
    /// Energy that springs hold.
    pub stored: f64,
    /// Power brought in by drives and forces from outside.
    pub given: f64,
    /// Power taken for good.
    pub lost: f64,
}

/// The forces gathered at one moment.
#[derive(Clone, Debug, Default)]
pub(crate) struct Gathered {
    pub applied: Vec<Applied>,
    pub flow: Flow,
    /// The force along the line of action of each pair of wheels.
    pub teeth: Vec<f64>,
    pub belts: Vec<BeltNow>,
    /// How fast the unstretched lengths in the spans of all belts change.
    pub ropes: Vec<f64>,
    /// The push of each cam.
    pub cams: Vec<f64>,
}

impl Gathered {
    /// `size` along `measure`: a pull that makes it larger. `at` says where
    /// on each body it is told.
    pub fn along(&mut self, s: &State, by: By, measure: &Measure, size: f64, at: [DVec3; 2]) {
        for (g, at) in measure.slopes(&s.places).into_iter().zip(at) {
            let force = size * g.along;
            let arm = at - s.places[g.body].at;
            self.applied.push(Applied {
                by,
                body: g.body,
                at,
                force,
                moment: size * g.turning - arm.cross(force),
            });
        }
    }
}

impl Push {
    pub(crate) fn act(&self, i: usize, s: &State, centre: DVec3, now: Now, out: &mut Gathered) {
        let place = &s.places[self.body];
        let times = self.course.at(now);
        let now = |d: DVec3| times * if self.turns { place.direction(d) } else { d };
        let arm = place.direction(self.at - centre);
        let (force, moment) = (now(self.force), now(self.moment));
        let speed = &s.speeds[self.body];
        out.flow.given += force.dot(speed.at(arm)) + moment.dot(speed.turning);
        out.applied.push(Applied {
            by: By::Push(i),
            body: self.body,
            at: place.at + arm,
            force,
            moment,
        });
    }
}

impl Spring {
    pub(crate) fn act(&self, i: usize, s: &State, centres: [DVec3; 2], out: &mut Gathered) {
        let arm = |k: usize| s.places[self.bodies[k]].direction(self.points[k] - centres[k]);
        let arms = [arm(0), arm(1)];
        let at = [0, 1].map(|k| s.places[self.bodies[k]].at + arms[k]);
        let speed = [0, 1].map(|k| s.speeds[self.bodies[k]].at(arms[k]));
        let apart = at[1] - at[0];
        let length = apart.length();
        let way = apart.try_normalize().unwrap_or(DVec3::ZERO);
        let parting = way.dot(speed[1] - speed[0]);
        let longer = length - self.length;
        // A pull between the two is positive.
        let pull = self.stiffness * longer + self.damping * parting;
        out.flow.stored += 0.5 * self.stiffness * longer * longer;
        out.flow.lost += self.damping * parting * parting;
        for (k, sign) in [(0, 1.0), (1, -1.0)] {
            out.applied.push(Applied {
                by: By::Spring(i),
                body: self.bodies[k],
                at: at[k],
                force: sign * pull * way,
                moment: DVec3::ZERO,
            });
        }
    }
}

impl JointSpring {
    /// The effort along its motion, which stands at `value`.
    pub(crate) fn effort(&self, value: f64, speed: f64, flow: &mut Flow) -> f64 {
        let off = value - self.free_at;
        flow.stored += 0.5 * self.stiffness * off * off;
        flow.lost += self.damping * speed * speed;
        -self.stiffness * off - self.damping * speed
    }
}

impl Stop {
    /// How far the motion is beyond the stop, and how fast it goes further.
    pub(crate) fn beyond(&self, value: f64, speed: f64) -> (f64, f64) {
        if value > self.upper {
            (value - self.upper, speed)
        } else {
            (self.lower - value, -speed)
        }
    }

    pub(crate) fn effort(&self, now: [f64; 2], met: f64, slow: f64, flow: &mut Flow) -> f64 {
        let (depth, speed) = self.beyond(now[0], now[1]);
        let p = press(self.stiffness, depth, speed, loss(self.bounce), met, slow);
        flow.stored += p.stored;
        flow.lost += p.lost;
        if now[0] > self.upper {
            -p.force
        } else {
            p.force
        }
    }
}
