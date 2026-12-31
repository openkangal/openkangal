// SPDX-License-Identifier: AGPL-3.0-or-later
//! The accelerations at one moment and every force that goes with them:
//! `M a = Q + J' f`, `J a = c`. Friction depends on the forces in the joints
//! and these on friction, so both are looked for in turns.

use crate::contact::Touch;
use crate::equation::{Equation, Owner, Slope};
use crate::force::{By, Gathered};
use crate::friction::Rubbing;
use crate::model::How;
use crate::riding::{Change, Reach, Weight};
use crate::state::{turned_inertia, Speed, State};
use crate::system::{driven, wrench, Held, System};
use crate::{Flanks, Now};
use glam::DVec3;

/// Rounds of friction against joint forces.
const ROUNDS: usize = 80;
/// From this one on only half of each change is taken: a joint about to jam.
const GENTLY: usize = 15;
const SETTLED: f64 = 1e-11;
/// Accelerations this small, 1/s², are nothing.
const STILL: f64 = 1e-6;

/// All that is known of a moment.
pub(crate) struct Answer {
    pub accelerations: Vec<Speed>,
    /// Of the shapes of all bodies that bend.
    pub bent: Vec<f64>,
    /// Of the equations.
    pub forces: Vec<f64>,
    /// Everything that acts but the forces of the equations and the weight.
    pub gathered: Gathered,
    pub touches: Vec<Touch>,
    pub held: Held,
    /// How far the equations contradict each other, as a part of what they
    /// ask for.
    pub contradiction: f64,
    /// Friction and joint forces agree.
    pub settled: bool,
}

impl System<'_> {
    /// The forces that follow from places and speeds alone.
    fn gather(&self, s: &State, t: f64) -> (Gathered, Vec<Touch>) {
        let m = self.model;
        let mut out = Gathered::default();
        for (i, p) in m.pushes.iter().enumerate() {
            let [value, speed] = p.by.map_or([0.0; 2], |(j, along)| self.now(s, j, along));
            let now = Now {
                time: t,
                value,
                speed,
            };
            p.act(i, s, self.centres[p.body], now, &mut out);
        }
        for (i, p) in m.springs.iter().enumerate() {
            p.act(i, s, p.bodies.map(|b| self.centres[b]), &mut out);
        }
        for (i, p) in m.joint_springs.iter().enumerate() {
            let [value, speed] = self.now(s, p.joint, p.along);
            let size = p.effort(value, speed, &mut out.flow);
            let measure = self.fitted[p.joint].measure(p.along);
            out.along(s, By::JointSpring(i), &measure, size, self.at(s, p.joint));
        }
        for (i, p) in m.stops.iter().enumerate() {
            let now = self.now(s, p.joint, p.along);
            let size = p.effort(now, s.met[i], m.slow, &mut out.flow);
            if size != 0.0 {
                let measure = self.fitted[p.joint].measure(p.along);
                out.along(s, By::Stop(i), &measure, size, self.at(s, p.joint));
            }
        }
        for (i, d) in m.drives.iter().enumerate() {
            let How::Pushes(effort) = &d.how else {
                continue;
            };
            let [value, speed] = self.now(s, d.joint, d.along);
            let size = effort.at(Now {
                time: t,
                value,
                speed,
            });
            out.flow.given += size * speed;
            let measure = self.fitted[d.joint].measure(d.along);
            out.along(s, By::Drive(i), &measure, size, self.at(s, d.joint));
        }
        let mut touches = Vec::new();
        for (i, c) in m.contacts.iter().enumerate() {
            let met = s.met[m.stops.len() + i];
            touches.push(c.act(i, s, &self.centres, (met, m.slow), &mut out));
        }
        let mut next = m.stops.len() + m.contacts.len();
        for (i, (p, f)) in m.teeth.iter().zip(&self.teeth).enumerate() {
            let met = s.met[next + i];
            let (touch, told) = p.act(i, (self, f, s), (met, m.slow), &mut out);
            touches.push(touch);
            out.teeth.push(told);
        }
        next += m.teeth.len();
        for (j, joint) in m.joints.iter().enumerate() {
            let met = s.met[next + j];
            let touch = joint
                .play
                .map(|p| p.act(j, (self, s), (met, m.slow), &mut out));
            touches.push(touch.unwrap_or_default());
        }
        next += m.joints.len();
        for (i, c) in m.cams.iter().enumerate() {
            let met = s.met[next + i];
            touches.push(c.act(i, (self, s), (met, m.slow), &mut out));
        }
        // Without its lengths no belt pulls: the start looks for places only.
        for (i, (b, f)) in m.belts.iter().zip(&self.belts).enumerate() {
            if s.ropes.is_empty() {
                break;
            }
            let (now, change) = b.act(i, (self, f, s), m.slow, &mut out);
            out.belts.push(now);
            out.ropes.extend(change);
        }
        (out, touches)
    }

    /// Where joint `j` is on each of its bodies.
    pub fn at(&self, s: &State, j: usize) -> [DVec3; 2] {
        let f = &self.fitted[j];
        [0, 1].map(|k| s.places[f.bodies[k]].point(f.points[k]))
    }

    /// What joint `j` carries under `forces`, and how it moves.
    pub fn rubbing(&self, s: &State, held: &Held, forces: &[f64], j: usize) -> Rubbing {
        let f = &self.fitted[j];
        let [a, b] = f.bodies;
        let at = self.at(s, j)[1];
        let [force, about_centre] =
            wrench(&self.equations, &held.slopes, forces, Owner::Joint(j), b);
        let arm = |k: usize| at - s.places[k].at;
        Rubbing {
            at,
            axis: s.places[a].direction(f.frame[2]),
            force,
            moment: about_centre - arm(b).cross(force),
            sliding: s.speeds[b].at(arm(b)) - s.speeds[a].at(arm(a)),
            turning: s.speeds[b].turning - s.speeds[a].turning,
        }
    }

    /// What the wheels with an exact ratio push apart when the equations need
    /// `forces`.
    fn pushed_apart(&self, s: &State, forces: &[f64], out: &mut Gathered) {
        let m = self.model;
        for (i, (p, f)) in m.teeth.iter().zip(&self.teeth).enumerate() {
            let Flanks::Exact { coupling } = p.flanks else {
                continue;
            };
            let c = &m.couplings[coupling];
            let own = |e: &Equation| e.owner == Owner::Coupling(coupling);
            let Some(k) = self.equations.iter().position(own) else {
                continue;
            };
            let both = [(c.first.0, forces[k]), (c.second.0, c.ratio * forces[k])];
            let of = |j: usize| both.iter().find(|b| b.0 == j).map_or(0.0, |b| b.1);
            let told = p.replace(i, (self, f, s), p.joints.map(of), out);
            out.teeth.push(told);
        }
    }

    /// What is gathered in `g`, as pushes on what is free to move.
    fn pushes(&self, s: &State, g: &Gathered) -> Reach {
        let of = |a: &crate::Applied| Slope {
            body: a.body,
            along: a.force,
            turning: a.moment + (a.at - s.places[a.body].at).cross(a.force),
        };
        let all: Vec<Slope> = g.applied.iter().map(of).collect();
        self.reach(s, &all)
    }

    /// `g` as accelerations.
    fn pushed(&self, s: &State, g: &Gathered, weights: &[Weight]) -> Change {
        self.whole(&self.moved_by(s, weights, &self.pushes(s, g)))
    }

    /// The accelerations without the joints: from the weight, the forces and
    /// the motion itself.
    fn loose(&self, s: &State, g: &Gathered, weights: &[Weight]) -> Change {
        let mut pushes = self.pushes(s, g);
        self.by_themselves(s, weights, &mut pushes);
        let mut out = self.whole(&self.moved_by(s, weights, &pushes));
        for (i, b) in self
            .model
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.fixed)
        {
            // What rides falls with its body.
            out.bodies[i].along += self.model.gravity;
            if let (Weight::Stiff(_, inverse), true) = (&weights[i], b.is_free()) {
                let w = s.speeds[i].turning;
                let spin = turned_inertia(&b.inertia, &s.places[i]) * w;
                out.bodies[i].turning -= *inverse * w.cross(spin);
            }
        }
        out
    }

    /// The accelerations and forces of state `s` at `t`. `guess` are the
    /// forces of a moment before.
    pub fn answer(&self, s: &State, t: f64, guess: &[f64]) -> Answer {
        let m = self.model;
        let (gathered, touches) = self.gather(s, t);
        let held = self.hold(s, &self.equations);
        let free = self.loose(s, &gathered, &held.weights);
        // The places of bodies that bend gain by the turning and bending alone.
        let carried = self.carried_faster(s);
        let gained = held.times(&carried);
        let asked: Vec<f64> = (self.equations.iter().zip(&gained))
            .map(|(e, g)| self.wanted(e, t)[2] - e.drift(s) - g)
            .collect();
        let rubbing: Vec<usize> = (m.joints.iter().enumerate())
            .filter(|(_, j)| j.friction.is_some())
            .map(|(i, _)| i)
            .collect();
        let of_load = |j: &&usize| m.joints[**j].friction.is_some_and(|f| f.is_of_load());
        let exact = |t: &crate::Teeth| matches!(t.flanks, Flanks::Exact { .. });
        let turns = rubbing.iter().any(|j| of_load(&j)) || m.teeth.iter().any(exact);
        let rounds = if turns { ROUNDS } else { 1 };
        let mut forces = match guess.len() == self.equations.len() {
            true => guess.to_vec(),
            false => vec![0.0; self.equations.len()],
        };
        let mut settled = rounds == 1;
        let mut loose = free.clone();
        let mut friction = Gathered::default();
        for round in 0..rounds {
            friction = Gathered::default();
            for &j in &rubbing {
                if let Some(f) = m.joints[j].friction {
                    let r = self.rubbing(s, &held, &forces, j);
                    f.act(j, &m.joints[j], &r, m.slow, &mut friction);
                }
            }
            self.pushed_apart(s, &forces, &mut friction);
            loose.clone_from(&free);
            loose.add(1.0, &self.pushed(s, &friction, &held.weights));
            let has = held.times(&loose.bodies);
            let off: Vec<f64> = asked.iter().zip(&has).map(|(a, h)| a - h).collect();
            let mut now = held.forces(&off);
            let largest = kangal_field::largest(now.iter().map(|f| f.abs()));
            let change = now.iter().zip(&forces).map(|(a, b)| (a - b).abs());
            settled |= change.fold(0.0, kangal_field::larger) <= SETTLED * largest;
            // The last round stands as it is: its forces keep the joints.
            if !settled && round >= GENTLY && round + 1 < rounds {
                for (n, f) in now.iter_mut().zip(&forces) {
                    *n = 0.5 * (*n + *f);
                }
            }
            forces = now;
            if settled {
                break;
            }
        }
        let mut accelerations = held.motion(&forces);
        accelerations.add(1.0, &loose);
        let left: Vec<f64> = (asked.iter().zip(held.times(&accelerations.bodies)))
            .map(|(a, h)| a - h)
            .collect();
        let size = |b: &[f64]| self.largest(&self.equations, b);
        let most = size(&asked).max(size(&held.times(&loose.bodies)));
        let contradiction = size(&left) / (most + STILL);
        for (a, c) in accelerations.bodies.iter_mut().zip(&carried) {
            a.along += c.along;
            a.turning += c.turning;
        }
        let mut gathered = gathered;
        gathered.flow.lost += self.bending_energy(s)[2];
        gathered.applied.append(&mut friction.applied);
        gathered.flow.lost += friction.flow.lost;
        // Of a pair with an exact ratio only this tells the force.
        let mut exact = friction.teeth.iter();
        for (told, p) in gathered.teeth.iter_mut().zip(&m.teeth) {
            if let Flanks::Exact { .. } = p.flanks {
                *told = exact.next().copied().unwrap_or(0.0);
            }
        }
        for (e, f) in self.equations.iter().zip(&forces) {
            if let (Owner::Drive(_), Some(measure)) = (e.owner, driven(e)) {
                gathered.flow.given += f * measure.rate(s);
            }
            if let Owner::Cam(i) = e.owner {
                gathered.cams[i] = f * self.rims[i].at(&s.places).1;
            }
        }
        Answer {
            accelerations: accelerations.bodies,
            bent: accelerations.bent,
            forces,
            gathered,
            touches,
            held,
            contradiction,
            settled,
        }
    }

    /// Notes how fast each stop, contact and what else has play was met, and which are open again.
    pub fn note_meetings(&self, s: &mut State, touches: &[Touch]) {
        let slow = self.model.slow;
        let stops = self.model.stops.len();
        let approach = |i: usize| {
            let p = &self.model.stops[i];
            let [value, speed] = self.now(s, p.joint, p.along);
            let (depth, fast) = p.beyond(value, speed);
            (depth > 0.0).then_some(fast)
        };
        let of_stops: Vec<Option<f64>> = (0..stops).map(approach).collect();
        let all = of_stops
            .into_iter()
            .chain(touches.iter().map(|t| t.approach));
        for (met, now) in s.met.iter_mut().zip(all) {
            *met = match now {
                None => 0.0,
                Some(fast) if *met == 0.0 => fast.max(slow),
                Some(_) => *met,
            };
        }
    }
}
