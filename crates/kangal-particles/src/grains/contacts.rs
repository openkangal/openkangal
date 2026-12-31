// SPDX-License-Identifier: AGPL-3.0-or-later
//! What touches what: for every ball the balls that are near, kept as long
//! as nothing has moved far, with what each contact remembers. Both balls of a
//! pair work out their push by themselves, in the same way to the last digit,
//! so no thread writes into the place of another.

mod walls;

use super::blows::{Blow, Met};
use super::flat::{self, Placed};
use super::law::{Law, Meeting, Memory, Push};
use super::state::{Body, Part};
use super::{Damp, Study, Warm};
use crate::grid::Grid;
use crate::parallel;
use crate::walls::{Hit, Motion, Pose, Wall, WallGrid};
use glam::DVec3;
use walls::{flat_on_walls, on_walls};

/// A ball that is near another one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    pub other: u32,
    /// As the one with the lower number sees it.
    pub memory: Memory,
}

/// A place on a wall a ball touched in the last step.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kept {
    pub wall: u16,
    /// In space, to the ball.
    normal: DVec3,
    pub memory: Memory,
    /// W/K.
    pub leads: f64,
}

/// So many places on walls a ball touches at a time.
const PLACES: usize = 4;

/// What acts on a ball, and what it does to walls.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Felt {
    pub force: DVec3,
    /// About the middle of its grain.
    pub moment: DVec3,
    pub press: f64,
    /// The largest overlap, as a part of the radius.
    pub deepest: f64,
    pub outlet: u16,
    /// J lost in this step, its share, and what the springs hold.
    pub lost: [f64; 3],
    pub held: f64,
    /// J the walls did in this step.
    pub work: f64,
    /// Heat: W that comes in, W/K of all ways and J of rubbing.
    pub warms: [f64; 3],
    /// Some of its contacts have ended, begun or spilt their water.
    pub is_told: bool,
    pub kept: [Option<Kept>; PLACES],
    /// Contacts with walls that are over.
    gone: [Option<Kept>; PLACES],
    hits: [Option<Hit>; PLACES],
}

impl Felt {
    pub fn hits(&self) -> impl Iterator<Item = &Hit> {
        self.hits.iter().flatten()
    }

    /// Adds `part` of what a push gives and takes besides moving.
    fn count(&mut self, push: &Push, part: f64) {
        for (sum, own) in self.lost.iter_mut().zip(push.lost) {
            *sum += part * own;
        }
        self.held += part * push.held;
        self.warms[2] += 0.5 * push.lost[1];
    }
}

/// How bodies act on each other.
pub(super) struct Rules<'a> {
    pub laws: Vec<Law>,
    /// So many materials.
    stuffs: usize,
    damp: Option<Damp>,
    warm: Option<&'a Warm>,
    /// So far apart two still do something to each other, m.
    pub longest: f64,
    /// By kind, when grains have flat faces.
    flats: Vec<Option<&'a flat::Solid>>,
}

impl<'a> Rules<'a> {
    pub fn of(study: &'a Study) -> Rules<'a> {
        Rules {
            laws: study.laws(),
            stuffs: study.stuffs.len(),
            damp: study.more.damp,
            warm: study.more.warm.as_ref(),
            longest: study.longest(),
            flats: study.kinds.iter().map(|k| k.shape.flat()).collect(),
        }
    }

    fn law(&self, a: usize, b: usize) -> &Law {
        &self.laws[a * self.stuffs + b]
    }

    /// Where the grains with flat faces are; empty when they are round.
    fn placed(&self, bodies: &[Body]) -> Vec<Placed<'a>> {
        if self.flats.iter().all(Option::is_none) {
            return Vec::new();
        }
        let of = |b: &Body| {
            let own = self.flats[b.kind as usize];
            own.map(|s| Placed::new(s, b.size, b.at, b.turn))
        };
        bodies.iter().filter_map(of).collect()
    }

    /// What two round bodies do to each other now, and J lost as they parted.
    fn meet(&self, law: &Law, m: &Meeting, memory: &mut Memory, dt: f64) -> (Option<Push>, f64) {
        let mut push = law.push(m, memory, dt);
        let mut lost = 0.0;
        if push.is_none() && memory.touching {
            lost = memory.part();
        }
        let Some(damp) = self.damp.filter(|_| memory.water > 0.0) else {
            return (push, lost);
        };
        let (twice, gap) = (2.0 * m.radius, -m.depth);
        if gap > damp.breaks(memory.water, twice) {
            memory.spilt = std::mem::take(&mut memory.water);
            return (push, lost);
        }
        let bridge = damp.bridge(memory.water, twice, gap);
        let away = m.speed.dot(m.normal);
        let force = -bridge.pull - bridge.slows * away;
        let own = push.get_or_insert_with(Push::default);
        own.force += m.normal * force;
        // What the bridge takes as they part it gives back as they come.
        own.lost[0] -= force * away * dt;
        (push, lost)
    }

    /// Does the contact wait for its water?
    fn asks(&self, m: &Memory) -> bool {
        self.damp.is_some() && m.touching && m.water == 0.0
    }
}

/// The balls with their neighbours.
#[derive(Clone, Debug, Default)]
pub(super) struct Contacts {
    pub starts: Vec<u32>,
    pub near: Vec<Near>,
    pub felt: Vec<Felt>,
    /// Where each ball was when the neighbours were looked for, and how far it
    /// may move until they are again.
    built: Vec<DVec3>,
    spare: f64,
}

/// The walls now.
pub(super) struct Around<'a> {
    pub walls: &'a [Wall],
    pub grids: &'a [WallGrid],
    pub poses: &'a [Pose],
    /// How fast each one turns that swings, rad/s.
    pub swings: &'a [f64],
    pub time: f64,
}

impl Around<'_> {
    /// How fast the surface of wall `w` goes at `place`, and how it turns.
    fn goes(&self, w: usize, place: DVec3) -> [DVec3; 2] {
        let wall = &self.walls[w];
        match wall.motion {
            Motion::Swings(h) => {
                let spin = h.axis * self.swings[w];
                [spin.cross(place - h.point), spin]
            }
            _ => [wall.velocity(place, self.time), wall.turning(self.time)],
        }
    }
}

impl Contacts {
    /// Has a ball moved so far that the neighbours may be others?
    pub fn is_old(&self, parts: &[Part]) -> bool {
        let far = 0.25 * self.spare * self.spare;
        let moved = |(p, b): (&Part, &DVec3)| p.at.distance_squared(*b) > far;
        self.built.len() != parts.len() || parts.iter().zip(&self.built).any(moved)
    }

    /// Looks for the neighbours again. `was` has the number each ball had
    /// before, `u32::MAX` for a new one; the order has not changed. `longest`
    /// is how far apart two still do something to each other, and bodies that
    /// `is_held` says are held by a bond do not meet.
    pub fn renew(
        &mut self,
        parts: &[Part],
        was: &[u32],
        [spare, longest]: [f64; 2],
        is_held: &(dyn Fn(u32, u32) -> bool + Sync),
        threads: usize,
    ) {
        let spare_all = spare + longest;
        let widest = parts
            .iter()
            .map(|p| p.radius)
            .fold(0.0, kangal_field::larger);
        let at: Vec<DVec3> = parts.iter().map(|p| p.at).collect();
        let grid = Grid::new(&at, 2.0 * widest + spare_all);
        let old = std::mem::take(self);
        let piece = parts.len().div_ceil(threads.max(1)).max(1);
        let mut rows: Vec<(Vec<u32>, Vec<Near>)> =
            vec![Default::default(); parts.len().div_ceil(piece)];
        parallel::each(threads, &mut rows, |k, (ends, near)| {
            for i in k * piece..((k + 1) * piece).min(parts.len()) {
                let own = &parts[i];
                let first = near.len();
                grid.near(own.at, own.radius + widest + spare_all, |j| {
                    let other = &parts[j as usize];
                    let reach = own.radius + other.radius + spare_all;
                    let is_near = own.at.distance_squared(other.at) < reach * reach;
                    if is_near && own.body != other.body && !is_held(own.body, other.body) {
                        near.push(Near {
                            other: j,
                            memory: old.memory(was[i], was[j as usize]),
                        });
                    }
                });
                near[first..].sort_unstable_by_key(|n| n.other);
                ends.push(near.len() as u32);
            }
        });
        self.starts = vec![0];
        for (ends, near) in rows {
            let first = self.near.len() as u32;
            self.starts.extend(ends.iter().map(|e| first + e));
            self.near.extend(near);
        }
        let felt = |w: &u32| old.felt.get(*w as usize).copied().unwrap_or_default();
        self.felt = was.iter().map(felt).collect();
        self.built = at;
        self.spare = spare;
    }

    /// What the contact of the balls `a` and `b` remembered.
    fn memory(&self, a: u32, b: u32) -> Memory {
        if a == u32::MAX || b == u32::MAX {
            return Memory::default();
        }
        let row = self.starts[a as usize] as usize..self.starts[a as usize + 1] as usize;
        let row = &self.near[row];
        let found = row.binary_search_by_key(&b, |n| n.other);
        found.map_or_else(|_| Memory::default(), |i| row[i].memory)
    }

    /// Works out what acts on every ball.
    pub fn work(
        &mut self,
        parts: &[Part],
        bodies: &[Body],
        around: &Around,
        rules: &Rules,
        dt: f64,
        threads: Option<usize>,
    ) {
        let placed = rules.placed(bodies);
        // A contact with a wall costs about as much as some with grains.
        let threads = parallel::threads(threads, self.near.len() + 4 * parts.len());
        let (starts, near, felt) = (&self.starts, &mut self.near, &mut self.felt);
        parallel::rows(threads, starts, near, felt, |i, row, felt| {
            let own = &parts[i];
            let mut out = Felt {
                kept: felt.kept,
                ..Felt::default()
            };
            for n in row {
                on_grain(parts, bodies, &placed, rules, dt, i, n, &mut out);
            }
            match placed.get(own.body as usize) {
                Some(p) => flat_on_walls(
                    p,
                    own,
                    &bodies[own.body as usize],
                    around,
                    rules,
                    dt,
                    &mut out,
                ),
                None => on_walls(own, &bodies[own.body as usize], around, rules, dt, &mut out),
            }
            *felt = out;
        });
    }

    /// The blows that ended in this step, in the order of the balls.
    pub fn ended(&self, parts: &[Part], bodies: &[Body], out: &mut Vec<Blow>) {
        for (i, felt) in self.felt.iter().enumerate().filter(|f| f.1.is_told) {
            let a = parts[i].body;
            let own = &bodies[a as usize];
            let row = self.starts[i] as usize..self.starts[i + 1] as usize;
            for n in &self.near[row] {
                if !n.memory.ended || (n.other as usize) < i {
                    continue;
                }
                let b = parts[n.other as usize].body;
                let other = &bodies[b as usize];
                let mass = own.mass * other.mass / (own.mass + other.mass);
                out.push(Blow {
                    met: Met::Grains(own.kind.min(other.kind), own.kind.max(other.kind)),
                    bodies: [Some(a), Some(b)],
                    energy: 0.5 * mass * n.memory.fast * n.memory.fast,
                    lost: n.memory.lost,
                });
            }
            for k in felt
                .gone
                .iter()
                .chain(&felt.kept)
                .flatten()
                .filter(|k| k.memory.ended)
            {
                out.push(Blow {
                    met: Met::Wall(u32::from(k.wall)),
                    bodies: [Some(a), None],
                    energy: 0.5 * own.mass * k.memory.fast * k.memory.fast,
                    lost: k.memory.lost,
                });
            }
        }
    }
}

/// Adds what the ball `n.other` does to ball `i`.
#[allow(clippy::too_many_arguments)]
fn on_grain(
    parts: &[Part],
    bodies: &[Body],
    placed: &[Placed],
    rules: &Rules,
    dt: f64,
    i: usize,
    n: &mut Near,
    out: &mut Felt,
) {
    let j = n.other as usize;
    let (lo, hi) = (i.min(j), i.max(j));
    let (a, b) = (&parts[lo], &parts[hi]);
    let away = a.at - b.at;
    let reach = a.radius + b.radius;
    let square = away.length_squared();
    n.memory.go_on();
    let far = reach + rules.longest;
    if square >= far * far && n.memory.is_idle() {
        return;
    }
    let distance = square.sqrt();
    let mut normal = match distance > 0.0 {
        true => away / distance,
        false => DVec3::Z,
    };
    let mut depth = reach - distance;
    let mut place = b.at + normal * (b.radius - 0.5 * depth);
    let patch = match placed.is_empty() {
        true => None,
        false => {
            let found = flat::between(&placed[a.body as usize], &placed[b.body as usize]);
            let Some(p) = found else {
                part_flat(&mut n.memory, out, 0.5);
                return;
            };
            (normal, depth, place) = (p.normal, p.depth, p.place);
            Some(p)
        }
    };
    let (ga, gb) = (&bodies[a.body as usize], &bodies[b.body as usize]);
    let goes = |g: &Body| g.velocity + g.spin.cross(place - g.at);
    let meeting = Meeting {
        radius: a.radius * b.radius / reach,
        mass: ga.mass * gb.mass / (ga.mass + gb.mass),
        depth,
        normal,
        speed: goes(ga) - goes(gb),
        turning: ga.spin - gb.spin,
    };
    let stuffs = [a.stuff as usize, b.stuff as usize];
    let law = rules.law(stuffs[0], stuffs[1]);
    let (push, lost) = match &patch {
        Some(p) => {
            let across = a.radius.min(b.radius);
            (
                Some(flat::push(law, &meeting, p, across, &mut n.memory, dt)),
                0.0,
            )
        }
        None => rules.meet(law, &meeting, &mut n.memory, dt),
    };
    out.lost[0] += 0.5 * lost;
    out.is_told |= n.memory.ended || n.memory.spilt > 0.0 || rules.asks(&n.memory);
    if let Some(warm) = rules.warm {
        let half = push.as_ref().map_or(0.0, |p| p.half);
        let leads = warm.leads(stuffs, half, 2.0 * meeting.radius, -depth);
        let other = if i == lo { gb } else { ga };
        let own = if i == lo { ga } else { gb };
        out.warms[0] += leads * (other.temperature - own.temperature);
        out.warms[1] += leads;
    }
    let Some(push) = push else {
        return;
    };
    let own = &parts[i];
    let sign = if i == lo { 1.0 } else { -1.0 };
    let force = push.force * sign;
    out.force += force;
    out.moment += (place - bodies[own.body as usize].at).cross(force);
    out.moment += push.moment * sign;
    out.press += push.press;
    out.deepest = out.deepest.max(depth / own.radius);
    out.count(&push, 0.5);
}

/// Two bodies with flat faces are apart: ends their contact, if there was one.
fn part_flat(memory: &mut Memory, out: &mut Felt, share: f64) {
    if memory.touching {
        out.lost[0] += share * memory.part();
        out.is_told = true;
    }
}
