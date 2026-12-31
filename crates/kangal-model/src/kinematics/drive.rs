// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving the commands of a mechanism (docs/design/kinematics.md "Moving
//! it"): through the positions between, up to the limit of a joint, to
//! where parts would run into each other, or as far as the parts can go.

use super::follow::Way;
use super::machine::Machine;
use super::{JointId, Motion};
use crate::asm_constraint::options;
use kangal_solve::joint::Coordinate;

/// The furthest a command goes in one solve.
const STEP_ANGLE: f64 = 0.1;
const STEP_LENGTH: f64 = 5.0;

/// The furthest a command of `motion` goes in one solve.
pub(super) fn most(motion: Motion) -> f64 {
    match motion {
        Motion::Angle => STEP_ANGLE,
        Motion::Length => STEP_LENGTH,
    }
}

/// What has a value at any place of a machine.
#[derive(Clone, Copy, Debug)]
pub(super) enum Counted {
    Joint(Coordinate),
    /// The length of a curve up to a point on it, by its number.
    Way(usize),
    /// What is left of open curves that touch, by their number.
    Room(usize),
}

/// How far a motion that no command drives goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stop {
    pub joint: JointId,
    /// The motion as the solver counts it.
    pub at: Counted,
    pub sign: f64,
    pub lower: f64,
    pub upper: f64,
}

/// How a command ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    /// It has the value asked for.
    Target,
    /// The parts can go no further.
    Stuck,
    /// This joint is at its limit.
    Limit(JointId),
    /// Two parts would run into each other.
    Clash,
}

/// How often the way to a limit is halved: 5 mm to a millionth of a
/// micrometre.
const HALVINGS: u32 = 32;
/// And to a clash, which costs more to look for: to a hundredth of a
/// millimetre.
const CLASH_HALVINGS: u32 = 9;

/// Whether the parts of a machine run into each other: asked at every step.
pub type Clashes<'a> = &'a mut dyn FnMut(&Machine) -> bool;

impl Machine {
    pub(super) fn value_of(&self, at: &Counted) -> f64 {
        let poses = self.poses();
        match at {
            Counted::Joint(c) => c.value(&poses),
            Counted::Way(i) => self.rigid.curves.on[*i].value(&poses),
            Counted::Room(i) => self.rigid.curves.touching[*i].room(&poses),
        }
    }

    /// The joint that has gone past a limit since `before`, if one has. (One
    /// that stood past it already may come back.)
    fn past(&self, before: &Machine) -> Option<JointId> {
        let over = |m: &Machine, s: &Stop| {
            let v = s.sign * m.value_of(&s.at);
            (v - s.upper).max(s.lower - v)
        };
        self.stops
            .iter()
            .find(|s| over(self, s) > over(before, s).max(0.0) + 1e-9)
            .map(|s| s.joint)
    }

    /// Takes command `i` to `target` (within its limits), the other
    /// commands held: [`Machine::drive_all`].
    pub fn drive(&mut self, i: usize, target: f64, clashes: Option<Clashes>) -> Reached {
        self.drive_all(&[(i, target)], clashes)
    }

    /// Takes the commands given to their targets (within their limits) at
    /// one time, through the positions between, the others held. Where a
    /// joint meets its limit, `clashes` says that parts run into each
    /// other, or the parts can go no further, it stays just before.
    /// A command that follows another one goes with that one only.
    pub fn drive_all(&mut self, targets: &[(usize, f64)], mut clashes: Option<Clashes>) -> Reached {
        let mut ways: Vec<Way> = Vec::new();
        let mut steps = 0.0_f64;
        for (i, target) in targets {
            let Some(c) = self.commands.get(*i) else {
                return Reached::Stuck;
            };
            if self.leader(*i) != *i {
                continue;
            }
            let target = target.clamp(c.lower, c.upper);
            if target != c.value || !self.followed(*i) {
                let far = (target - c.value).abs() / most(c.motion);
                steps = steps.max(far.ceil()).max(1.0);
                ways.push((*i, c.value, target));
            }
        }
        let steps = self.finer(&ways, steps as usize);
        let start = self.clone();
        // What is free to move on its own is not carried on.
        if self.left > 0 {
            self.last = None;
        }
        // One step a time: the turns of every joint are counted after each.
        for k in 1..=steps {
            let before = self.clone();
            let to = start.on_way(&ways, k as f64 / steps as f64);
            let whole = self.step_to(&to);
            if let Some(joint) = self.past(&before) {
                self.halve(before, HALVINGS, &mut |m, from| m.past(from).is_some());
                return Reached::Limit(joint);
            }
            if let Some(clashes) = &mut clashes {
                if clashes(self) {
                    self.halve(before, CLASH_HALVINGS, &mut |m, _| clashes(m));
                    return Reached::Clash;
                }
            }
            if !whole {
                return Reached::Stuck;
            }
        }
        Reached::Target
    }

    /// One step of [`Machine::drive_all`]; false when only part of it was
    /// made.
    fn step_to(&mut self, targets: &[(usize, f64)]) -> bool {
        let ends: Vec<(usize, f64)> = targets
            .iter()
            .map(|(i, to)| (self.commands[*i].relation, self.commands[*i].sign * to))
            .collect();
        let done = self.rigid.follow(&ends, 1.0, &mut self.last, &options());
        let whole = done.reached >= 1.0;
        for (i, to) in targets {
            let value = &mut self.commands[*i].value;
            *value = if whole {
                *to
            } else {
                *value + (to - *value) * done.reached
            };
        }
        self.remember();
        whole
    }

    /// Goes back towards `before` to the last position `barred` lets it be
    /// in, given the position and `before`.
    fn halve(
        &mut self,
        before: Machine,
        times: u32,
        barred: &mut dyn FnMut(&Machine, &Machine) -> bool,
    ) {
        let ends: Vec<(f64, f64)> = before
            .commands
            .iter()
            .zip(&self.commands)
            .map(|(a, b)| (a.value, b.value))
            .collect();
        let (mut lo, mut hi) = (0.0, 1.0);
        let mut best = before.clone();
        for _ in 0..times {
            let mid = 0.5 * (lo + hi);
            let to: Vec<(usize, f64)> = ends
                .iter()
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(i, (a, b))| (i, a + (b - a) * mid))
                .collect();
            let mut m = best.clone();
            if m.step_to(&to) && !barred(&m, &before) {
                (lo, best) = (mid, m);
            } else {
                hi = mid;
            }
        }
        *self = best;
    }
}
