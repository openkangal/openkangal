// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls thinner than the cells.
//!
//! The distances at the corners of a cell do not tell a wall that runs between two
//! corners, both in the fluid. So near thin walls the edges of the tetrahedra a cell is
//! cut into are followed from end to end: where one enters a wall and where it leaves it
//! belongs to the edge, and all cells round it cut there. The two sides then lie in parts
//! of their own (`parting.rs`).
//!
//! Where the ends of an edge touch round the wall on a side of a cell, as at the rim of a
//! sheet, that side is open: there the wall is cut off within a cell, like every sharp edge.
//! A wall of which nothing is left so, as of a pin, is told.
//!
//! In a cell with a corner in the wall an edge counts as free when its ends touch by way of
//! other corners of the cell: the tip of a blade is cut off there as that of any body. To
//! follow it closer leaves slivers, and a flow that does not settle.

use super::closing::Closing;
use super::distances::{coarsest, Distances, Spot};
use super::halving::{corner_index, Halved, Key};
use super::links::Work;
use super::rims::Rims;
use super::trace::{self, Crossing};
use crate::parallel::{self, TO_WALL};
use crate::region::{Nearest, Thin, Walls};
use crate::FlowError;
use glam::DVec3;
use std::collections::hash_map::{Entry, HashMap};
use std::collections::HashSet;

/// A line between two corners, the lower one first.
pub(super) type Edge = (Key, Key);

/// Two corners of a cell with a wall between them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Between {
    /// The one the crossing is counted from, and the other.
    pub ends: [usize; 2],
    pub crossing: Crossing,
}

#[derive(Default)]
pub(super) struct Sheets {
    through: HashMap<Edge, Crossing>,
    /// Cells with all corners in the fluid and a wall inside.
    held: Vec<u32>,
}

/// What a search has asked of the walls: used again when the cells are cut.
#[derive(Default)]
pub(super) struct Asked {
    /// The distance to the wall in the middle of each cell.
    pub middle: Vec<f64>,
    pub corners: HashMap<Key, Spot>,
}

/// The pairs of corners that are joined by an edge of one of the six tetrahedra.
pub(super) fn edges() -> impl Iterator<Item = (usize, usize)> {
    (0..8usize).flat_map(|a| (a + 1..8).filter(move |b| a & b == a).map(move |b| (a, b)))
}

impl Sheets {
    /// Looks for walls between the corners of all cells, and halves cells until those with
    /// one have the size of their neighbours.
    pub fn new(
        halved: &mut Halved,
        work: &Work,
        allowed: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Sheets, Asked), FlowError> {
        loop {
            let (closing, fine) = Closing::of(work.openings, work.walls, halved);
            let mut distances = Distances::new(halved, work.walls, &closing, fine);
            let (sheets, middle) = Sheets::find(halved, work, &mut distances, stopped)?;
            let corners = distances.known;
            let uneven = sheets.uneven(halved);
            if uneven.is_empty() {
                return Ok((sheets, Asked { middle, corners }));
            }
            halved.halve(&uneven);
            if halved.cells.len() > allowed {
                return Err(FlowError::TooManyCells { allowed });
            }
        }
    }

    fn find(
        halved: &Halved,
        work: &Work,
        distances: &mut Distances,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Sheets, Vec<f64>), FlowError> {
        let mut search = Search {
            halved,
            walls: work.walls,
            nearest: HashMap::new(),
            backed: HashMap::new(),
            edges: HashMap::new(),
            open: Vec::new(),
        };
        let mut middles = Vec::with_capacity(halved.cells.len());
        let mut held = Vec::new();
        // Cells that know a wall by a corner in it.
        let mut knowing = Vec::new();
        // What is asked of the walls for a block of cells is asked at once, on many threads; what
        // follows from it is told cell by cell, in order, so the cells do not hang on the threads.
        for (block, cells) in halved.cells.chunks(BLOCK).enumerate() {
            if stopped() {
                return Err(FlowError::Stopped);
            }
            let found = parallel::ask(cells.len(), TO_WALL, |i| {
                Some(work.walls.nearest(halved.extent(cells[i]).0))
            });
            let mut near = Vec::new();
            for (i, (k, n)) in cells.iter().zip(found.into_iter().flatten()).enumerate() {
                middles.push(n.distance);
                let (middle, size) = halved.extent(*k);
                if n.distance.abs() <= 0.5 * size.length() * (1.0 + 1e-6) {
                    near.push(Near {
                        cell: (block * BLOCK + i) as u32,
                        k: *k,
                        n,
                        middle,
                        long: size.length(),
                    });
                }
            }
            let keys: Vec<Key> = near.iter().map(|c| c.k).collect();
            distances.ready(&keys);
            let wet: Vec<_> = (keys.iter())
                .map(|k| distances.corners(*k).map(|c| c.distance >= 0.0))
                .collect();
            let thin = search.thin(&near, &wet);
            for ((c, wet), _) in near.iter().zip(&wet).zip(&thin).filter(|c| *c.1) {
                search.follow(c.k, *wet);
            }
            search.trace();
            for ((c, wet), thin) in near.iter().zip(wet).zip(thin) {
                let all = wet.iter().all(|w| *w);
                if thin && !all {
                    // The way round a rim through its opening is none.
                    let corners = distances.corners(c.k);
                    knowing.push((c.k, corners.map(|c| c.distance >= 0.0 && c.before >= 0.0)));
                }
                if all && (c.n.distance < 0.0 || thin && search.holds(c.k, c.n)) {
                    held.push(c.cell);
                }
            }
        }
        for e in search.round(&knowing) {
            search.edges.insert(e, None);
        }
        let met = |(e, c): (Edge, Option<Crossing>)| Some((e, c?));
        let out = Sheets {
            through: search.edges.into_iter().filter_map(met).collect(),
            held,
        };
        Ok((out, middles))
    }

    /// The walls between the corners of a cell.
    pub fn of(&self, halved: &Halved, k: Key) -> Vec<Between> {
        if self.through.is_empty() {
            return Vec::new();
        }
        let even = seen_from(k);
        (edges())
            .filter_map(|(a, b)| {
                let (a, b) = (a ^ even, b ^ even);
                let (edge, turned) = edge(halved, k, a, b);
                let crossing = *self.through.get(&edge)?;
                let ends = if turned { [b, a] } else { [a, b] };
                Some(Between { ends, crossing })
            })
            .collect()
    }

    /// The name of the line between two corners of a cell, for [`Self::of`].
    pub fn name(halved: &Halved, k: Key, b: &Between) -> Edge {
        edge(halved, k, b.ends[0], b.ends[1]).0
    }

    /// Walls of which no cell knows anything; `walled`: the cells that end at one. At most a
    /// hundred.
    pub fn lost(&self, halved: &Halved, walls: &dyn Walls, walled: &[bool]) -> Vec<Thin> {
        if self.held.is_empty() {
            return Vec::new();
        }
        let corners = |k: Key| {
            (0..8).map(move |c| {
                let at = corner_index(k.at, c);
                coarsest(halved, Key { level: k.level, at })
            })
        };
        let known: HashSet<Key> = (halved.cells.iter().zip(walled))
            .filter(|(_, walled)| **walled)
            .flat_map(|(k, _)| corners(*k))
            .collect();
        (self.held.iter())
            .map(|i| halved.cells[*i as usize])
            .filter(|k| !corners(*k).any(|c| known.contains(&c)))
            .take(100)
            .map(|k| {
                let (middle, size) = halved.extent(k);
                Thin {
                    at: walls.nearest(middle).point,
                    wall: trace::thickness(walls, middle, size.length()),
                    cell: size.max_element(),
                }
            })
            .collect()
    }

    /// Cells to halve: where a wall runs between corners, a cell and all around it need the
    /// same size, for a corner in the middle of a side knows only the mean of its ends.
    pub fn uneven(&self, halved: &Halved) -> Vec<Key> {
        let mut out = HashSet::new();
        if self.through.is_empty() {
            return Vec::new();
        }
        for k in &halved.cells {
            if self.of(halved, *k).is_empty() {
                continue;
            }
            for other in halved.around(*k) {
                if halved.index.contains_key(&other) {
                    continue;
                }
                let parent = (other.level > 0).then(|| halved.parent(other));
                match parent.filter(|p| halved.index.contains_key(p)) {
                    Some(p) => out.insert(p),
                    None => out.insert(*k),
                };
            }
        }
        let mut out: Vec<Key> = out.into_iter().collect();
        out.sort_unstable();
        out
    }
}

/// The corner the diagonal of a cell starts at, as [`super::cutting::Seen`].
fn seen_from(k: Key) -> usize {
    (0..3).map(|a| ((k.at[a] % 2) as usize) << a).sum()
}

/// The line between two corners of a cell, and whether it runs from the second.
fn edge(halved: &Halved, k: Key, a: usize, b: usize) -> (Edge, bool) {
    let corner = |c| {
        let level = k.level;
        let at = corner_index(k.at, c);
        Key { level, at }
    };
    let (mut a, mut b) = (corner(a), corner(b));
    // A line in the last side of a region that repeats is that of the first side.
    let lines = &halved.lines;
    for axis in (0..3).filter(|axis| lines.repeats[*axis]) {
        let end = lines.count(axis) * lines.parts(axis, k.level);
        if a.at[axis] == end && b.at[axis] == end {
            a.at[axis] = 0;
            b.at[axis] = 0;
        }
    }
    let (a, b) = (coarsest(halved, a), coarsest(halved, b));
    if a < b {
        ((a, b), false)
    } else {
        ((b, a), true)
    }
}

struct Search<'a> {
    halved: &'a Halved,
    walls: &'a Rims<'a>,
    /// By corner.
    nearest: HashMap<Key, Nearest>,
    /// By corner and level of the cell: whether the wall there is as thick as the cell.
    backed: HashMap<(Key, u32), bool>,
    /// All that were followed.
    edges: HashMap<Edge, Option<Crossing>>,
    /// Those of them still to be traced.
    open: Vec<Edge>,
}

/// Cells whose walls are asked for at once: enough for all threads, and few enough to be held.
pub(super) const BLOCK: usize = 65_536;

/// A cell a wall comes close to.
struct Near {
    cell: u32,
    k: Key,
    /// Nearest to its middle.
    n: Nearest,
    middle: DVec3,
    /// From corner to corner.
    long: f64,
}

/// Whether the wall seen from a point goes on for `long` behind its surface: then the ball
/// of that size that touches the surface from within is all material.
fn is_backed(walls: &dyn Walls, p: DVec3, n: Nearest, long: f64) -> bool {
    let way = p - n.point;
    if n.distance >= long || (way.length() - n.distance).abs() > 1e-3 * long {
        return true;
    }
    let deep = 0.5 * long;
    let there = walls.nearest(n.point - way * (deep / n.distance));
    there.distance < -0.99 * deep
}

impl Search<'_> {
    fn at(&mut self, k: Key) -> Nearest {
        let (halved, walls) = (self.halved, self.walls);
        *(self.nearest.entry(k)).or_insert_with(|| walls.nearest(place(halved, k)))
    }

    /// Whether a wall near the corners of each cell or its middle is thinner than the cell is
    /// long from corner to corner.
    fn thin(&mut self, near: &[Near], wet: &[[bool; 8]]) -> Vec<bool> {
        let (halved, walls) = (self.halved, self.walls);
        let corner = |k: Key, c: usize| {
            let at = corner_index(k.at, c);
            coarsest(halved, Key { level: k.level, at })
        };
        // All corners: whether the wall is inside a cell is asked of the dry ones too.
        let corners: HashSet<Key> = (near.iter())
            .flat_map(|c| (0..8).map(move |i| corner(c.k, i)))
            .filter(|k| !self.nearest.contains_key(k))
            .collect();
        let corners: Vec<Key> = corners.into_iter().collect();
        let found = parallel::ask(corners.len(), TO_WALL, |i| {
            Some(walls.nearest(place(halved, corners[i])))
        });
        (self.nearest).extend(corners.into_iter().zip(found.into_iter().flatten()));
        let middles = parallel::ask(near.len(), TO_WALL, |i| {
            let c = &near[i];
            c.n.distance <= 1e-6 * c.long || is_backed(walls, c.middle, c.n, c.long)
        });
        // Asked ahead for the first cell of each size that has the corner.
        let mut asked = HashSet::new();
        let mut open = Vec::new();
        for ((c, wet), backed) in near.iter().zip(wet).zip(&middles) {
            for i in (0..8).filter(|i| *backed && wet[*i]) {
                let own = (corner(c.k, i), c.k.level);
                if !self.backed.contains_key(&own) && asked.insert(own) {
                    open.push((own, self.nearest[&own.0], c.long));
                }
            }
        }
        let is_held = |corner: Key, n: Nearest, long: f64| {
            n.distance <= 1e-6 * long || is_backed(walls, place(halved, corner), n, long)
        };
        let found = parallel::ask(open.len(), TO_WALL, |i| {
            let ((corner, _), n, long) = open[i];
            is_held(corner, n, long)
        });
        let ahead: HashMap<_, _> = (open.iter().zip(found))
            .map(|((own, _, long), found)| (*own, (*long, found)))
            .collect();
        // The first cell that gets as far as a corner decides for all others of its size. Where
        // cells bend that is now and then not the one it was asked for.
        let (nearest, backed) = (&self.nearest, &mut self.backed);
        let mut is_corner_backed = |own: (Key, u32), long: f64| {
            *backed.entry(own).or_insert_with(|| match ahead.get(&own) {
                Some((same, found)) if *same == long => *found,
                _ => is_held(own.0, nearest[&own.0], long),
            })
        };
        let mut out = Vec::with_capacity(near.len());
        for ((c, wet), middle) in near.iter().zip(wet).zip(middles) {
            let mut own = (0..8)
                .filter(|i| wet[*i])
                .map(|i| (corner(c.k, i), c.k.level));
            out.push(!middle || own.any(|own| !is_corner_backed(own, c.long)));
        }
        out
    }

    /// Takes note of the edges between corners in the fluid, for [`Self::trace`].
    fn follow(&mut self, k: Key, wet: [bool; 8]) {
        let even = seen_from(k);
        for (a, b) in edges() {
            let (a, b) = (a ^ even, b ^ even);
            if !(wet[a] && wet[b]) {
                continue;
            }
            let (e, _) = edge(self.halved, k, a, b);
            if let Entry::Vacant(own) = self.edges.entry(e) {
                own.insert(None);
                self.open.push(e);
            }
        }
    }

    /// Follows the edges that were noted.
    fn trace(&mut self) {
        let open = std::mem::take(&mut self.open);
        let ends: Vec<_> = (open.iter())
            .map(|e| [e.0, e.1].map(|k| (place(self.halved, k), self.at(k))))
            .collect();
        let found = parallel::ask(open.len(), 10 * TO_WALL, |i| {
            trace::between(self.walls, ends[i])
        });
        self.edges.extend(open.into_iter().zip(found));
    }

    /// The edges through a wall whose ends touch round it, by way of other corners of a cell.
    fn round(&self, cells: &[(Key, [bool; 8])]) -> Vec<Edge> {
        let mut out = Vec::new();
        for (k, wet) in cells {
            let even = seen_from(*k);
            let all: Vec<_> = (edges())
                .map(|(a, b)| (a ^ even, b ^ even))
                .filter(|(a, b)| wet[*a] && wet[*b])
                .filter_map(|(a, b)| {
                    let e = edge(self.halved, *k, a, b).0;
                    Some((a, b, e, self.edges.get(&e)?.is_none()))
                })
                .collect();
            let mut room: [usize; 8] = std::array::from_fn(|c| c);
            for (a, b, ..) in all.iter().filter(|e| e.3) {
                let (to, from) = (room[*a], room[*b]);
                let own = room.iter_mut().filter(|r| **r == from);
                own.for_each(|r| *r = to);
            }
            let round = all.iter().filter(|e| !e.3 && room[e.0] == room[e.1]);
            out.extend(round.map(|e| e.2));
        }
        out
    }

    /// Whether a wall is inside a cell: it holds the point nearest to its middle or to a
    /// corner, or one of its edges meets a wall.
    fn holds(&mut self, k: Key, n: Nearest) -> bool {
        let (middle, size) = self.halved.extent(k);
        let room = if self.halved.lines.bend.is_some() {
            DVec3::splat(0.35 * size.min_element())
        } else {
            size * (0.5 - 1e-6)
        };
        let inside = |n: Nearest| (n.point - middle).abs().cmplt(room).all();
        let even = seen_from(k);
        inside(n)
            || (0..8).any(|c| {
                let at = corner_index(k.at, c);
                let corner = coarsest(self.halved, Key { level: k.level, at });
                inside(self.at(corner))
            })
            || edges().any(|(a, b)| {
                let e = edge(self.halved, k, a ^ even, b ^ even).0;
                matches!(self.edges.get(&e), Some(Some(_)))
            })
    }
}

/// Where a corner is.
fn place(halved: &Halved, k: Key) -> DVec3 {
    halved.lines.point(k.level, k.at)
}
