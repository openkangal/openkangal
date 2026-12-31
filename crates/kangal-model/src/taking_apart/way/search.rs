// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search for a way out (docs/design/way-out.md, "The search"): places by
//! chance, joined by moves that are free, until the place where the part stands
//! hangs together with one it leaves the product from in a straight line.

use super::motion::{Move, Pose, Scene};
use super::openings::openings;
use glam::{DMat3, DQuat, DVec3};
use kangal_kernel::parallel;
use std::collections::BinaryHeap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Places tried side by side. All of one lot are drawn from what was there
/// before it, so the way does not depend on the number of threads.
const LOT: usize = 32;
/// Lots before the search ends by itself: the only limit where there is no
/// clock.
const MOST_LOTS: usize = 20_000;
/// The nearest places a new one is joined to.
const NEAR: usize = 6;
/// Where the part stands, and what all places outside are one of.
const START: usize = 0;
const OUTSIDE: usize = 1;

/// The ways along the axes of the product.
pub const AXES: [DVec3; 6] = [
    DVec3::Z,
    DVec3::X,
    DVec3::Y,
    DVec3::NEG_Z,
    DVec3::NEG_X,
    DVec3::NEG_Y,
];

/// Numbers by chance, the same ones in every run: the same product gives the
/// same way.
pub struct Chance(u64);

impl Chance {
    pub fn new(k: u64) -> Chance {
        Chance(k ^ 0x5EED_0F0A_57A9)
    }

    pub fn draw(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn below(&mut self, n: usize) -> usize {
        ((self.draw() * n as f64) as usize).min(n.saturating_sub(1))
    }

    pub fn around(&mut self) -> f64 {
        2.0 * self.draw() - 1.0
    }

    /// Any direction, as likely as another.
    fn direction(&mut self) -> DVec3 {
        let (z, a) = (self.around(), TAU * self.draw());
        let r = (1.0 - z * z).max(0.0).sqrt();
        DVec3::new(r * a.cos(), r * a.sin(), z)
    }

    /// Any turn, as likely as another.
    fn turn(&mut self) -> DQuat {
        let (u, a, b) = (self.draw(), TAU * self.draw(), TAU * self.draw());
        let (p, q) = ((1.0 - u).sqrt(), u.sqrt());
        DQuat::from_xyzw(p * a.sin(), p * a.cos(), q * b.sin(), q * b.cos()).normalize()
    }
}

/// The 24 ways a block stands square to the axes.
pub fn square_turns() -> Vec<DQuat> {
    let of = |up: DVec3| {
        let side = up.any_orthonormal_vector();
        let turn = DQuat::from_mat3(&DMat3::from_cols(side, up.cross(side), up));
        (0..4).map(move |k| {
            let about = DQuat::from_axis_angle(up, FRAC_PI_2 * f64::from(k));
            (about * turn).normalize()
        })
    };
    AXES.into_iter().flat_map(of).collect()
}

/// What came of one place tried.
struct Found {
    pose: Pose,
    /// The places it hangs together with, and those between.
    links: Vec<(usize, Vec<Pose>)>,
    /// Where it stands once it left straight.
    outside: Option<Pose>,
}

pub struct Search<'a> {
    pub scene: &'a Scene,
    /// The box of all that stands still.
    pub rest: (DVec3, DVec3),
    /// The eight corners the part lies between, from its middle.
    pub corners: Vec<DVec3>,
    /// How far from the rest the part is left.
    pub gap: f64,
    turns: Vec<DQuat>,
    poses: Vec<Pose>,
    links: Vec<Vec<usize>>,
    /// Places that hang together have one root.
    root: Vec<usize>,
}

impl<'a> Search<'a> {
    pub fn new(
        scene: &'a Scene,
        rest: (DVec3, DVec3),
        part: (DVec3, DVec3),
        gap: f64,
        start: Pose,
    ) -> Search<'a> {
        let pick = |k: usize, a: usize| {
            if k >> a & 1 == 0 {
                part.0[a]
            } else {
                part.1[a]
            }
        };
        let corners = (0..8).map(|k| DVec3::new(pick(k, 0), pick(k, 1), pick(k, 2)));
        Search {
            scene,
            rest,
            corners: corners.collect(),
            gap,
            turns: square_turns(),
            // The one outside is no place: it is never moved from.
            poses: vec![start, start],
            links: vec![Vec::new(); 2],
            root: vec![START, OUTSIDE],
        }
    }

    /// The places of a way from where the part stands to outside, both among
    /// them; `None` when `late` says stop, or all lots are drawn.
    pub fn run(&mut self, late: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Pose>> {
        if let Some(out) = self.leaves(&self.poses[START]) {
            return Some(vec![self.poses[START], out]);
        }
        // What lies in front of openings first: mostly the part only has to be
        // brought there from where it stands.
        let ahead = openings(self.scene, self.rest, &self.poses[START], late);
        for lot in ahead.chunks(LOT) {
            let found = parallel::map(lot.len(), |k| match late() {
                true => None,
                false => Some(self.settle(lot[k], None)),
            });
            if self.joined(found) {
                return Some(self.path());
            }
        }
        for lot in 0..MOST_LOTS {
            if late() {
                return None;
            }
            let found = parallel::map(LOT, |k| {
                let mut chance = Chance::new((lot * LOT + k) as u64);
                match late() {
                    true => None,
                    false => self.one(&mut chance),
                }
            });
            if self.joined(found) {
                return Some(self.path());
            }
        }
        None
    }

    /// Keeps what was found. Does the start now hang together with outside?
    fn joined(&mut self, found: Vec<Option<Found>>) -> bool {
        for f in found.into_iter().flatten() {
            self.keep(f);
        }
        // A root is older than what hangs on it: one round straightens all.
        for i in 0..self.root.len() {
            self.root[i] = self.root[self.root[i]];
        }
        self.root_of(START) == self.root_of(OUTSIDE)
    }

    fn root_of(&self, mut i: usize) -> usize {
        while self.root[i] != i {
            i = self.root[i];
        }
        i
    }

    fn add(&mut self, pose: Pose) -> usize {
        self.poses.push(pose);
        self.links.push(Vec::new());
        self.root.push(self.root.len());
        self.poses.len() - 1
    }

    fn link(&mut self, a: usize, b: usize) {
        self.links[a].push(b);
        self.links[b].push(a);
        let (a, b) = (self.root_of(a), self.root_of(b));
        // The older one stays the root: START and OUTSIDE are found at once.
        self.root[a.max(b)] = a.min(b);
    }

    fn keep(&mut self, f: Found) {
        let new = self.add(f.pose);
        for (to, between) in f.links {
            let mut at = new;
            for pose in between {
                let next = self.add(pose);
                self.link(at, next);
                at = next;
            }
            self.link(at, to);
        }
        if let Some(out) = f.outside {
            // Places on the way out as well: where it begins there may be no
            // room to turn.
            let mut at = new;
            for share in [0.25, 0.5, 0.75, 1.0] {
                let next = self.add(Pose {
                    at: f.pose.at.lerp(out.at, share),
                    ..out
                });
                self.link(at, next);
                at = next;
            }
            self.link(at, OUTSIDE);
        }
    }

    /// A place by chance, joined to those that are there.
    fn one(&self, chance: &mut Chance) -> Option<Found> {
        let kind = chance.draw();
        let (pose, from) = if kind < 0.55 {
            // From a place the part gets to: along something, or turned.
            let from = self.reached(chance);
            let here = self.poses[from];
            let axis = match chance.below(3) {
                0 => chance.direction(),
                1 => here.turn * AXES[chance.below(6)],
                _ => AXES[chance.below(6)],
            };
            let pose = if kind < 0.35 {
                let most = (self.rest.1 - self.rest.0).length() + 2.0 * self.scene.reach;
                let far = self.scene.slides(&here, axis, most);
                let far = (far - self.scene.least).max(0.0);
                if far < 2.0 * self.scene.least {
                    return None;
                }
                let share = if chance.draw() < 0.4 {
                    1.0
                } else {
                    chance.draw()
                };
                Pose {
                    at: here.at + axis * (far * share),
                    ..here
                }
            } else {
                let angle = match chance.below(3) {
                    0 => PI * chance.around(),
                    1 => 0.3 * chance.around(),
                    _ => FRAC_PI_2,
                };
                let turn = DQuat::from_axis_angle(axis, angle) * here.turn;
                let pose = Pose {
                    turn: turn.normalize(),
                    ..here
                };
                if !self.scene.goes(&Move::between(here, pose)) {
                    return None;
                }
                pose
            };
            (pose, Some(from))
        } else {
            (self.anywhere(chance)?, None)
        };
        Some(self.settle(pose, from))
    }

    /// Joins `pose`, got to from `from`, to the places beside it and to outside.
    fn settle(&self, pose: Pose, from: Option<usize>) -> Found {
        let mut links: Vec<(usize, Vec<Pose>)> = Vec::new();
        links.extend(from.map(|f| (f, Vec::new())));
        for to in self.beside(&pose, from) {
            if let Some(between) = self.joins(pose, self.poses[to]) {
                links.push((to, between));
            }
        }
        let outside = self.leaves(&pose);
        Found {
            pose,
            links,
            outside,
        }
    }

    /// One of the places that hang together with where the part stands.
    fn reached(&self, chance: &mut Chance) -> usize {
        let start = self.root_of(START);
        for _ in 0..20 {
            let i = chance.below(self.poses.len());
            if i != OUTSIDE && self.root_of(i) == start {
                return i;
            }
        }
        START
    }

    /// A free place anywhere about the product.
    fn anywhere(&self, chance: &mut Chance) -> Option<Pose> {
        let wide = DVec3::splat(self.scene.reach);
        let (lo, hi) = (self.rest.0 - wide, self.rest.1 + wide);
        let part = DVec3::new(chance.draw(), chance.draw(), chance.draw());
        // Most things stand square to each other, and an opening is mostly
        // passed so: these turns come more often than all others.
        let turn = match chance.below(10) {
            0..=3 => self.turns[chance.below(self.turns.len())] * self.poses[START].turn,
            4..=6 => self.poses[self.reached(chance)].turn,
            _ => chance.turn(),
        };
        let pose = Pose {
            at: lo + (hi - lo) * part,
            turn,
        };
        if self.scene.is_free(&pose) {
            return Some(pose);
        }
        // In the way of something: a free place between it and another one
        // that is in the way lies in an opening, where chance rarely comes.
        let by = chance.direction() * (self.scene.reach * 1.5 * chance.draw());
        let other = Pose {
            at: pose.at + by,
            ..pose
        };
        let middle = Pose {
            at: pose.at + by * 0.5,
            ..pose
        };
        (self.scene.is_free(&middle) && !self.scene.is_free(&other)).then_some(middle)
    }

    pub(super) fn far(&self, a: &Pose, b: &Pose) -> f64 {
        let turn = 2.0 * a.turn.dot(b.turn).abs().min(1.0).acos();
        a.at.distance(b.at) + self.scene.reach * turn
    }

    /// The nearest places that do not hang together with each other, nor with
    /// the one the pose came from.
    fn beside(&self, pose: &Pose, from: Option<usize>) -> Vec<usize> {
        let own = from.map(|f| self.root_of(f));
        let mut all: Vec<(f64, usize)> = (self.poses.iter().enumerate())
            .filter(|(i, _)| *i != OUTSIDE && Some(self.root_of(*i)) != own)
            .map(|(i, p)| (self.far(pose, p), i))
            .collect();
        let near = 8 * NEAR;
        if near < all.len() {
            all.select_nth_unstable_by(near, |a, b| a.0.total_cmp(&b.0));
            all.truncate(near);
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<usize> = Vec::new();
        for (_, i) in all {
            let root = self.root_of(i);
            let known = out.iter().filter(|o| self.root_of(**o) == root).count();
            // Two of those that hang together: the nearest may stand behind a wall.
            if known < 2 {
                out.push(i);
            }
            if out.len() == NEAR {
                break;
            }
        }
        out
    }

    /// The places between when the part gets from `a` to `b`: at once, turned
    /// first and then moved, or moved first.
    pub(super) fn joins(&self, a: Pose, b: Pose) -> Option<Vec<Pose>> {
        if self.scene.goes(&Move::between(a, b)) {
            return Some(Vec::new());
        }
        let turned = Pose { at: a.at, ..b };
        let moved = Pose { at: b.at, ..a };
        [turned, moved].into_iter().find_map(|m| {
            let ways = [Move::between(a, m), Move::between(m, b)];
            let bent = ways.iter().all(|w| w.length(self.scene.reach) > 1e-9);
            (bent && ways.iter().all(|w| self.scene.goes(w))).then(|| vec![m])
        })
    }

    /// The nearest place clear of the box of all the rest that the part gets to
    /// from `pose` straight along an axis of the product.
    pub(super) fn leaves(&self, pose: &Pose) -> Option<Pose> {
        let mut ways: Vec<(f64, DVec3)> = AXES
            .iter()
            .map(|d| {
                let own = self
                    .corners
                    .iter()
                    .map(|c| (pose.turn * *c + pose.at).dot(*d));
                let begins = own.fold(f64::INFINITY, f64::min);
                let ends = self.rest.0.dot(*d).max(self.rest.1.dot(*d));
                (ends - begins + self.gap, *d)
            })
            .collect();
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        if ways[0].0 <= 0.0 {
            // It is out already.
            return Some(*pose);
        }
        ways.into_iter().find_map(|(far, d)| {
            let out = Pose {
                at: pose.at + d * far,
                ..*pose
            };
            self.scene.goes(&Move::between(*pose, out)).then_some(out)
        })
    }

    /// The shortest of the ways found so far, from START to a place outside.
    fn path(&self) -> Vec<Pose> {
        #[derive(PartialEq)]
        struct Open(f64, usize);
        impl Eq for Open {}
        impl PartialOrd for Open {
            fn partial_cmp(&self, o: &Open) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Open {
            fn cmp(&self, o: &Open) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
            }
        }
        let mut far = vec![f64::INFINITY; self.poses.len()];
        let mut before = vec![START; self.poses.len()];
        far[START] = 0.0;
        let mut open = BinaryHeap::from([Open(0.0, START)]);
        while let Some(Open(d, i)) = open.pop() {
            if i == OUTSIDE {
                break;
            }
            if d > far[i] {
                continue;
            }
            for &j in &self.links[i] {
                let step = match j {
                    OUTSIDE => 0.0,
                    _ => self.far(&self.poses[i], &self.poses[j]),
                };
                if d + step < far[j] {
                    far[j] = d + step;
                    before[j] = i;
                    open.push(Open(far[j], j));
                }
            }
        }
        let mut out = Vec::new();
        let mut at = before[OUTSIDE];
        while at != START {
            out.push(self.poses[at]);
            at = before[at];
        }
        out.push(self.poses[START]);
        out.reverse();
        out
    }
}
