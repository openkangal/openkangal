// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cheapest way between boxes, whatever its shape: a search on the lines
//! along the sides of the boxes. It knows only the boxes about both ends at
//! first, and more of them when there is no way. The end is aimed at, so that
//! little beside the way is looked at.

use super::effort::Effort;
use super::search::BEND;
use super::shape::corners_only;
use super::Path;
use eframe::egui::{pos2, Pos2, Rect};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::ops::Range;

/// How far about both ends boxes are looked at, one after the other.
const AROUND: [f32; 3] = [300.0, 1500.0, f32::INFINITY];
/// More crossings of lines than this take too long; no canvas a person can
/// read comes near.
const MOST: usize = 1_000_000;
/// Costs are counted in whole parts of a unit.
const PARTS: f64 = 16.0;

/// The corners between `start`, left to the right, and `end`, reached from
/// the left, both included.
pub(super) fn corners(walls: &[Rect], start: Pos2, end: Pos2, effort: &mut Effort) -> Option<Path> {
    let ends = Rect::from_two_pos(start, end);
    AROUND.into_iter().find_map(|far| {
        if effort.ran_out() {
            return None;
        }
        let area = match far.is_finite() {
            true => ends.expand(far),
            false => walls.iter().fold(ends, |a, w| a.union(*w)).expand(1.0),
        };
        let near = walls.iter().filter(|w| w.intersects(area));
        Net::new(near.copied().collect(), area, start, end)?.search(effort)
    })
}

/// The lines, and which pieces of them are free.
struct Net {
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// Is the piece from a crossing to the next, right and down, blocked?
    blocked: [Vec<bool>; 2],
    start: usize,
    end: usize,
}

fn sorted(mut all: Vec<f32>, from: f32, to: f32) -> Vec<f32> {
    all.retain(|v| (from..=to).contains(v));
    all.sort_by(f32::total_cmp);
    all.dedup();
    all
}

impl Net {
    fn new(walls: Vec<Rect>, area: Rect, start: Pos2, end: Pos2) -> Option<Net> {
        let mut xs = vec![start.x, end.x];
        let mut ys = vec![start.y, end.y];
        for w in &walls {
            xs.extend([w.left(), w.right()]);
            ys.extend([w.top(), w.bottom()]);
        }
        let xs = sorted(xs, area.left(), area.right());
        let ys = sorted(ys, area.top(), area.bottom());
        let count = xs.len() * ys.len();
        if count > MOST {
            return None;
        }
        let at = |p: Pos2| {
            let i = xs.iter().position(|x| *x == p.x)?;
            Some(ys.iter().position(|y| *y == p.y)? * xs.len() + i)
        };
        let (start, end) = (at(start)?, at(end)?);
        let mut net = Net {
            blocked: [vec![false; count], vec![false; count]],
            start,
            end,
            xs,
            ys,
        };
        walls.iter().for_each(|w| net.block(w));
        Some(net)
    }

    /// Marks the pieces inside `wall`; those along its sides stay free.
    fn block(&mut self, wall: &Rect) {
        // From the first line inside to the one after the last, and the
        // pieces that reach inside.
        let lines = |all: &[f32], from: f32, to: f32| {
            all.partition_point(|v| *v <= from)..all.partition_point(|v| *v < to)
        };
        let pieces = |r: &Range<usize>| r.start.saturating_sub(1)..r.end;
        let across = lines(&self.xs, wall.left(), wall.right());
        let down = lines(&self.ys, wall.top(), wall.bottom());
        let wide = self.xs.len();
        for j in down.clone() {
            for i in pieces(&across) {
                self.blocked[0][j * wide + i] = true;
            }
        }
        for j in pieces(&down) {
            for i in across.clone() {
                self.blocked[1][j * wide + i] = true;
            }
        }
    }

    fn place(&self, at: usize) -> Pos2 {
        pos2(self.xs[at % self.xs.len()], self.ys[at / self.xs.len()])
    }

    /// The crossings next to `at` along axis `down`, those reachable.
    fn next(&self, at: usize, down: usize) -> impl Iterator<Item = usize> {
        let wide = self.xs.len();
        let (step, count, place) = match down {
            0 => (1, wide, at % wide),
            _ => (wide, self.ys.len(), at / wide),
        };
        let on = (place + 1 < count && !self.blocked[down][at]).then(|| at + step);
        let back = (place > 0 && !self.blocked[down][at - step]).then(|| at - step);
        on.into_iter().chain(back)
    }

    /// How far `a` lies from `b` along both axes. No way between them is
    /// shorter, and it adds up along one that runs straight.
    fn apart(&self, a: usize, b: usize) -> u64 {
        let on = |v: f32| (f64::from(v) * PARTS).round() as i64;
        let (a, b) = (self.place(a), self.place(b));
        let far = on(a.x).abs_diff(on(b.x));
        far.saturating_add(on(a.y).abs_diff(on(b.y)))
    }

    /// From the start, going right, to the end, going right. `None` too when
    /// the effort ran out.
    fn search(&self, effort: &mut Effort) -> Option<Path> {
        // A state is a crossing and the axis one goes along.
        let count = 2 * self.xs.len() * self.ys.len();
        // What one costs, and one more; 0: not reached. Memory of zeros costs
        // nothing until it is used, and little of it is.
        let mut best = vec![0u64; count];
        let mut before = vec![0usize; count];
        let begin = 2 * self.start;
        let whole = |cost: u64, state: usize| cost.saturating_add(self.apart(state / 2, self.end));
        let mut open = BinaryHeap::from([Reverse((whole(1, begin), begin))]);
        (best[begin], before[begin]) = (1, begin);
        while let Some(Reverse((guess, state))) = open.pop() {
            if state == 2 * self.end {
                return Some(self.back_from(state, &before));
            }
            let cost = best[state];
            if guess > whole(cost, state) {
                continue;
            }
            if !effort.step() {
                return None;
            }
            let (at, down) = (state / 2, state % 2);
            let way = |to: usize| (2 * to + down, self.apart(at, to));
            let turn = (state ^ 1, (f64::from(BEND) * PARTS) as u64);
            for (to, more) in self.next(at, down).map(way).chain([turn]) {
                let cost = cost.saturating_add(more);
                if best[to] == 0 || cost < best[to] {
                    best[to] = cost;
                    before[to] = state;
                    open.push(Reverse((whole(cost, to), to)));
                }
            }
        }
        None
    }

    fn back_from(&self, last: usize, before: &[usize]) -> Path {
        // The first one came from nowhere else.
        let on = |state: &usize| Some(before[*state]).filter(|b| b != state);
        let states = std::iter::successors(Some(last), on);
        let mut path: Path = states.map(|s| self.place(s / 2)).collect();
        path.reverse();
        corners_only(path)
    }
}
