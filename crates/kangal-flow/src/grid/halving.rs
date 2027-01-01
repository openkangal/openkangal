// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells halved in all directions where the walls ask for it. Neighbours, also
//! those that share only a corner, differ by one halving at most.

use super::asked;
use super::lines::Lines;
use super::rims::Rims;
use crate::parallel::{self, TO_WALL};
use crate::region::{Fineness, Walls};
use crate::FlowError;
use glam::DVec3;
use std::collections::HashMap;

/// A cell by its level and its place in the lines of that level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Key {
    pub level: u32,
    pub at: [u32; 3],
}

pub(super) struct Halved {
    pub lines: Lines,
    pub cells: Vec<Key>,
    pub index: HashMap<Key, u32>,
}

/// Who stands beside a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Beside {
    Outside,
    Same(u32),
    Coarser(u32),
    /// Several, half as large.
    Finer,
}

impl Halved {
    /// The longest side of a cell that can be halved, m.
    pub fn cube(&self, k: Key) -> f64 {
        let size = self.extent(k).1;
        let free = (0..3).filter(|a| !self.lines.keep[*a]).map(|a| size[a]);
        free.fold(0.0, kangal_field::larger)
    }

    pub fn new(
        lines: Lines,
        walls: &Rims,
        fine: &Fineness,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Halved, FlowError> {
        let mut out = Halved {
            lines,
            cells: Vec::new(),
            index: HashMap::new(),
        };
        let [nx, ny, nz] = [0, 1, 2].map(|k| out.lines.count(k));
        let mut now: Vec<Key> = (0..nz)
            .flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| [x, y, z])))
            .map(|at| Key { level: 0, at })
            .collect();
        let deepest =
            (fine.finer.iter().map(|f| f.2)).fold(fine.at_walls.max(fine.in_gaps), u32::max);
        let deepest = deepest.max(asked::deepest(fine, fine.size.max_element()));
        if deepest > 16 {
            return Err(FlowError::BadInput("how often cells are halved"));
        }
        let mut split: HashMap<Key, bool> = now.iter().map(|k| (*k, false)).collect();
        for _ in 0..deepest {
            let mut next = Vec::new();
            // Whether a cell is wanted smaller hangs on nothing but its place.
            let open: Vec<Key> = now.into_iter().filter(|k| !split[k]).collect();
            let wanted = parallel::ask(open.len(), TO_WALL, |i| out.wanted(open[i], walls, fine));
            for (k, wanted) in open.into_iter().zip(wanted) {
                if split[&k] || !wanted {
                    continue;
                }
                out.split(k, &mut split, &mut next);
                if split.len() > 2 * fine.allowed {
                    return Err(FlowError::TooManyCells {
                        allowed: fine.allowed,
                    });
                }
            }
            if stopped() {
                return Err(FlowError::Stopped);
            }
            // Coarser cells halved for the sake of these may want more too.
            next.sort_unstable();
            now = next;
        }
        out.number(split);
        Ok(out)
    }

    /// Takes those cells that are not halved, in their order.
    fn number(&mut self, split: HashMap<Key, bool>) {
        self.cells = split.into_iter().filter(|e| !e.1).map(|e| e.0).collect();
        let deepest = self.cells.iter().map(|k| k.level).max().unwrap_or(0);
        self.cells
            .sort_by_cached_key(|k| (along_z_curve(&self.lines, *k, deepest), k.level));
        self.index = (self.cells.iter().enumerate())
            .map(|(i, k)| (*k, i as u32))
            .collect();
    }

    /// Halves these cells once more, and what neighbours need for it.
    pub fn halve(&mut self, cells: &[Key]) {
        let mut split: HashMap<Key, bool> = self.cells.iter().map(|k| (*k, false)).collect();
        for k in cells {
            self.split(*k, &mut split, &mut Vec::new());
        }
        self.number(split);
    }

    /// The middle and the size of a cell, m.
    pub fn extent(&self, k: Key) -> (DVec3, DVec3) {
        self.lines.extent(k.level, k.at)
    }

    fn wanted(&self, k: Key, walls: &Rims, fine: &Fineness) -> bool {
        let (middle, size) = self.extent(k);
        // A flat room is the same all along its thickness: only its other ways count.
        let own = match fine.slab {
            Some(s) => DVec3::from_array([0, 1, 2].map(|a| match a == s.axis {
                true => 0.0,
                false => size[a],
            })),
            None => size,
        };
        let half = 0.5 * own.length();
        let reach = if self.lines.bend.is_some() {
            DVec3::splat(half)
        } else {
            size * 0.5
        };
        let (low, high) = (middle - reach, middle + reach);
        let deeper = |level: u32| level > k.level;
        let boxed = (fine.finer.iter())
            .any(|(a, b, level)| deeper(*level) && low.cmplt(*b).all() && high.cmpgt(*a).all());
        if boxed {
            return true;
        }
        if asked::is_too_large((low, high), self.cube(k), walls, fine) {
            return true;
        }
        if !deeper(fine.at_walls.max(fine.in_gaps)) {
            return false;
        }
        let n = walls.nearest(middle);
        // Two more rows of small cells keep the jump away from the wall.
        if deeper(fine.at_walls) && n.distance.abs() < half + own.max_element() {
            return true;
        }
        deeper(fine.in_gaps) && n.distance.abs() < half && {
            // From the upper side of the flat cells there, if the wall has any.
            let high = walls.raised().map_or(0.0, |r| r.at(&n));
            let into = (middle - n.point) * (n.distance + high).signum();
            let far = 0.5 * f64::from(fine.across) * own.max_element();
            into.try_normalize()
                .is_some_and(|into| is_narrow(walls, n.point + into * high, into, far))
        }
    }

    /// Halves a cell, and before it every coarser cell it touches.
    fn split(&self, k: Key, split: &mut HashMap<Key, bool>, next: &mut Vec<Key>) {
        if split.insert(k, true) == Some(true) {
            return;
        }
        if k.level > 0 {
            for other in self.around(k) {
                let parent = self.parent(other);
                if split.get(&parent) == Some(&false) {
                    self.split(parent, split, next);
                }
            }
        }
        for c in 0..8usize {
            let bit = |a: usize| (c >> a & 1) as u32;
            if (0..3).any(|a| self.lines.keep[a] && bit(a) == 1) {
                continue;
            }
            let at = [0, 1, 2].map(|a| {
                if self.lines.keep[a] {
                    k.at[a]
                } else {
                    2 * k.at[a] + bit(a)
                }
            });
            let child = Key {
                level: k.level + 1,
                at,
            };
            split.insert(child, false);
            next.push(child);
        }
    }

    /// The 26 places around a cell that are inside, also beyond the ends where the
    /// flow repeats.
    pub fn around(&self, k: Key) -> impl Iterator<Item = Key> + '_ {
        (0..27i64).filter(|c| *c != 13).filter_map(move |c| {
            let step = [c % 3 - 1, c / 3 % 3 - 1, c / 9 - 1];
            self.moved(k, step)
        })
    }

    pub fn moved(&self, k: Key, step: [i64; 3]) -> Option<Key> {
        let mut at = [0; 3];
        for a in 0..3 {
            let to = i64::from(k.at[a]) + step[a];
            let end = i64::from(self.lines.count(a) * self.lines.parts(a, k.level));
            if !self.lines.repeats[a] && !(0..end).contains(&to) {
                return None;
            }
            at[a] = to.rem_euclid(end) as u32;
        }
        Some(Key { at, ..k })
    }

    pub fn parent(&self, k: Key) -> Key {
        Key {
            level: k.level - 1,
            at: [0, 1, 2].map(|a| {
                if self.lines.keep[a] {
                    k.at[a]
                } else {
                    k.at[a] / 2
                }
            }),
        }
    }

    /// The neighbour at side 0 to 5. Where the flow repeats, the one at the
    /// other end.
    pub fn beside(&self, k: Key, side: usize) -> Beside {
        let axis = side / 2;
        let mut step = [0; 3];
        step[axis] = if side % 2 == 0 { -1 } else { 1 };
        let Some(other) = self.moved(k, step) else {
            return Beside::Outside;
        };
        if let Some(i) = self.index.get(&other) {
            return Beside::Same(*i);
        }
        if other.level > 0 {
            if let Some(i) = self.index.get(&self.parent(other)) {
                return Beside::Coarser(*i);
            }
        }
        Beside::Finer
    }
}

/// Whether another wall stands opposite within twice `far` of this point of a
/// wall, looking straight `into` the fluid.
fn is_narrow(walls: &dyn Walls, from: DVec3, into: DVec3, far: f64) -> bool {
    [0.35, 0.65, 1.0].iter().any(|part| {
        let gone = far * part;
        let p = from + into * gone;
        let other = walls.nearest(p);
        other.distance <= 0.0
            || (other.distance < 0.9 * gone && (p - other.point).dot(into) < -0.5 * other.distance)
    })
}

/// The line numbers of a corner; its bits say low or high along x, y, z.
pub(super) fn corner_index(at: [u32; 3], c: usize) -> [u32; 3] {
    [0, 1, 2].map(|a| at[a] + (c >> a & 1) as u32)
}

/// Cells near each other in the room get numbers near each other.
fn along_z_curve(lines: &Lines, k: Key, deepest: u32) -> u128 {
    let mut out = 0u128;
    for a in 0..3 {
        let fine = k.at[a] as u128 * u128::from(lines.parts(a, deepest) / lines.parts(a, k.level));
        for bit in 0..40 {
            out |= (fine >> bit & 1) << (3 * bit + a as u32);
        }
    }
    out
}
