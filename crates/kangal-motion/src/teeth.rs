// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two toothed wheels that push each other through their flanks
//! (docs/design/motion.md, "Teeth"): along the line of action, with play
//! between the flanks, teeth that give way and an error of their shape. So
//! the bearings get what the teeth push apart and along, which the exact ratio
//! of a [`crate::Coupling`] leaves out.

use crate::bounce::{loss, press};
use crate::contact::Touch;
use crate::force::{Applied, By, Gathered};
use crate::state::State;
use crate::system::System;
use crate::{Along, Model, MotionError};
use glam::DVec3;
use std::f64::consts::TAU;
use std::sync::Arc;

/// How stiff a pair of wheels is along the line of action.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshStiffness {
    Even(f64),
    /// In the middle of equal parts of a pitch, that of the first wheel; the
    /// same with each tooth.
    OverPitch(Arc<[f64]>),
}

impl MeshStiffness {
    pub fn mean(&self) -> f64 {
        match self {
            MeshStiffness::Even(k) => *k,
            MeshStiffness::OverPitch(all) => all.iter().sum::<f64>() / all.len() as f64,
        }
    }

    /// At `q` pitches, and how it changes with it.
    fn at(&self, q: f64) -> [f64; 2] {
        match self {
            MeshStiffness::Even(k) => [*k, 0.0],
            MeshStiffness::OverPitch(all) => {
                let n = all.len();
                let at = q.rem_euclid(1.0) * n as f64 - 0.5;
                let i = at.floor();
                let of = |k: f64| all[k.rem_euclid(n as f64) as usize % n];
                let (a, b) = (of(i), of(i + 1.0));
                [a + (at - i) * (b - a), (b - a) * n as f64]
            }
        }
    }
}

/// How the flanks meet.
#[derive(Clone, Debug)]
pub enum Flanks {
    /// They keep the exact ratio of the coupling with this number, which
    /// stays in the model; what they push apart is added to it.
    Exact { coupling: usize },
    Give {
        stiffness: MeshStiffness,
        /// Between the flanks along the line of action.
        play: f64,
        /// The part of its speed with which a flank leaves another, 0 to 1.
        bounce: f64,
        /// The teeth of the first wheel.
        teeth: u32,
        /// How far the flanks are off, along the line of action, and how often
        /// that comes with each turn of the first wheel.
        error: [f64; 2],
    },
}

/// Two wheels with teeth, each on a joint that lets it turn; both joints have
/// one body in common, which holds the wheels apart.
#[derive(Clone, Debug)]
pub struct Teeth {
    pub name: String,
    pub joints: [usize; 2],
    /// Of the pitch circles, whose sum is the distance of the axes; one with
    /// inner teeth is below 0.
    pub radii: [f64; 2],
    /// The angle of pressure, square to the teeth, radians.
    pub pressure: f64,
    /// The angle of the teeth to the axis; above 0 the first wheel, turning
    /// forwards, pushes the second along the axis.
    pub helix: f64,
    pub flanks: Flanks,
}

/// Its bodies as the equations have them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FittedTeeth {
    /// The wheels, then what holds them.
    bodies: [usize; 3],
    /// Which side of its joint each wheel is on.
    sides: [usize; 2],
    /// The sense in which the angle of each joint counts about the axis.
    senses: [f64; 2],
    /// How far the first wheel stands before the second along the axis.
    beside: f64,
}

/// Axes further from parallel than this, as a sine, are not.
const PARALLEL: f64 = 1e-6;
/// The radii and the distance of the axes may differ by this part.
const APART: f64 = 1e-3;

/// Where the teeth are now.
struct Now {
    /// The pitch point.
    at: DVec3,
    /// The way in which the first wheel pushes the second, driving forwards
    /// and backwards.
    ways: [DVec3; 2],
    axis: DVec3,
    /// How far the flanks went along the line of action, and how far the
    /// axes went apart along it.
    way: f64,
    apart: f64,
    /// The angle of the first wheel.
    turned: f64,
}

impl Teeth {
    /// How its joints and bodies stand in `model`.
    pub(crate) fn fit(&self, model: &Model) -> Result<FittedTeeth, MotionError> {
        let bad = |why: &str| Err(MotionError::BadValue(format!("{}: {why}", self.name)));
        let [a, b] = self.joints.map(|j| model.joints[j].bodies);
        let Some(&common) = a.iter().find(|i| b.contains(i)) else {
            return bad("wheels that no part holds both");
        };
        let side = |own: [usize; 2]| usize::from(own[0] == common);
        let sides = [side(a), side(b)];
        let axis = |k: usize| model.joints[self.joints[k]].axis.normalize_or_zero();
        if axis(0).cross(axis(1)).length() > PARALLEL {
            return bad("wheels whose axes are not parallel");
        }
        // Forwards is the way the joint of the first wheel counts it.
        let z = axis(0) * sense(sides[0]);
        let senses = [1.0, axis(1).dot(z).signum() * sense(sides[1])];
        let [p, q] = self.joints.map(|j| model.joints[j].at);
        let off = q - p;
        let distance = (off - z * off.dot(z)).length();
        let sum: f64 = self.radii.iter().sum();
        if (sum.abs() - distance).abs() > APART * distance {
            return bad("pitch circles that do not touch");
        }
        Ok(FittedTeeth {
            bodies: [a[sides[0]], b[sides[1]], common],
            sides,
            senses,
            beside: (p - q).dot(z),
        })
    }

    /// The ratio of a [`crate::Coupling`] of its two joints, in their order,
    /// that keeps the pitch circles rolling on each other.
    pub fn ratio(&self, model: &Model) -> Result<f64, MotionError> {
        let f = self.fit(model)?;
        Ok(self.radii[1] * f.senses[1] / (self.radii[0] * f.senses[0]))
    }

    pub(crate) fn check(&self, model: &Model) -> bool {
        let turns = |j: &usize| (model.joints.get(*j)).is_some_and(|j| j.has(Along::Turn));
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        let radii = self.radii.iter().all(|r| r.is_finite() && *r != 0.0);
        let angles = self.pressure > 0.0 && self.pressure < 1.0 && self.helix.abs() < 1.2;
        if !self.joints.iter().all(turns) {
            return false;
        }
        let flanks = match &self.flanks {
            Flanks::Exact { coupling } => {
                let own = |c: &crate::Coupling| {
                    let ends = [c.first, c.second];
                    let turn = |j: usize| ends.contains(&(j, Along::Turn));
                    self.joints.iter().all(|j| turn(*j))
                };
                // Along the axis such a pair pushes, but does not hold.
                let slides = |j: &usize| model.joints[*j].has(Along::Slide);
                let stays = self.helix == 0.0 || !self.joints.iter().any(slides);
                stays && model.couplings.get(*coupling).is_some_and(own)
            }
            Flanks::Give {
                stiffness,
                play,
                bounce,
                teeth,
                error,
            } => {
                let stiff = match stiffness {
                    MeshStiffness::Even(k) => *k > 0.0 && k.is_finite(),
                    MeshStiffness::OverPitch(all) => {
                        !all.is_empty() && all.iter().all(|k| *k > 0.0 && k.is_finite())
                    }
                };
                let bounce = (0.0..=1.0).contains(bounce);
                stiff && sound(*play) && bounce && *teeth > 0 && error.iter().all(|e| sound(*e))
            }
        };
        let apart = self.radii[0] + self.radii[1] != 0.0;
        self.joints[0] != self.joints[1] && radii && apart && angles && flanks
    }

    fn now(&self, f: &FittedTeeth, sys: &System, s: &State) -> Now {
        let [j, k] = self.joints;
        let own = |j: usize, side: usize| sys.at(s, j)[side];
        let centres = [own(j, f.sides[0]), own(k, f.sides[1])];
        let first = &sys.fitted[j];
        let axis = s.places[first.bodies[0]].direction(first.frame[2]) * sense(f.sides[0]);
        let off = centres[1] - centres[0];
        let sum = self.radii[0] + self.radii[1];
        let to = (off - axis * off.dot(axis)).normalize_or_zero() * sum.signum();
        let forwards = axis.cross(to);
        let (sin, cos) = self.pressure.sin_cos();
        let (hs, hc) = self.helix.sin_cos();
        let along = cos * hc * forwards + cos * hs * axis;
        let turned = [0, 1].map(|i| f.senses[i] * sys.fitted[self.joints[i]].turn().value(s));
        let rolled = self.radii[0] * turned[0] + self.radii[1] * turned[1];
        let slid = -off.dot(axis) - f.beside;
        Now {
            at: centres[0] + self.radii[0] * to,
            ways: [along + sin * to, sin * to - along],
            axis,
            way: cos * hc * rolled + cos * hs * slid,
            apart: sin * (off.dot(to) - sum),
            turned: turned[0],
        }
    }

    /// Adds its forces. `met`: the speed at which the flanks met. The force
    /// along the line of action is told, above 0 where the first wheel drives
    /// forwards.
    pub(crate) fn act(
        &self,
        i: usize,
        (sys, f, s): (&System, &FittedTeeth, &State),
        (met, slow): (f64, f64),
        out: &mut Gathered,
    ) -> (Touch, f64) {
        let Flanks::Give {
            stiffness,
            play,
            bounce,
            teeth,
            error,
        } = &self.flanks
        else {
            return (Touch::default(), 0.0);
        };
        let now = self.now(f, sys, s);
        let speed = |k: usize| {
            let b = f.bodies[k];
            s.speeds[b].at(now.at - s.places[b].at)
        };
        let parting = speed(0) - speed(1);
        // Of the first wheel against what holds it.
        let turning = s.speeds[f.bodies[0]].turning - s.speeds[f.bodies[2]].turning;
        let turning = turning.dot(now.axis);
        let [size, often] = *error;
        let (off, goes) = (often * now.turned).sin_cos();
        let (off, goes) = (size * off, size * often * goes * turning);
        let pitches = f64::from(*teeth) / TAU;
        let [k, changes] = stiffness.at(now.turned * pitches);
        let (mut touch, mut told) = (Touch::default(), 0.0);
        for (way, sign) in now.ways.into_iter().zip([1.0, -1.0]) {
            let depth = sign * (now.way - off) - 0.5 * play - now.apart;
            if depth <= 0.0 {
                continue;
            }
            let approach = parting.dot(way) - sign * goes;
            touch.approach = Some(approach);
            let p = press(k, depth, approach, loss(*bounce), met, slow);
            out.flow.stored += p.stored;
            out.flow.lost += p.lost;
            // What the error of the flanks and the change of the stiffness
            // put into the spring comes from no speed of the wheels.
            out.flow.given += 0.5 * changes * pitches * turning * depth * depth;
            out.flow.given -= p.force * sign * goes;
            told = sign * p.force;
            for (b, force) in [(f.bodies[0], -p.force * way), (f.bodies[1], p.force * way)] {
                out.applied.push(Applied {
                    by: By::Teeth(i),
                    body: b,
                    at: now.at,
                    force,
                    moment: DVec3::ZERO,
                });
            }
        }
        (touch, told)
    }

    /// With an exact ratio: the forces of the teeth in the place of the pure
    /// moments `effort` of the coupling on its two joints. They move nothing
    /// otherwise.
    pub(crate) fn replace(
        &self,
        i: usize,
        (sys, f, s): (&System, &FittedTeeth, &State),
        efforts: [f64; 2],
        out: &mut Gathered,
    ) -> f64 {
        let now = self.now(f, sys, s);
        let (cos, hc) = (self.pressure.cos(), self.helix.cos());
        // On each wheel, about the axis.
        let moments = [0, 1].map(|k| efforts[k] * f.senses[k]);
        let push = -moments[0] / (self.radii[0] * cos * hc);
        let way = if push > 0.0 { now.ways[0] } else { now.ways[1] };
        let force = push.abs() * way;
        let turns = [
            -moments[0] * now.axis,
            -moments[1] * now.axis,
            (moments[0] + moments[1]) * now.axis,
        ];
        let forces = [-force, force, DVec3::ZERO];
        for ((body, force), moment) in f.bodies.into_iter().zip(forces).zip(turns) {
            out.applied.push(Applied {
                by: By::Teeth(i),
                body,
                at: now.at,
                force,
                moment,
            });
        }
        push
    }

    /// How fast the two wheels swing against each other through their teeth,
    /// 1/s, when nothing else holds them; none for an exact ratio.
    pub fn own_swing(&self, model: &Model) -> Option<f64> {
        let Flanks::Give { stiffness, .. } = &self.flanks else {
            return None;
        };
        let f = self.fit(model).ok()?;
        let mut light = 0.0;
        for k in 0..2 {
            let b = &model.bodies[f.bodies[k]];
            if b.fixed {
                continue;
            }
            let j = &model.joints[self.joints[k]];
            let z = j.axis.normalize_or_zero();
            let arm = (b.centre - j.at).cross(z).length();
            let inertia = z.dot(b.inertia * z) + b.mass * arm * arm;
            let base = self.radii[k] * self.pressure.cos() * self.helix.cos();
            light += base * base / inertia;
        }
        Some((stiffness.mean() * light).sqrt() / TAU)
    }
}

/// The angle of a joint counts that of its second body.
fn sense(side: usize) -> f64 {
    if side == 1 {
        1.0
    } else {
        -1.0
    }
}
