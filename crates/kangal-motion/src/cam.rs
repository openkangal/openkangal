// SPDX-License-Identifier: AGPL-3.0-or-later
//! A roller on a cam (docs/design/motion.md, "Cams"): its middle stays on a
//! line around the axis of the cam, told by its distance over the angle. The
//! push is square to that line, so the guide of the follower gets its share.

use crate::bounce::{loss, press};
use crate::contact::Touch;
use crate::equation::{Measure, On, Slope};
use crate::force::{By, Gathered};
use crate::state::{Place, State};
use crate::system::System;
use crate::{Law, MotionError};
use glam::DVec3;
use std::sync::Arc;

/// What holds the roller on its cam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnCam {
    /// It runs in a groove: guided on both sides.
    Both,
    /// Only the cam pushes: something else has to press the roller on it, or
    /// it leaves. The stiffness is force per way straight from the axis.
    Pushed { stiffness: f64, bounce: f64 },
}

/// A cam and the roller on it, told in the position of the model, where they
/// touch.
#[derive(Clone, Debug)]
pub struct Cam {
    pub name: String,
    /// The cam and the body of the roller.
    pub bodies: [usize; 2],
    /// The axis of the cam; its angle counts about it.
    pub at: DVec3,
    pub axis: DVec3,
    /// The angle of the cam in the position of the model.
    pub angle: f64,
    /// The middle of the roller.
    pub roller: DVec3,
    /// How far the roller is lifted over the angle at which each place of the
    /// cam comes to where the roller is in the model.
    pub lift: Law,
    pub held: OnCam,
}

/// The line the middle of the roller stays on.
#[derive(Clone, Debug)]
pub(crate) struct Rim {
    on: On,
    /// Towards the roller in the model, square to it, and the axis; of the
    /// cam.
    frame: [DVec3; 3],
    roller: On,
    angle: f64,
    /// The distance of the roller from the axis at a lift of 0.
    base: f64,
    lift: Law,
}

/// Where the roller is on it.
struct There {
    /// How far outside the line.
    off: f64,
    /// How that changes with the place of the roller, of the cam.
    way: DVec3,
    far: f64,
    /// The directions out and around, of the cam.
    out: DVec3,
    around: DVec3,
    lift: [f64; 3],
}

impl Rim {
    fn there(&self, places: &[Place]) -> There {
        let (a, b) = (&places[self.on.body], &places[self.roller.body]);
        let to = a.back(b.point(self.roller.point) - a.point(self.on.point));
        let [x, y, z] = self.frame;
        let (u, v) = (to.dot(x), to.dot(y));
        let far = u.hypot(v);
        let out = (u * x + v * y).normalize_or_zero();
        let around = z.cross(out);
        let lift = self.lift.at(self.angle - v.atan2(u));
        There {
            off: far - self.base - lift[0],
            way: out + lift[1] / far * around,
            far,
            out,
            around,
            lift,
        }
    }

    /// The same as a distance along a direction that turns with the cam.
    fn along(&self, way: DVec3) -> Measure {
        Measure::Along {
            from: self.on,
            to: self.roller,
            axis: way,
        }
    }

    pub fn value(&self, places: &[Place]) -> f64 {
        self.there(places).off
    }

    pub fn slopes(&self, places: &[Place]) -> [Slope; 2] {
        self.along(self.there(places).way).slopes(places)
    }

    /// The bend of the line adds to what a fixed direction would give.
    pub fn drift(&self, s: &State) -> f64 {
        let now = self.there(&s.places);
        let (a, b) = (self.on.body, self.roller.body);
        let (pa, pb) = (&s.places[a], &s.places[b]);
        let at = pb.point(self.roller.point);
        let speed = s.speeds[b].at(at - pb.at) - s.speeds[a].at(at - pa.at);
        let speed = pa.back(speed);
        let (out, around) = (speed.dot(now.out), speed.dot(now.around));
        let [_, slope, bend] = now.lift;
        let square = now.far * now.far;
        self.along(now.way).drift(s) + around * around / now.far
            - bend * around * around / square
            - 2.0 * slope * out * around / square
    }

    /// The middle of the roller, and how much a push of 1 along the measure
    /// is on it.
    pub fn at(&self, places: &[Place]) -> (DVec3, f64) {
        let at = places[self.roller.body].point(self.roller.point);
        (at, self.there(places).way.length())
    }
}

impl Cam {
    pub(crate) fn is_usable(&self) -> bool {
        let held = match self.held {
            OnCam::Both => true,
            OnCam::Pushed { stiffness, bounce } => {
                stiffness > 0.0 && stiffness.is_finite() && (0.0..=1.0).contains(&bounce)
            }
        };
        let told = [self.at, self.axis, self.roller]
            .iter()
            .all(|v| v.is_finite());
        held && told && self.angle.is_finite()
    }

    /// `centres`: of mass, in the position of the model.
    pub(crate) fn rim(&self, centres: &[DVec3]) -> Result<Rim, MotionError> {
        let bad = |why: &str| MotionError::BadValue(format!("{}: {why}", self.name));
        let axis = self.axis.try_normalize();
        let z = axis.ok_or_else(|| bad("a cam without an axis"))?;
        let to = self.roller - self.at;
        let to = to - z * to.dot(z);
        let x = to.try_normalize();
        let x = x.ok_or_else(|| bad("a roller on the axis of its cam"))?;
        let base = to.length() - self.lift.at(self.angle)[0];
        let on = |k: usize, at: DVec3| On {
            body: self.bodies[k],
            point: at - centres[self.bodies[k]],
        };
        Ok(Rim {
            on: on(0, self.at),
            frame: [x, z.cross(x), z],
            roller: on(1, self.roller),
            angle: self.angle,
            base,
            lift: self.lift.clone(),
        })
    }

    /// The distance of the middle of the roller from the axis at a lift of 0.
    pub fn base(&self) -> f64 {
        let z = self.axis.normalize_or_zero();
        let to = self.roller - self.at;
        (to - z * to.dot(z)).length() - self.lift.at(self.angle)[0]
    }

    /// Adds the push of a cam that does not hold its roller back.
    pub(crate) fn act(
        &self,
        i: usize,
        (sys, s): (&System, &State),
        (met, slow): (f64, f64),
        out: &mut Gathered,
    ) -> Touch {
        let rim: &Arc<Rim> = &sys.rims[i];
        let OnCam::Pushed { stiffness, bounce } = self.held else {
            out.cams.push(0.0);
            return Touch::default();
        };
        let measure = Measure::Rim(rim.clone());
        let depth = -measure.value(s);
        if depth <= 0.0 {
            out.cams.push(0.0);
            return Touch::default();
        }
        let approach = -measure.rate(s);
        let p = press(stiffness, depth, approach, loss(bounce), met, slow);
        out.flow.stored += p.stored;
        out.flow.lost += p.lost;
        let (at, much) = rim.at(&s.places);
        out.along(s, By::Cam(i), &measure, p.force, [at; 2]);
        out.cams.push(p.force * much);
        Touch {
            approach: Some(approach),
        }
    }
}
