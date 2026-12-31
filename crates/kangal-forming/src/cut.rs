// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutting a formed sheet along a closed line, which falls onto it along the way
//! of the punch (docs/design/sheet-forming.md, "Cuts"): places near the line move
//! onto it, triangles it still runs through are cut in two or three, and what is
//! left keeps its strain and its memory.

use crate::sheet::{patches, Cell, Sheet};
use crate::FormingError;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// A closed line over the plane of the blank.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cut {
    pub line: Vec<[f64; 2]>,
    /// What lies inside stays; else it is a hole.
    pub inside_stays: bool,
}

/// A node as a place between two of the nodes before: the share of the second.
pub(crate) type Between = (u32, u32, f64);

/// A place nearer to the line than this part of a side moves onto it.
const NEAR: f64 = 0.25;
/// A triangle keeps this part of its area when one of its corners moves.
const KEEPS: f64 = 0.2;
/// The line only touches a triangle whose sides it crosses this near to a corner,
/// as a part of the side.
const TOUCHES: f64 = 1e-3;
/// A wall steeper than this against the way of the cut: the line runs along it.
const STEEP: f64 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    On,
    In,
    Out,
}

impl Cut {
    pub(crate) fn check(&self) -> Result<(), FormingError> {
        let finite = self.line.iter().flatten().all(|v| v.is_finite());
        match self.line.len() >= 3 && finite {
            true => Ok(()),
            false => Err(FormingError::input(
                "a line that cuts is closed and has three points at least",
            )),
        }
    }

    fn has(&self, p: DVec3) -> bool {
        let next = self.line.iter().skip(1).chain(self.line.first());
        let mut inside = false;
        for (a, b) in self.line.iter().zip(next) {
            if (a[1] > p.y) != (b[1] > p.y) {
                let at = a[0] + (b[0] - a[0]) * (p.y - a[1]) / (b[1] - a[1]);
                inside ^= p.x < at;
            }
        }
        inside
    }

    /// The share of `b` where the line crosses between two places on its two sides.
    fn crosses(&self, a: DVec3, b: DVec3) -> f64 {
        let first = self.has(a);
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let t = 0.5 * (lo + hi);
            match self.has(a.lerp(b, t)) == first {
                true => lo = t,
                false => hi = t,
            }
        }
        0.5 * (lo + hi)
    }
}

fn sides([a, b, c]: [u32; 3]) -> [[u32; 2]; 3] {
    [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)])
}

fn flat_area(flat: &[[f64; 2]], t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|n| flat[n as usize]);
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]))
}

fn corners(c: &Cell) -> [u32; 3] {
    let n = c.patch.nodes;
    [n[0], n[1], n[2]]
}

fn on_a_wall() -> FormingError {
    FormingError::input(
        "a line that cuts runs along a wall that stands the way of the punch, or over a fold: \
         move it onto the flat, or cut above a depth",
    )
}

impl Sheet<'_> {
    /// Does a triangle stand the way of the punch, or upside down?
    fn stands(&self, t: [u32; 3], along: f64) -> bool {
        let [a, b, c] = t.map(|n| self.at[n as usize]);
        along * (b - a).cross(c - a).normalize_or_zero().z < STEEP
    }

    /// Does the line cross a triangle and not only touch it at a corner or a side?
    fn runs_through(&self, cut: &Cut, t: [u32; 3]) -> bool {
        sides(t).into_iter().any(|side| {
            let [a, b] = side.map(|n| self.at[n as usize]);
            let share = || cut.crosses(a, b);
            cut.has(a) != cut.has(b) && (TOUCHES..1.0 - TOUCHES).contains(&share())
        })
    }

    fn between(&self, (a, b, t): Between) -> ([f64; 2], DVec3, Vec<u8>) {
        let [a, b] = [a, b].map(|n| n as usize);
        let [p, q] = [self.flat[a], self.flat[b]];
        let flat = [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
        let both = self.on[a].iter().filter(|k| self.on[b].contains(k));
        (
            flat,
            self.at[a].lerp(self.at[b], t),
            both.copied().collect(),
        )
    }

    /// Cuts. `along`: the way of the punch over z; `kept`: how many shapes were kept
    /// before. What each node is of the nodes before comes back.
    pub fn cut(
        &mut self,
        cut: &Cut,
        along: f64,
        kept: usize,
    ) -> Result<Vec<Between>, FormingError> {
        let states: Option<Vec<_>> = (self.cells.iter())
            .map(|c| (c.patch).state(&Sheet::around(&c.patch, &self.at, &self.mirrors)))
            .collect();
        let crushed = || FormingError::input("the sheet is crushed where it is cut");
        let states = states.ok_or_else(crushed)?;
        // Before anything moves: along a wall a place is moved onto the line by
        // hardly anything, and then nothing would tell where it was cut.
        let falls = |c: &Cell| {
            let t = corners(c);
            self.stands(t, along) && self.runs_through(cut, t)
        };
        if self.cells.iter().any(falls) {
            return Err(on_a_wall());
        }
        let mut is: Vec<Side> = (self.at.iter())
            .map(|p| if cut.has(*p) { Side::In } else { Side::Out })
            .collect();
        let mut made: Vec<Between> = (0..self.at.len() as u32).map(|n| (n, n, 0.0)).collect();
        self.moved_onto(cut, &mut is, &mut made);
        let children = self.parted(cut, &mut is, &mut made, along)?;

        // The side that stays, and of that the largest piece.
        let wanted = if cut.inside_stays {
            Side::In
        } else {
            Side::Out
        };
        let stays: Vec<bool> = children.iter().map(|c| c.2 == wanted).collect();
        let piece = self.largest_piece(&children, &stays);
        let mut live: Vec<([u32; 3], usize)> = Vec::new();
        for ((t, parent, _), stays) in children.into_iter().zip(piece) {
            match stays {
                true => live.push((t, parent)),
                false => self.gone.push((t, kept)),
            }
        }
        if live.is_empty() {
            return Err(FormingError::input(
                "nothing is left after a cut: the line does not run through the sheet, or the \
                 wrong side of it stays",
            ));
        }
        let triangles: Vec<[u32; 3]> = live.iter().map(|l| l.0).collect();
        let patches = patches(&self.flat, &triangles, &self.mirrors, &self.on)?;
        let mut cells = Vec::with_capacity(live.len());
        for (mut patch, (_, parent)) in patches.into_iter().zip(&live) {
            let around = Sheet::around(&patch, &self.at, &self.mirrors);
            patch.take(&states[*parent], &around).ok_or_else(crushed)?;
            let old = &self.cells[*parent];
            cells.push(Cell {
                patch,
                memory: old.memory.clone(),
                thinned: old.thinned,
                forces: None,
            });
        }
        self.cells = cells;
        Ok(made)
    }

    /// Moves places near the line onto it, along a side of a triangle; those of the
    /// rim along the rim.
    fn moved_onto(&mut self, cut: &Cut, is: &mut [Side], made: &mut [Between]) {
        let mut beside: BTreeMap<[u32; 2], usize> = BTreeMap::new();
        let mut around: BTreeMap<u32, Vec<[u32; 3]>> = BTreeMap::new();
        for c in &self.cells {
            let t = corners(c);
            sides(t)
                .into_iter()
                .for_each(|s| *beside.entry(s).or_default() += 1);
            t.iter().for_each(|n| around.entry(*n).or_default().push(t));
        }
        let rim: BTreeSet<u32> = (beside.iter())
            .filter(|(_, count)| **count == 1)
            .flat_map(|(s, _)| *s)
            .collect();
        // The nearest crossing of each place.
        let mut best: BTreeMap<u32, (f64, u32, f64)> = BTreeMap::new();
        for (side, count) in &beside {
            let [a, b] = *side;
            if is[a as usize] == is[b as usize] {
                continue;
            }
            let [p, q] = [a, b].map(|n| self.at[n as usize]);
            let t = cut.crosses(p, q);
            for (n, other, t) in [(a, b, t), (b, a, 1.0 - t)] {
                let may = !rim.contains(&n) || *count == 1;
                let far = t * p.distance(q);
                if may && t < NEAR && best.get(&n).is_none_or(|o| far < o.0) {
                    best.insert(n, (far, other, t));
                }
            }
        }
        for (n, (_, other, t)) in best {
            // One end of a side alone moves.
            if is[other as usize] == Side::On {
                continue;
            }
            let (flat, at, on) = self.between((n, other, t));
            let old = std::mem::replace(&mut self.flat[n as usize], flat);
            let sound = around[&n].iter().all(|t| {
                let now = flat_area(&self.flat, *t);
                self.flat[n as usize] = old;
                let before = flat_area(&self.flat, *t);
                self.flat[n as usize] = flat;
                now > KEEPS * before
            });
            if !sound {
                self.flat[n as usize] = old;
                continue;
            }
            self.at[n as usize] = at;
            self.on[n as usize] = on;
            made[n as usize] = (n, other, t);
            is[n as usize] = Side::On;
        }
    }

    /// All triangles, cut where the line runs through them: with the number of the
    /// one each comes from, and its side.
    fn parted(
        &mut self,
        cut: &Cut,
        is: &mut Vec<Side>,
        made: &mut Vec<Between>,
        along: f64,
    ) -> Result<Vec<([u32; 3], usize, Side)>, FormingError> {
        let mut between: BTreeMap<[u32; 2], u32> = BTreeMap::new();
        let mut out = Vec::with_capacity(self.cells.len());
        for parent in 0..self.cells.len() {
            let t = corners(&self.cells[parent]);
            let own = t.map(|n| is[n as usize]);
            if !(own.contains(&Side::In) && own.contains(&Side::Out)) {
                let side = own.into_iter().find(|s| *s != Side::On);
                let side = side.unwrap_or_else(|| {
                    let middle = t.iter().map(|n| self.at[*n as usize]).sum::<DVec3>() / 3.0;
                    if cut.has(middle) {
                        Side::In
                    } else {
                        Side::Out
                    }
                });
                out.push((t, parent, side));
                continue;
            }
            if self.stands(t, along) {
                return Err(on_a_wall());
            }
            // The new place on the side from corner i to corner j.
            let mut on_side = |sheet: &mut Self, i: usize, j: usize| {
                let (a, b) = (t[i].min(t[j]), t[i].max(t[j]));
                if let Some(n) = between.get(&[a, b]) {
                    return *n;
                }
                let share = cut.crosses(sheet.at[a as usize], sheet.at[b as usize]);
                let share = share.clamp(0.02, 0.98);
                let (flat, at, on) = sheet.between((a, b, share));
                let n = sheet.at.len() as u32;
                sheet.flat.push(flat);
                sheet.at.push(at);
                sheet.on.push(on);
                is.push(Side::On);
                // Places that moved onto the line are none of its ends.
                made.push((a, b, share));
                between.insert([a, b], n);
                n
            };
            if let Some(k) = own.iter().position(|s| *s == Side::On) {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                let n = on_side(self, i, j);
                out.push(([t[k], t[i], n], parent, own[i]));
                out.push(([t[k], n, t[j]], parent, own[j]));
                continue;
            }
            // One corner alone on its side.
            let alone = (0..3).find(|k| own[*k] != own[(k + 1) % 3] && own[*k] != own[(k + 2) % 3]);
            let k = alone.unwrap_or(0);
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            let (n, m) = (on_side(self, k, i), on_side(self, k, j));
            out.push(([t[k], n, m], parent, own[k]));
            out.push(([n, t[i], t[j]], parent, own[i]));
            out.push(([n, t[j], m], parent, own[i]));
        }
        Ok(out)
    }

    /// Of the triangles that may stay those of the largest piece that hangs together.
    fn largest_piece(&self, all: &[([u32; 3], usize, Side)], stays: &[bool]) -> Vec<bool> {
        let mut beside: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
        for (n, (t, ..)) in all.iter().enumerate().filter(|(n, _)| stays[*n]) {
            sides(*t)
                .into_iter()
                .for_each(|s| beside.entry(s).or_default().push(n));
        }
        let mut piece = vec![usize::MAX; all.len()];
        let mut best = (0.0, usize::MAX);
        for first in 0..all.len() {
            if !stays[first] || piece[first] != usize::MAX {
                continue;
            }
            let (mut open, mut area) = (vec![first], 0.0);
            piece[first] = first;
            while let Some(n) = open.pop() {
                area += flat_area(&self.flat, all[n].0);
                for s in sides(all[n].0) {
                    for m in &beside[&s] {
                        if piece[*m] == usize::MAX {
                            piece[*m] = first;
                            open.push(*m);
                        }
                    }
                }
            }
            if area > best.0 {
                best = (area, first);
            }
        }
        (0..all.len())
            .map(|n| stays[n] && piece[n] == best.1)
            .collect()
    }
}

#[cfg(test)]
#[path = "cut_tests.rs"]
mod tests;
