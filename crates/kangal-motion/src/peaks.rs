// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest forces between the moments that are kept: a blow on a stop is
//! over in a few thousandths of a second. Every step of the reckoning is looked
//! at, and the whole state at the largest value of each joint, drive, stop and
//! contact is kept as a moment of its own (docs/design/motion.md, "The largest
//! forces").

use crate::acceleration::Answer;
use crate::force::By;
use crate::moment::{drive_now, joint_now, undecided};
use crate::state::State;
use crate::system::System;
use crate::Moment;
use glam::DVec3;
use std::rc::Rc;

/// A value larger than those kept by less than this part of it says nothing
/// new, so a smooth motion gets no moments more.
const NEW: f64 = 1e-3;
/// Values below this part of the largest of their kind are rounding.
const NOTHING: f64 = 1e-6;
/// A state is taken anew when a value has grown by this part.
const GROWN: f64 = 1e-9;

/// What is compared with what.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Force,
    /// Told as the force it would be across the mechanism.
    Moment,
    Power,
    Acceleration,
    Slide,
}
const KINDS: usize = 5;

/// A state of the motion with what follows from it.
struct Seen {
    time: f64,
    state: State,
    sums: [f64; 2],
    forces: Vec<f64>,
    sizes: Vec<f64>,
}

/// The largest value of one thing, and where it was.
type Most = (f64, Option<Rc<Seen>>);

pub(crate) struct Peaks {
    /// Which components of each joint are told.
    told: Vec<[bool; 6]>,
    kinds: Vec<Kind>,
    /// The largest at the kept moments.
    kept: Vec<f64>,
    /// Over all steps.
    most: Vec<Most>,
    /// `most` up to the last kept moment.
    before: Vec<Most>,
    last: Vec<f64>,
}

impl Peaks {
    /// From the start of the motion, which is kept.
    pub fn new(sys: &System, s: &State, a: &Answer) -> Peaks {
        let open = undecided(sys, s, a);
        let mut out = Peaks {
            told: open.iter().map(|o| o.map(|open| !open)).collect(),
            kinds: Vec::new(),
            kept: Vec::new(),
            most: Vec::new(),
            before: Vec::new(),
            last: Vec::new(),
        };
        let (kinds, sizes): (Vec<Kind>, Vec<f64>) = out.sizes(sys, s, a, 0.0).into_iter().unzip();
        (out.kinds, out.last) = (kinds, sizes);
        out.kept = vec![0.0; out.last.len()];
        out.most = out.last.iter().map(|v| (*v, None)).collect();
        out.keep();
        out
    }

    /// The sizes of all that is followed, always in the same order.
    fn sizes(&self, sys: &System, s: &State, a: &Answer, t: f64) -> Vec<(Kind, f64)> {
        let mut out = Vec::new();
        for (j, told) in self.told.iter().enumerate() {
            let now = joint_now(sys, s, a, j, told.map(|t| !t));
            let all = [now.force.to_array(), now.moment.to_array()].concat();
            let size = |own: std::ops::Range<usize>| {
                let own = own.filter(|i| told[*i]).map(|i| all[i].powi(2));
                own.sum::<f64>().sqrt()
            };
            out.extend([size(0..2), size(2..3), size(0..3)].map(|v| (Kind::Force, v)));
            out.push((Kind::Moment, size(3..6) / sys.size));
        }
        for i in 0..sys.model.drives.len() {
            let now = drive_now(sys, s, a, i, t);
            let (kind, by) = match sys.model.drives[i].along {
                crate::Along::Turn => (Kind::Moment, sys.size),
                crate::Along::Slide => (Kind::Force, 1.0),
            };
            out.push((kind, now.effort.abs() / by));
            out.push((Kind::Power, now.power.abs()));
        }
        // All that a stop or a contact does to one of its two bodies.
        let pushed = |by: By, body: usize| {
            let own = a.gathered.applied.iter();
            let own = own.filter(|p| p.by == by && p.body == body);
            own.fold([DVec3::ZERO; 2], |[f, m], p| [f + p.force, m + p.moment])
                .map(|v| v.length())
        };
        for (i, stop) in sys.model.stops.iter().enumerate() {
            let body = sys.model.joints[stop.joint].bodies[1];
            let [force, moment] = pushed(By::Stop(i), body);
            out.push((Kind::Force, force));
            out.push((Kind::Moment, moment / sys.size));
        }
        for (i, c) in sys.model.contacts.iter().enumerate() {
            out.push((Kind::Force, pushed(By::Contact(i), c.bodies[1])[0]));
        }
        let along = a.gathered.teeth.iter().chain(&a.gathered.cams);
        out.extend(along.map(|v| (Kind::Force, v.abs())));
        for b in &a.gathered.belts {
            let most = |all: &[f64]| all.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            out.push((Kind::Force, most(&b.pulls)));
            out.push((Kind::Slide, most(&b.slides)));
        }
        let moving = sys.model.bodies.iter().zip(&a.accelerations);
        let moving = moving.filter(|(b, _)| !b.fixed && b.rides.is_none());
        out.extend(moving.map(|(_, a)| (Kind::Acceleration, a.along.length())));
        out
    }

    /// Looks at the state after a step.
    pub fn look(&mut self, sys: &System, s: &State, a: &Answer, t: f64, sums: [f64; 2]) {
        self.last = (self.sizes(sys, s, a, t).into_iter())
            .map(|(_, v)| v)
            .collect();
        let grown = |v: f64, most: f64| v > most * (1.0 + GROWN);
        let mut both = self.last.iter().zip(&self.most);
        if !both.any(|(v, most)| grown(*v, most.0)) {
            return;
        }
        let seen = Rc::new(Seen {
            time: t,
            state: s.clone(),
            sums,
            forces: a.forces.clone(),
            sizes: self.last.clone(),
        });
        for (v, most) in self.last.iter().zip(&mut self.most) {
            if grown(*v, most.0) {
                *most = (*v, Some(seen.clone()));
            }
        }
    }

    /// The state looked at last is a kept moment.
    pub fn keep(&mut self) {
        for (kept, v) in self.kept.iter_mut().zip(&self.last) {
            *kept = kept.max(*v);
        }
        self.before.clone_from(&self.most);
    }

    /// The moments that the kept ones miss, by rising time: none past the last
    /// kept one, for a motion that ends before its time ends in forces without
    /// limit.
    pub fn moments(self, sys: &System) -> Vec<Moment> {
        let mut largest = [0.0f64; KINDS];
        for (kind, (most, _)) in self.kinds.iter().zip(&self.before) {
            largest[*kind as usize] = largest[*kind as usize].max(*most);
        }
        // Moments are compared as forces.
        let both = largest[Kind::Force as usize].max(largest[Kind::Moment as usize]);
        largest[Kind::Force as usize] = both;
        largest[Kind::Moment as usize] = both;
        let mut out: Vec<Rc<Seen>> = Vec::new();
        for (q, (most, seen)) in self.before.iter().enumerate() {
            let Some(seen) = seen else { continue };
            let told = |v: f64| v * (1.0 + NEW) >= *most;
            let nothing = *most <= NOTHING * largest[self.kinds[q] as usize];
            if nothing || told(self.kept[q]) || out.iter().any(|o| told(o.sizes[q])) {
                continue;
            }
            out.push(seen.clone());
        }
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        let moment = |s: &Rc<Seen>| {
            let a = sys.answer(&s.state, s.time, &s.forces);
            Moment::of(sys, &s.state, s.time, &a, s.sums)
        };
        out.iter().map(moment).collect()
    }
}
