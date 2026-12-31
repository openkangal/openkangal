// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way, the speed and the acceleration of a joint or a point while a
//! mechanism moves (docs/design/kinematics.md "Graph").
//!
//! The speeds are not read off neighbouring places: they follow from the
//! derivative of the equations of the joints at each place
//! (`kangal_solve::rigid_rates`). The acceleration is the change of that
//! speed along the motion itself, taken over a hair's way to both sides.

use super::command_law::Laws;
use super::machine::Machine;
use super::range::positions;
use super::{JointId, Mechanism, Motion};
use crate::asm_constraint::options;
use crate::params::expr::FormulaError;
use crate::product::ComponentId;
use glam::DVec3;
use kangal_solve::joint::Coordinate;
use kangal_solve::rigid::{Pose, Rigid};
use kangal_solve::rigid_rates::Rate;
use kangal_solve::track::OnTrack;

/// What a curve is of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Of {
    /// The angle (radians) or the length (mm) of a joint.
    Joint(JointId, Motion),
    /// A point of a part, given where it is now, mm.
    Point(ComponentId, DVec3),
}

/// How the mechanism moves.
pub enum Way<'a> {
    /// Command `command` goes evenly from its lower to its upper limit in
    /// this time, the others held.
    Even { command: usize, seconds: f64 },
    /// Every command follows its law for this time.
    Laws { laws: &'a Laws, seconds: f64 },
}

/// One place of the motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Seconds from the start.
    pub time: f64,
    /// What the curve is drawn over, when that is not the time.
    pub over: f64,
    /// The value of the joint in x, or the point.
    pub at: DVec3,
    /// Its speed and its acceleration, a second; `None` where the parts
    /// stand so that the joints do not tell them.
    pub rates: Option<[DVec3; 2]>,
}

/// What a value is read from at any pose.
#[derive(Clone)]
enum Probe {
    Joint(Coordinate, f64),
    /// The length of a curve up to a point on it.
    Way(OnTrack, f64),
    Point(usize, DVec3),
}

impl Probe {
    fn of(machine: &Machine, m: &Mechanism, of: Of) -> Option<Probe> {
        match of {
            Of::Joint(id, motion) => {
                let sign = if m.joint(id)?.reversed { -1.0 } else { 1.0 };
                if let Some(on) = machine.way_of(id) {
                    return Some(Probe::Way(on.clone(), sign));
                }
                let axis = machine.axis(id)?;
                let along = match motion {
                    Motion::Angle => axis.turn,
                    Motion::Length => axis.slide,
                };
                Some(Probe::Joint(along, sign))
            }
            Of::Point(part, at) => {
                let body = machine.bodies.iter().position(|b| *b == part)?;
                let own = machine.placement(part)?.inverse().point(at);
                Some(Probe::Point(body, own))
            }
        }
    }

    /// The same with its turns counted as `machine` has counted them.
    fn counted(self, machine: &Machine, of: Of) -> Probe {
        match (self, of) {
            (Probe::Joint(was, sign), Of::Joint(id, Motion::Angle)) => {
                Probe::Joint(machine.axis(id).map_or(was, |a| a.turn), sign)
            }
            (Probe::Way(was, sign), Of::Joint(id, _)) => {
                Probe::Way(machine.way_of(id).cloned().unwrap_or(was), sign)
            }
            (own, _) => own,
        }
    }

    fn value(&self, poses: &[Pose]) -> DVec3 {
        match self {
            Probe::Joint(c, sign) => DVec3::new(sign * c.value(poses), 0.0, 0.0),
            Probe::Way(on, sign) => DVec3::new(sign * on.value(poses), 0.0, 0.0),
            Probe::Point(body, own) => DVec3::from_array(poses[*body].point(own.to_array())),
        }
    }

    fn speed(&self, poses: &[Pose], rates: &[Rate]) -> DVec3 {
        match self {
            Probe::Joint(c, sign) => DVec3::new(sign * c.rate(poses, rates), 0.0, 0.0),
            Probe::Way(on, sign) => DVec3::new(sign * on.rate(poses, rates), 0.0, 0.0),
            Probe::Point(body, own) => {
                let arm = poses[*body].direction(own.to_array());
                DVec3::from_array(rates[*body].at(arm))
            }
        }
    }
}

/// The furthest a part goes to either side for an acceleration, as a turn in
/// radians.
const HAIR: f64 = 1e-4;

/// The speed and the acceleration of `probe` while the relations `driven`
/// change at the first rate given, and that rate at the second.
fn rates(rigid: &Rigid, probe: &Probe, driven: &[(usize, [f64; 2])]) -> Option<[DVec3; 2]> {
    let o = options();
    let poses = |r: &Rigid| -> Vec<Pose> { r.bodies.iter().map(|b| b.pose).collect() };
    let first: Vec<(usize, f64)> = driven.iter().map(|(i, r)| (*i, r[0])).collect();
    let second: Vec<(usize, f64)> = driven.iter().map(|(i, r)| (*i, r[1])).collect();
    let here = poses(rigid);
    let now = rigid.rates(&first, &o)?;
    let speed = probe.speed(&here, &now);
    let gains = probe.speed(&here, &rigid.rates(&second, &o)?);
    let size = |v: &[f64; 3]| DVec3::from_array(*v).length();
    let fastest = now
        .iter()
        .map(|r| size(&r.turn).max(size(&r.origin) / o.length))
        .fold(0.0, f64::max);
    if fastest == 0.0 {
        return Some([speed, gains]);
    }
    let h = HAIR / fastest;
    let side = |t: f64| {
        let there = rigid.moved_on(&now, t);
        Some(probe.speed(&poses(&there), &there.rates(&first, &o)?))
    };
    let bend = (side(h)? - side(-h)?) / (2.0 * h);
    Some([speed, bend + gains])
}

/// A motion and what is read off it.
struct Course<'a> {
    machine: &'a Machine,
    way: &'a Way<'a>,
    of: Of,
    probe: Probe,
    /// The joint the curve is drawn over.
    beside: Option<(Probe, Of)>,
    steps: usize,
    /// Of an even motion: where its command starts, and how fast it goes.
    even: (f64, f64),
}

impl<'a> Course<'a> {
    /// `None` when the mechanism has no such joint, part or command.
    fn new(
        machine: &'a Machine,
        m: &Mechanism,
        way: &'a Way<'a>,
        (of, over): (Of, Option<(JointId, Motion)>),
        steps: usize,
    ) -> Option<Course<'a>> {
        let beside = match over.map(|(id, motion)| Of::Joint(id, motion)) {
            Some(o) => Some((Probe::of(machine, m, o)?, o)),
            None => None,
        };
        let even = match way {
            Way::Even { command, seconds } => {
                let upper = machine.commands.get(*command)?.upper;
                let mut at = machine.clone();
                at.drive(*command, machine.commands[*command].lower, None);
                let start = at.commands[*command].value;
                (start, (upper - start) / seconds.max(f64::MIN_POSITIVE))
            }
            Way::Laws { .. } => (0.0, 0.0),
        };
        Some(Course {
            machine,
            way,
            of,
            probe: Probe::of(machine, m, of)?,
            beside,
            steps,
            even,
        })
    }

    fn place(&self, time: f64, at: &Machine, driven: &[(usize, [f64; 2])]) -> Place {
        let poses = at.poses();
        let probe = self.probe.clone().counted(at, self.of);
        let over = |(p, o): (Probe, Of)| p.counted(at, o).value(&poses).x;
        Place {
            time,
            over: self.beside.clone().map_or(time, over),
            at: probe.value(&poses),
            rates: rates(&at.rigid, &probe, driven),
        }
    }

    /// Takes `at` on to `time`. `None`: it cannot get there.
    fn go(&self, at: &mut Machine, time: f64) -> Result<Option<Place>, FormulaError> {
        match self.way {
            Way::Even { command, .. } => {
                let (start, speed) = self.even;
                let to = start + speed * time;
                at.drive(*command, to, None);
                let value = at.commands[*command].value;
                if (value - to).abs() > 1e-9 * speed.abs().max(1.0) {
                    return Ok(None);
                }
                let driven = at.driven(&[(*command, [speed, 0.0])]);
                Ok(Some(self.place(time, at, &driven)))
            }
            Way::Laws { laws, seconds } => {
                let targets = laws.at(time)?;
                if at.drive_all(&targets, None) != super::drive::Reached::Target {
                    return Ok(None);
                }
                let mut driven = Vec::new();
                for (i, r) in laws.rates(time, seconds / self.steps.max(1) as f64)? {
                    let Some(c) = at.commands.get(i) else {
                        continue;
                    };
                    let asked = targets.iter().find(|(k, _)| *k == i).map(|t| t.1);
                    // Held at the end of its range it stands still.
                    let goes = asked == Some(c.value);
                    driven.push((i, r.map(|v| if goes { v } else { 0.0 })));
                }
                let driven = at.driven(&driven);
                Ok(Some(self.place(time, at, &driven)))
            }
        }
    }

    /// The mechanism at the first of `times`, reached through all of them.
    fn stand(&self, times: &[f64]) -> Option<Machine> {
        let mut at = self.machine.clone();
        if let Way::Even { command, .. } = self.way {
            at.drive(*command, at.commands[*command].lower, None);
        }
        for t in times {
            self.go(&mut at, *t).ok()??;
        }
        Some(at)
    }
}

/// The curve of `of` over `steps` steps of `way`, and beside it the values of
/// the joint `over`. It ends where the mechanism can go no further. `None`
/// when it has no such joint, part or command.
pub fn graph(
    machine: &Machine,
    m: &Mechanism,
    way: &Way,
    of: Of,
    over: Option<(JointId, Motion)>,
    steps: usize,
) -> Result<Option<Vec<Place>>, FormulaError> {
    let Some(course) = Course::new(machine, m, way, (of, over), steps) else {
        return Ok(None);
    };
    match way {
        Way::Even { command, .. } => {
            let (start, speed) = course.even;
            let time = |v: f64| match speed == 0.0 {
                true => 0.0,
                false => (v - start) / speed,
            };
            let found = positions(machine, *command, steps);
            let place = |p: &super::range::Position| {
                let driven = p.machine.driven(&[(*command, [speed, 0.0])]);
                course.place(time(p.value), &p.machine, &driven)
            };
            Ok(Some(found.iter().map(place).collect()))
        }
        Way::Laws { seconds, .. } => {
            let mut at = machine.clone();
            let mut out = Vec::new();
            for k in 0..=steps {
                let t = seconds * k as f64 / steps.max(1) as f64;
                match course.go(&mut at, t)? {
                    Some(place) => out.push(place),
                    None => break,
                }
            }
            Ok(Some(out))
        }
    }
}

/// The most tops of a curve that are looked at between the steps.
const TOPS: usize = 4;

/// The place of the greatest `size`, also where it lies between the steps of
/// `places`, which [`graph`] gave for the same motion. Beside a gap only the
/// steps count: towards a place without a value the values may grow without end.
pub fn greatest(
    machine: &Machine,
    m: &Mechanism,
    way: &Way,
    (of, over): (Of, Option<(JointId, Motion)>),
    steps: usize,
    places: &[Place],
    size: &dyn Fn(&[DVec3; 2]) -> f64,
) -> Option<Place> {
    let sizes: Vec<Option<f64>> = places
        .iter()
        .map(|p| p.rates.as_ref().map(size).filter(|v| v.is_finite()))
        .collect();
    let (top, most) = (sizes.iter().enumerate())
        .filter_map(|(i, v)| Some((i, (*v)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut best = (places[top], most);
    let Some(course) = Course::new(machine, m, way, (of, over), steps) else {
        return Some(best.0);
    };
    let last = places.len() - 1;
    let mut tops: Vec<(usize, f64)> = Vec::new();
    for i in 0..=last {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
        let (Some(l), Some(v), Some(r)) = (sizes[a], sizes[i], sizes[b]) else {
            continue;
        };
        if v < l || v < r || a == b {
            continue;
        }
        // No parabola through three steps rises by more than that; at an end
        // the curve may have come from as far above as it falls beside it.
        let bend = (l - v).abs() + (r - v).abs();
        let above = if a == i || b == i { bend } else { bend / 8.0 };
        // A curve as sharp as the steps are wide rises more than its parabola.
        if v + 4.0 * above >= most {
            tops.push((i, v + above));
        }
    }
    tops.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, _) in tops.into_iter().take(TOPS) {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
        let times: Vec<f64> = places[..=a].iter().map(|p| p.time).collect();
        // Along an even motion the way there does not matter.
        let times = match way {
            Way::Even { .. } => &times[a..],
            Way::Laws { .. } => &times[..],
        };
        let Some(from) = course.stand(times) else {
            continue;
        };
        let read = |t: f64| {
            let place = course.go(&mut from.clone(), t).ok()??;
            Some((place, size(place.rates.as_ref()?)))
        };
        let value = |t: f64| read(t).map_or(f64::NEG_INFINITY, |p| p.1);
        let (t, v) = kangal_kernel::golden::highest(places[a].time, places[b].time, value);
        if v > best.1 {
            best = read(t).unwrap_or(best);
        }
    }
    Some(best.0)
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
