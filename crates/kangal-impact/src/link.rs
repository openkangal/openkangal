// SPDX-License-Identifier: AGPL-3.0-or-later
//! Springs between groups of nodes: bolts, bushings, hinges and struts that
//! stand for their solids. A group goes along as a whole: its force is spread
//! over the nodes by their masses, so it bends nothing by itself. Forces and
//! moments of both ends balance wherever they went. Design:
//! `docs/design/impact.md`, "Links".

use crate::bodies::{Bodies, State};
use crate::letting_go::LettingGo;
use crate::turn::{about, inverse, logarithm, times, transposed_times, turned_by, M3, UNIT};
use crate::vec3::{add, add_to, cross, dot, length, scale, sub, V3};
use crate::{ImpactError, Link, LinkEnd, LinkLaw, LinkMost, Study};
use std::ops::Range;

/// What the links of a node may have of the limit 4 for its stiffness over
/// its mass times the square of the step; contacts there get less.
pub(crate) const ROOM: f64 = 0.3;

/// The nodes one end holds on to.
struct Grip {
    nodes: Vec<usize>,
    /// The part of the force on each; together 1.
    parts: Vec<f64>,
    /// From their middle to the place of the link, as it was at the start.
    arm: V3,
    /// How far they turned.
    turn: M3,
}

/// Where a grip is now.
struct Stand {
    /// The place of the link as the grip carries it along.
    place: V3,
    centre: V3,
    /// The nodes from the centre.
    arms: Vec<V3>,
    /// The inverse of the sum of `parts (r² - r r)`.
    inverse: M3,
}

struct Made {
    from: Grip,
    /// `None`: the ground.
    to: Option<Grip>,
    ground: V3,
    law: LinkLaw,
    /// Which stiffnesses stand for something rigid.
    rigid: [bool; 6],
    /// At the start, for a line.
    length: f64,
    /// So much longer than its ends say a point is along its first axis: a
    /// bolt that was tightened.
    longer: f64,
    breaks: Option<LettingGo>,
}

/// The energy in the springs: of those given, and of those that stand for
/// something rigid; and what it took to tear links in the step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Kept {
    pub given: f64,
    pub rigid: f64,
    pub torn: f64,
}

pub(crate) struct Links {
    all: Vec<Made>,
    pub most: Vec<LinkMost>,
    /// Which links are told together, and the most they carried.
    rows: Vec<(Range<usize>, f64)>,
    /// Force and motion of each link now.
    now: Vec<[[f64; 6]; 2]>,
}

const BAD: ImpactError = ImpactError::Input(
    "a link needs three nodes at least at each end that do not lie on one line, and a stiffness \
     of zero or more",
);

impl Links {
    /// The nodes the links hold on to.
    pub fn nodes(&self) -> impl Iterator<Item = usize> + '_ {
        let ends = self
            .all
            .iter()
            .flat_map(|m| std::iter::once(&m.from).chain(&m.to));
        ends.flat_map(|g| &g.nodes).copied()
    }

    /// `step` is the longest one that will be taken.
    pub fn new(
        study: &Study,
        bodies: &Bodies,
        state: &State,
        step: f64,
    ) -> Result<Links, ImpactError> {
        let mut used = vec![0usize; bodies.places.len()];
        let mut all = Vec::with_capacity(study.links.len());
        for link in &study.links {
            let from = Grip::new(bodies, &link.from, link.at[0])?;
            let to = match &link.to {
                Some(end) => Some(Grip::new(bodies, end, link.at[1])?),
                None => None,
            };
            for grip in std::iter::once(&from).chain(&to) {
                grip.nodes.iter().for_each(|n| used[*n] += 1);
            }
            all.push(Made {
                from,
                to,
                ground: link.at[1],
                law: link.law.clone(),
                rigid: [false; 6],
                length: length(sub(link.at[1], link.at[0])),
                longer: 0.0,
                breaks: match (&link.law, link.breaks) {
                    (_, None) => None,
                    (LinkLaw::Point { .. }, Some(limits)) => Some(LettingGo::new(limits)?),
                    (LinkLaw::Line { .. }, Some(_)) => return Err(BAD),
                },
            });
        }
        let mut most = Vec::with_capacity(all.len());
        for (made, link) in all.iter_mut().zip(&study.links) {
            let ends = std::iter::once(&made.from).chain(&made.to);
            let crowd = ends.flat_map(|g| &g.nodes).map(|n| used[*n]).max();
            let room = ROOM / (crowd.unwrap_or(1) as f64 * step * step);
            let left = made.fit(bodies, link, room)?;
            made.begin(bodies, state, link.tension)?;
            most.push(LinkMost {
                left,
                ..LinkMost::default()
            });
        }
        let mut alone = vec![true; all.len()];
        for row in &study.rows {
            alone.get_mut(row.clone()).ok_or(BAD)?.fill(false);
        }
        let single = (0..all.len()).filter(|i| alone[*i]).map(|i| i..i + 1);
        let rows = study.rows.iter().cloned().chain(single);
        Ok(Links {
            now: vec![[[0.0; 6]; 2]; all.len()],
            rows: rows.map(|r| (r, 0.0)).collect(),
            all,
            most,
        })
    }

    /// Adds the forces of the links; `step` led to the state, at `time`.
    pub fn push(
        &mut self,
        bodies: &Bodies,
        state: &State,
        [time, step]: [f64; 2],
        force: &mut [V3],
    ) -> Kept {
        let mut kept = Kept::default();
        let told = self.most.iter_mut().zip(&mut self.now);
        for (made, (most, told)) in self.all.iter_mut().zip(told) {
            let a = made.from.stand(bodies, state, step);
            let b = (made.to.as_mut()).map(|g| g.stand(bodies, state, step));
            let there = b.as_ref().map_or(made.ground, |b| b.place);
            let d = sub(there, a.place);
            let (push, twist) = match &made.law {
                LinkLaw::Line { stiffness, tension } => {
                    let l = length(d);
                    let longer = l - made.length;
                    kept.given += (0.5 * stiffness * longer + tension) * longer;
                    let pull = tension + stiffness * longer;
                    *told = [pull, longer].map(|v| [v, 0.0, 0.0, 0.0, 0.0, 0.0]);
                    most.see(time, pull, 0.0, 0.0);
                    (scale(d, pull / l.max(1e-12)), [0.0; 3])
                }
                LinkLaw::Point { axes, stiffness } => {
                    let to = made.to.as_ref().map_or(UNIT, |g| g.turn);
                    let turned = logarithm(&transposed_times(&made.from.turn, &to));
                    let (mut push, mut twist) = ([0.0; 3], [0.0; 3]);
                    let (mut own, mut ways) = ([0.0; 6], [0.0; 6]);
                    let now = axes.map(|axis| turned_by(&made.from.turn, axis));
                    for (j, (axis, now)) in axes.iter().zip(now).enumerate() {
                        let more = if j == 0 { made.longer } else { 0.0 };
                        let by = [dot(d, now) + more, dot(turned, *axis)];
                        for (k, by) in [(j, by[0]), (3 + j, by[1])] {
                            own[k] = stiffness[k] * by;
                            ways[k] = by;
                        }
                    }
                    let torn = made
                        .breaks
                        .as_mut()
                        .map(|b| b.take(&mut own, &ways, stiffness));
                    let torn = torn.unwrap_or_default();
                    if torn.fades {
                        most.broke_at.get_or_insert(time);
                        kept.given += torn.kept;
                        kept.torn += torn.energy;
                    }
                    for k in (0..6).filter(|_| !torn.fades) {
                        let energy = 0.5 * own[k] * ways[k];
                        match made.rigid[k] {
                            true => kept.rigid += energy,
                            false => kept.given += energy,
                        }
                    }
                    for (j, now) in now.into_iter().enumerate() {
                        add_to(&mut push, now, own[j]);
                        add_to(&mut twist, now, own[3 + j]);
                    }
                    let bends = length([own[3], own[4], own[5]]);
                    *told = [own, ways];
                    most.see(time, own[0], own[1].hypot(own[2]), bends);
                    (push, twist)
                }
            };
            // On the first end the force acts at the place of the second one.
            let more = match made.law {
                LinkLaw::Line { .. } => [0.0; 3],
                LinkLaw::Point { .. } => cross(d, push),
            };
            made.from.take(&a, push, add(twist, more), force);
            if let (Some(grip), Some(b)) = (&made.to, &b) {
                grip.take(b, scale(push, -1.0), scale(twist, -1.0), force);
            }
        }
        self.remember();
        kept
    }

    /// Keeps what the links of a row carry when that is more than before.
    fn remember(&mut self) {
        for (row, before) in &mut self.rows {
            let now = &self.now[row.clone()];
            let carried = now.iter().map(|n| length([n[0][0], n[0][1], n[0][2]]));
            let carried: f64 = carried.sum();
            if carried > *before {
                *before = carried;
                for (most, now) in self.most[row.clone()].iter_mut().zip(now) {
                    [most.force, most.motion] = *now;
                }
            }
        }
    }
}

impl LinkMost {
    fn see(&mut self, time: f64, along: f64, across: f64, twist: f64) {
        if along.hypot(across) > self.along.hypot(self.across) {
            (self.along, self.across, self.time) = (along, across, time);
        }
        self.twist = self.twist.max(twist);
    }
}

impl Made {
    /// Takes the state at the start: how far the ends are turned already, and
    /// how much longer a tightened bolt is than they say.
    fn begin(
        &mut self,
        bodies: &Bodies,
        state: &State,
        tension: Option<f64>,
    ) -> Result<(), ImpactError> {
        self.from.begin(bodies, state);
        let a = self.from.stand(bodies, state, 0.0).place;
        let there = match &mut self.to {
            Some(to) => {
                to.begin(bodies, state);
                to.stand(bodies, state, 0.0).place
            }
            None => self.ground,
        };
        let Some(pull) = tension else { return Ok(()) };
        let LinkLaw::Point { axes, stiffness } = &self.law else {
            return Err(BAD);
        };
        if !(pull.is_finite() && stiffness[0] > 0.0) || self.rigid[0] {
            return Err(BAD);
        }
        let now = turned_by(&self.from.turn, axes[0]);
        self.longer = pull / stiffness[0] - dot(sub(there, a), now);
        Ok(())
    }

    /// Makes rigid what is to be, and the rest no stiffer than the step
    /// allows. The part of the given stiffness that is left.
    fn fit(&mut self, bodies: &Bodies, link: &Link, room: f64) -> Result<f64, ImpactError> {
        let (mut moves, mut turns) = self.from.yields(bodies)?;
        if let Some(to) = &self.to {
            let more = to.yields(bodies)?;
            (moves, turns) = (moves + more.0, turns + more.1);
        }
        let sound = |k: f64| k >= 0.0;
        match &mut self.law {
            LinkLaw::Line { stiffness, tension } => {
                let apart = length(sub(link.at[1], link.at[0])) > 0.0;
                if !(sound(*stiffness) && stiffness.is_finite() && tension.is_finite() && apart) {
                    return Err(BAD);
                }
                let left = (room / (*stiffness * moves).max(f64::MIN_POSITIVE)).min(1.0);
                *stiffness *= left;
                Ok(left)
            }
            LinkLaw::Point { stiffness, .. } => {
                if !stiffness.iter().all(|k| sound(*k)) {
                    return Err(BAD);
                }
                self.rigid = stiffness.map(|k| k == f64::INFINITY);
                // Three moves have one bound, three turns another: the largest
                // of each count.
                let yields = [moves, turns];
                let most = [0, 1].map(|g| {
                    let own = stiffness[3 * g..3 * g + 3].iter();
                    own.filter(|k| k.is_finite()).copied().fold(0.0, f64::max) * yields[g]
                });
                let held = [0, 1].map(|g| self.rigid[3 * g..3 * g + 3].contains(&true));
                let count = held.iter().filter(|h| **h).count();
                let given = most[0] + most[1];
                let own = if count > 0 { 0.5 * room } else { room };
                let left = (own / given.max(f64::MIN_POSITIVE)).min(1.0);
                let each = (room - given * left) / count.max(1) as f64;
                for (k, own) in stiffness.iter_mut().enumerate() {
                    *own = match self.rigid[k] {
                        true => each / yields[k / 3],
                        false => *own * left,
                    };
                }
                Ok(left)
            }
        }
    }
}

impl Grip {
    fn new(bodies: &Bodies, end: &LinkEnd, place: V3) -> Result<Grip, ImpactError> {
        let (first, count) = bodies.span(end.body).ok_or(BAD)?;
        if end.nodes.len() < 3 || end.nodes.iter().any(|n| *n as usize >= count) {
            return Err(BAD);
        }
        let nodes: Vec<usize> = (end.nodes.iter()).map(|n| first + *n as usize).collect();
        let whole: f64 = nodes.iter().map(|n| bodies.mass[*n]).sum();
        let parts: Vec<f64> = nodes.iter().map(|n| bodies.mass[*n] / whole).collect();
        let mut centre = [0.0; 3];
        for (n, w) in nodes.iter().zip(&parts) {
            add_to(&mut centre, bodies.places[*n], *w);
        }
        Ok(Grip {
            nodes,
            parts,
            arm: sub(place, centre),
            turn: UNIT,
        })
    }

    /// The turning in the displacements at the start, which are small.
    fn begin(&mut self, bodies: &Bodies, state: &State) {
        let (mut centre, mut mean) = ([0.0; 3], [0.0; 3]);
        for (n, w) in self.nodes.iter().zip(&self.parts) {
            add_to(&mut centre, bodies.places[*n], *w);
            add_to(&mut mean, state.u[*n], *w);
        }
        let arms: Vec<V3> = (self.nodes.iter())
            .map(|n| sub(bodies.places[*n], centre))
            .collect();
        let mut spin = [0.0; 3];
        for ((n, w), arm) in self.nodes.iter().zip(&self.parts).zip(&arms) {
            add_to(&mut spin, cross(*arm, sub(state.u[*n], mean)), *w);
        }
        self.turn = about(turned_by(&self.inverse(&arms), spin));
    }

    /// Follows the nodes over `step` and says where they are.
    fn stand(&mut self, bodies: &Bodies, state: &State, step: f64) -> Stand {
        let (mut centre, mut speed) = ([0.0; 3], [0.0; 3]);
        let each = || self.nodes.iter().zip(&self.parts);
        for (n, w) in each() {
            add_to(&mut centre, bodies.at(state, *n), *w);
            add_to(&mut speed, state.v[*n], *w);
        }
        let arms: Vec<V3> = (self.nodes.iter())
            .map(|n| sub(bodies.at(state, *n), centre))
            .collect();
        if step > 0.0 {
            // Seen from the middle of the step, a turn is one of the arms too.
            let mut spin = [0.0; 3];
            let mut middle = Vec::with_capacity(arms.len());
            for ((n, w), arm) in each().zip(&arms) {
                let own = sub(state.v[*n], speed);
                let half = sub(*arm, scale(own, 0.5 * step));
                add_to(&mut spin, cross(half, own), *w);
                middle.push(half);
            }
            let by = turned_by(&self.inverse(&middle), scale(spin, step));
            self.turn = times(&about(by), &self.turn);
        }
        Stand {
            place: add(centre, turned_by(&self.turn, self.arm)),
            inverse: self.inverse(&arms),
            centre,
            arms,
        }
    }

    fn inverse(&self, arms: &[V3]) -> M3 {
        let mut sum = [[0.0; 3]; 3];
        for (r, w) in arms.iter().zip(&self.parts) {
            let square = dot(*r, *r);
            for (i, row) in sum.iter_mut().enumerate() {
                for (j, s) in row.iter_mut().enumerate() {
                    *s += w * (if i == j { square } else { 0.0 } - r[i] * r[j]);
                }
            }
        }
        inverse(&sum).unwrap_or([[0.0; 3]; 3])
    }

    /// Spreads a force at the place of the link and a moment.
    fn take(&self, stand: &Stand, push: V3, twist: V3, force: &mut [V3]) {
        let arm = sub(stand.place, stand.centre);
        let whole = add(twist, cross(arm, push));
        let turning = turned_by(&stand.inverse, whole);
        for ((n, w), r) in self.nodes.iter().zip(&self.parts).zip(&stand.arms) {
            add_to(&mut force[*n], add(push, cross(turning, *r)), *w);
        }
    }

    /// At most so much does a force of 1 at the place speed it up there, and
    /// a moment of 1 its turning.
    fn yields(&self, bodies: &Bodies) -> Result<(f64, f64), ImpactError> {
        let mass: f64 = self.nodes.iter().map(|n| bodies.mass[*n]).sum();
        let mut centre = [0.0; 3];
        for (n, w) in self.nodes.iter().zip(&self.parts) {
            add_to(&mut centre, bodies.places[*n], *w);
        }
        let arms: Vec<V3> = (self.nodes.iter())
            .map(|n| sub(bodies.places[*n], centre))
            .collect();
        let inverse = self.inverse(&arms);
        let turns = (0..3).map(|k| inverse[k][k]).sum::<f64>() / mass;
        if !(turns > 0.0 && turns.is_finite()) {
            return Err(BAD);
        }
        Ok((1.0 / mass + dot(self.arm, self.arm) * turns, turns))
    }
}
