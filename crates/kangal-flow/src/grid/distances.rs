// SPDX-License-Identifier: AGPL-3.0-or-later
//! The distance to the wall at the corners of cells.
//!
//! Where a small cell stands beside a large one, a corner of the small one can
//! lie in the middle of a side or an edge of the large one. There the mean of
//! the corners of the large one is taken, on the diagonal it is split along,
//! so both cells see the same wall. Of a bent cell the place of the corner is such
//! a mean as well: its sides are flat triangles.

use super::closing::Closing;
use super::halving::{corner_index, Halved, Key};
use crate::parallel::{self, TO_WALL};
use crate::region::{Nearest, Walls};
use glam::DVec3;
use std::collections::{HashMap, HashSet};

pub(super) struct Distances<'a> {
    halved: &'a Halved,
    walls: &'a dyn Walls,
    closing: &'a Closing<'a>,
    /// Size of the smallest cells at walls.
    fine: f64,
    pub known: HashMap<Key, Spot>,
}

/// A crossing of lines.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub at: DVec3,
    /// To the wall, negative in the material.
    pub distance: f64,
    /// Before the openings, negative beyond them.
    pub before: f64,
}

impl<'a> Distances<'a> {
    /// `fine`: the size of the smallest cells at walls.
    pub fn new(
        halved: &'a Halved,
        walls: &'a dyn Walls,
        closing: &'a Closing,
        fine: f64,
    ) -> Distances<'a> {
        Distances {
            halved,
            walls,
            closing,
            fine,
            known: HashMap::new(),
        }
    }

    /// At the eight corners of a cell.
    pub fn corners(&mut self, k: Key) -> [Spot; 8] {
        [0, 1, 2, 3, 4, 5, 6, 7].map(|c| {
            self.at(Key {
                level: k.level,
                at: corner_index(k.at, c),
            })
        })
    }

    /// Asks for the walls at the corners of these cells at once, on many threads;
    /// [`Self::corners`] then finds them.
    pub fn ready(&mut self, cells: &[Key]) {
        let mut open = Vec::new();
        for k in cells {
            open.extend((0..8).map(|c| Key {
                level: k.level,
                at: corner_index(k.at, c),
            }));
        }
        let mut asked = HashSet::new();
        let mut wanted = Vec::new();
        while let Some(k) = open.pop() {
            let k = self.coarsest(k);
            if self.known.contains_key(&k) || !asked.insert(k) {
                continue;
            }
            match self.ends(k) {
                Some((a, b)) => open.extend([a, b]),
                None => wanted.push(k),
            }
        }
        let own = &*self;
        let found = parallel::ask(wanted.len(), 2 * TO_WALL, |i| Some(own.root(wanted[i])));
        let found = wanted.into_iter().zip(found);
        (self.known).extend(found.filter_map(|(k, spot)| Some((k, spot?))));
    }

    /// At a crossing that lies between no two others.
    fn root(&self, k: Key) -> Spot {
        let lines = &self.halved.lines;
        let first = lines.point(k.level, self.first(k).at);
        Spot {
            at: lines.point(k.level, k.at),
            distance: self.measure(first),
            before: self.closing.before(first),
        }
    }

    /// Those of its corners that a neighbour has asked for, or that lie between two such.
    pub fn known_corners(&self, k: Key) -> impl Iterator<Item = Spot> + '_ {
        (0..8).filter_map(move |c| {
            self.known(Key {
                level: k.level,
                at: corner_index(k.at, c),
            })
        })
    }

    fn known(&self, k: Key) -> Option<Spot> {
        let k = self.coarsest(k);
        if let Some(v) = self.known.get(&k) {
            return Some(*v);
        }
        let (a, b) = self.ends(k)?;
        let (a, b) = (self.known(a)?, self.known(b)?);
        Some(between(a, b))
    }

    /// The crossings a corner of a cell takes its distance from, with how much each counts:
    /// itself, or the ends of the side it lies in the middle of.
    pub fn roots(&self, k: Key, corner: usize) -> Vec<(Key, f64)> {
        let at = corner_index(k.at, corner);
        let mut out = Vec::new();
        let mut open = vec![(Key { level: k.level, at }, 1.0)];
        while let Some((k, part)) = open.pop() {
            let k = self.coarsest(k);
            match self.ends(k) {
                Some((a, b)) => open.extend([(a, 0.5 * part), (b, 0.5 * part)]),
                None => out.push((k, part)),
            }
        }
        out
    }

    /// Where the wall was asked for at such a crossing.
    pub fn asked(&self, k: Key) -> DVec3 {
        let p = self.halved.lines.point(k.level, self.first(k).at);
        let here = self.walls.nearest(p);
        match self.closing.inwards(p) {
            Some((from, _)) if self.closing.over(here.point) <= 1e-3 * self.fine => from,
            None if here.distance < 0.0 => {
                let inside = self.closing.before_it(p, -here.distance);
                inside.unwrap_or(p)
            }
            _ => p,
        }
    }

    /// In the room itself. A wall ends at the plane of an opening, and there
    /// its end is as near as its side; so beside an opening the wall is taken
    /// as it is one cell farther inside, as if it went straight on. Less than
    /// a millionth of a cell is on the wall.
    fn measure(&self, p: DVec3) -> f64 {
        let ask = |p| self.walls.nearest(p).distance;
        let v = match self.closing.inwards(p) {
            // A wall that reaches the point is as it is; one that ends goes on along the
            // slope it has there.
            Some((from, way)) => {
                let side = |n: Nearest| self.closing.over(n.point) > 1e-3 * self.fine;
                let (here, inside) = (self.walls.nearest(p), self.walls.nearest(from));
                if side(here) {
                    here.distance
                } else if side(inside) {
                    let step = way.normalize_or_zero() * (0.25 * self.fine);
                    let slope = (inside.distance - ask(from - step)) / (0.25 * self.fine);
                    inside.distance + slope * way.length()
                } else {
                    inside.distance
                }
            }
            None => {
                let v = ask(p);
                match (v < 0.0).then(|| self.closing.before_it(p, -v)).flatten() {
                    Some(inside) => ask(inside).max(0.0),
                    None => v,
                }
            }
        };
        if v.abs() < 1e-6 * self.fine {
            0.0
        } else {
            v
        }
    }

    /// At a crossing of lines.
    fn at(&mut self, k: Key) -> Spot {
        let k = self.coarsest(k);
        if let Some(v) = self.known.get(&k) {
            return *v;
        }
        let v = match self.ends(k) {
            Some((a, b)) => {
                let (a, b) = (self.at(a), self.at(b));
                between(a, b)
            }
            None => self.root(k),
        };
        self.known.insert(k, v);
        v
    }

    /// Of a ring the two ends are the same wall, to the last digit: the one where the
    /// angle begins.
    fn first(&self, k: Key) -> Key {
        let lines = &self.halved.lines;
        let mut out = k;
        if lines.bend.is_some() && k.at[1] == lines.count(1) * lines.parts(1, k.level) {
            out.at[1] = 0;
        }
        out
    }

    fn coarsest(&self, k: Key) -> Key {
        coarsest(self.halved, k)
    }

    /// The two crossings a hanging corner lies between; none when no large
    /// cell stands there.
    fn ends(&self, k: Key) -> Option<(Key, Key)> {
        if k.level == 0 {
            return None;
        }
        let lines = &self.halved.lines;
        let odd = [0, 1, 2].map(|a| !lines.keep[a] && k.at[a] % 2 == 1);
        let half = |a: usize| if lines.keep[a] { k.at[a] } else { k.at[a] / 2 };
        let level = k.level - 1;
        let large = (0..8usize).any(|c| {
            let mut at = [0, 1, 2].map(half);
            for a in 0..3 {
                let end = lines.count(a) * lines.parts(a, level);
                if c >> a & 1 == 1 {
                    // On this side of the line, unless it runs through.
                    if odd[a] || (at[a] == 0 && !lines.repeats[a]) {
                        return false;
                    }
                    at[a] = (at[a] + end - 1) % end;
                } else if lines.repeats[a] {
                    at[a] %= end;
                }
            }
            self.halved.index.contains_key(&Key { level, at })
        });
        large.then(|| {
            // Of the diagonal of a side, which starts at the line with the even number.
            let end = |far: u32| Key {
                level,
                at: [0, 1, 2].map(|a| {
                    let low = half(a);
                    low + if odd[a] { (low + far) % 2 } else { 0 }
                }),
            };
            (end(0), end(1))
        })
    }
}

/// The same crossing in the lines of the coarsest level that has it.
pub(super) fn coarsest(halved: &Halved, mut k: Key) -> Key {
    let keep = halved.lines.keep;
    while k.level > 0 && (0..3).all(|a| keep[a] || k.at[a] % 2 == 0) {
        k = Key {
            level: k.level - 1,
            at: [0, 1, 2].map(|a| if keep[a] { k.at[a] } else { k.at[a] / 2 }),
        };
    }
    k
}

/// Halfway between two crossings, as the large cell sees it whose edge or side runs there.
fn between(a: Spot, b: Spot) -> Spot {
    Spot {
        at: (a.at + b.at) * 0.5,
        distance: 0.5 * (a.distance + b.distance),
        before: 0.5 * (a.before + b.before),
    }
}
