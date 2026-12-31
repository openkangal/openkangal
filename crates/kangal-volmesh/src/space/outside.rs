// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points on the outside of the room: along the lines where its sides
//! meet, then on the sides, as dense as the size there asks for.

use super::grid::{along, spread};
use super::near::Jitter;
use super::room::{Line, OuterSide, Room};
use super::samples::{Piece, Sample, Sampled};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Points on a side keep this part of the size from the lines around it.
const CLEAR: f64 = 0.45;
const SHIFT: f64 = 0.03;
/// Steps in which a line is searched for places where it leaves the room.
const STEPS: usize = 256;

/// The number of the line in which two sides meet, and back.
fn line_number(a: OuterSide, b: OuterSide) -> u32 {
    8 * a.number() + b.number()
}

pub(super) fn sides_of_line(line: u32) -> [OuterSide; 2] {
    [line / 8, line % 8].map(|n| OuterSide::ALL[n as usize])
}

/// Points of the room, which has the number `owner`.
pub(super) fn of_room(room: &Room, size: &dyn Fn(DVec3) -> f64, owner: u32) -> Sampled {
    let mut out = Builder {
        room,
        size,
        owner,
        jitter: Jitter::new(),
        all: Sampled::default(),
    };
    let sides: Vec<OuterSide> = room.sides().collect();
    for (i, a) in sides.iter().enumerate() {
        for b in &sides[i + 1..] {
            for (line, closed) in room.lines(*a, *b) {
                out.line([*a, *b], line, closed);
            }
        }
    }
    for s in sides {
        out.side(s);
    }
    out.all
}

struct Builder<'a> {
    room: &'a Room,
    size: &'a dyn Fn(DVec3) -> f64,
    owner: u32,
    jitter: Jitter,
    all: Sampled,
}

impl Builder<'_> {
    fn add(&mut self, at: DVec3, rank: u8) -> u32 {
        // Lines end in the same corners.
        if rank == 0 {
            let same = 1e-7 * self.room.radius;
            let there = |p: &Sample| p.rank == 0 && p.at.distance(at) < same;
            if let Some(i) = self.all.points.iter().position(there) {
                return i as u32;
            }
        }
        let on = self.room.sides_at(at);
        self.all.points.push(Sample {
            at,
            rank,
            owner: self.owner,
            faces: on.iter().map(|s| (self.owner, s.number())).collect(),
        });
        self.all.points.len() as u32 - 1
    }

    /// The parts of `line` that bound the room.
    fn line(&mut self, sides: [OuterSide; 2], line: Line, closed: bool) {
        let inside = |t: f64| self.room.holds(line.at(t), &sides);
        let at = |i: usize| i as f64 / STEPS as f64;
        // Between the steps, so that ends in a corner are found.
        let state: Vec<bool> = (0..STEPS)
            .map(|i| inside(at(i) + 0.5 / STEPS as f64))
            .collect();
        if state.iter().all(|s| *s) {
            self.piece(sides, line, [0.0, 1.0], closed);
            return;
        }
        let end = |mut lo: f64, mut hi: f64| {
            let low = inside(lo);
            for _ in 0..50 {
                let m = 0.5 * (lo + hi);
                if inside(m) == low {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            0.5 * (lo + hi)
        };
        let middle = |i: usize| (i as f64 + 0.5) / STEPS as f64;
        let mut pieces = Vec::new();
        for i in 0..STEPS {
            let before = if i > 0 {
                state[i - 1]
            } else {
                closed && state[STEPS - 1]
            };
            if !state[i] || before {
                continue;
            }
            let from = match i {
                0 if !closed => 0.0,
                0 => end(middle(0) - 1.0 / STEPS as f64, middle(0)),
                _ => end(middle(i - 1), middle(i)),
            };
            let run = (1..=STEPS).take_while(|n| {
                let j = i + n;
                (closed || j < STEPS) && state[j % STEPS]
            });
            let last = i + run.count();
            let to = match last + 1 {
                n if n >= STEPS && !closed => 1.0,
                _ => end(middle(last), middle(last + 1)),
            };
            pieces.push([from, to]);
        }
        for p in pieces {
            self.piece(sides, line, p, false);
        }
    }

    fn piece(&mut self, sides: [OuterSide; 2], line: Line, [from, to]: [f64; 2], closed: bool) {
        let place = |t: f64| line.at(from + (to - from) * t);
        let mut t = along(line.length() * (to - from), &place, self.size);
        if closed && t.len() < 7 {
            t = (0..=6).map(|i| f64::from(i) / 6.0).collect();
        }
        let gap = 1.0 / t.len() as f64;
        let n = t.len() - 1;
        let mut ids: Vec<u32> = Vec::with_capacity(n + 1);
        for (i, t) in t.iter().enumerate() {
            if closed && i == n {
                ids.push(ids[0]);
                continue;
            }
            let end = !closed && (i == 0 || i == n);
            let shift = if end {
                0.0
            } else {
                SHIFT * gap * self.jitter.next().x
            };
            let p = self.room.onto(&sides, place(t + shift));
            ids.push(self.add(p, u8::from(!end)));
        }
        let (owner, edge) = (self.owner, line_number(sides[0], sides[1]));
        self.all.pieces.extend(ids.windows(2).map(|w| Piece {
            ends: [w[0], w[1]],
            owner,
            edge,
        }));
    }

    fn side(&mut self, side: OuterSide) {
        let places = match side {
            OuterSide::Wall(w) => self.flat(usize::from(w / 2), self.room.walls[usize::from(w)]),
            OuterSide::Round => self.round(),
        };
        for p in places {
            let h = (self.size)(p);
            let clear = self
                .room
                .sides()
                .filter(|s| *s != side)
                .all(|s| self.room.beyond(s, p) < -CLEAR * h);
            if clear {
                let shifted = p + self.jitter.next() * (SHIFT * h);
                let q = self.room.onto(&[side], shifted);
                self.add(q, 2);
            }
        }
    }

    fn flat(&self, across: usize, at: Option<f64>) -> Vec<DVec3> {
        let [mut lo, mut hi] = self.room.bounds();
        lo[across] = at.unwrap_or(lo[across]);
        hi[across] = lo[across];
        spread(lo, hi, &[(across + 1) % 3, (across + 2) % 3], self.size)
    }

    fn round(&self) -> Vec<DVec3> {
        let (c, r) = (self.room.centre, self.room.radius);
        let free: Vec<usize> = (0..3).filter(|k| self.room.is_free(*k)).collect();
        match free[..] {
            [_, _, _] => {
                let ball = |n: usize| {
                    (0..n).map(move |i| {
                        // Points along a spiral, as far apart as they can be.
                        let z = 1.0 - (2 * i + 1) as f64 / n as f64;
                        let turn = PI * (1.0 + 5f64.sqrt()) * i as f64;
                        let s = (1.0 - z * z).sqrt();
                        c + DVec3::new(s * turn.cos(), s * turn.sin(), z) * r
                    })
                };
                let h = ball(100).map(self.size).fold(r, f64::min);
                let n = 4.0 * PI * r * r / (h * h * 0.75f64.sqrt());
                ball(n.ceil().max(20.0) as usize).collect()
            }
            [u, v] => {
                let m = 3 - u - v;
                let [lo, hi] = self.room.bounds();
                let at = |angle: f64, z: f64| {
                    let mut p = c;
                    p[u] += r * angle.cos();
                    p[v] += r * angle.sin();
                    p[m] = lo[m] + (hi[m] - lo[m]) * z;
                    p
                };
                let probe =
                    (0..100).map(|i| at(f64::from(i % 20) * PI / 10.0, f64::from(i / 20) / 4.0));
                let h = probe.map(self.size).fold(r, f64::min);
                let around = (TAU * r / h).ceil().max(6.0) as usize;
                let rows = ((hi[m] - lo[m]) / (0.87 * h)).ceil().max(1.0) as usize;
                (0..rows)
                    .flat_map(|j| (0..around).map(move |i| (i, j)))
                    .map(|(i, j)| {
                        let turned = i as f64 + 0.5 * (j % 2) as f64;
                        at(TAU * turned / around as f64, (j as f64 + 0.5) / rows as f64)
                    })
                    .collect()
            }
            [f] => [c[f] - r, c[f] + r]
                .into_iter()
                .flat_map(|at| self.flat(f, Some(at)))
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_ball_has_its_rim_and_its_corners() {
        let room = Room {
            centre: DVec3::ZERO,
            radius: 10.0,
            walls: [Some(0.0), None, Some(0.0), None, None, None],
        };
        let all = of_room(&room, &|_| 2.0, 3);
        let corners: Vec<_> = all.points.iter().filter(|p| p.rank == 0).collect();
        // The ends of the line between the two walls.
        assert_eq!(corners.len(), 2);
        for p in &all.points {
            assert_eq!(room.signed(p.at), 0.0, "{:?}", p.at);
            assert_eq!(p.faces.len(), 3 - usize::from(p.rank), "{:?}", p);
        }
        // A straight line and two half circles.
        let length: f64 = (all.pieces.iter())
            .map(|p| {
                let [a, b] = p.ends.map(|v| all.points[v as usize].at);
                a.distance(b)
            })
            .sum();
        assert!((length - (20.0 + 20.0 * PI)).abs() < 0.5, "{length}");
    }

    #[test]
    fn a_column_has_two_closed_rims() {
        let room = Room {
            centre: DVec3::ZERO,
            radius: 5.0,
            walls: [None, None, None, None, Some(0.0), Some(4.0)],
        };
        let all = of_room(&room, &|_| 1.0, 1);
        assert!(all.points.iter().all(|p| p.rank > 0));
        let mut ends = vec![0; all.points.len()];
        for p in &all.pieces {
            p.ends.iter().for_each(|v| ends[*v as usize] += 1);
        }
        let on_rim = all.points.iter().zip(&ends).filter(|(p, _)| p.rank == 1);
        assert!(on_rim.clone().all(|(_, n)| *n == 2));
        assert!(on_rim.count() > 50);
    }
}
