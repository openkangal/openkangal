// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a wall is opened: a way through the passage beside the first blade
//! that meets no foot (docs/design/bladed-wheel.md).

use super::patches::Patches;
use crate::blade::Camber;
use std::f64::consts::{PI, TAU};

/// Levels of the wall at which the feet are looked at.
const LEVELS: usize = 200;
/// The usual way is taken when it keeps this part of half the gap clear.
const ENOUGH: f64 = 0.25;

/// A way beside the first blade as an angle from its camber: `front` parts of
/// half a pitch, and where a splitter stands there, less behind its nose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Midway {
    half: f64,
    front: f64,
    change: Option<Change>,
}

/// The way moves over to `to` around `at` along the full blade.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Change {
    at: f64,
    over: f64,
    to: f64,
}

/// The side of the first blade the way runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Beside {
    /// Towards the next blade.
    Next,
    Last,
}

/// The free angle beside the blade at the place `m` along it; an end without
/// a foot there is `None`.
struct Free {
    m: f64,
    near: Option<f64>,
    far: Option<f64>,
}

impl Midway {
    /// Half a pitch, and half of that beside a splitter that starts at
    /// `start` along the full blade.
    fn usual(count: usize, start: Option<f64>) -> Midway {
        Midway {
            half: PI / count as f64,
            front: 1.0,
            change: start.map(|s| Change {
                at: 0.5 * s,
                over: 0.13 * s,
                to: 0.5,
            }),
        }
    }

    /// The way that keeps clear of the feet of the blades `laid`, one of every
    /// row, on the `walls` (0 the hub, 1 the outer one).
    pub fn clear(
        laid: &[Patches],
        cambers: &[&Camber],
        count: usize,
        walls: &[usize],
        beside: Beside,
    ) -> Midway {
        let start = cambers.get(1).map(|c| c.start());
        let usual = Midway::usual(count, start);
        let free: Vec<Free> = (walls.iter())
            .flat_map(|&w| free_beside(laid, cambers[0], count, w, beside))
            .collect();
        if usual.room(&free) >= ENOUGH {
            return usual;
        }
        // Of the ways with room enough the gentlest: a steep one is a face that
        // takes very many points. Without such a way the one with most room.
        let best = |a: (f64, Midway), b: (f64, Midway)| {
            let (a_does, b_does) = (a.0 >= ENOUGH, b.0 >= ENOUGH);
            let gentler = b.1.steepness() < a.1.steepness();
            let alike = b.1.steepness() == a.1.steepness();
            let better = match (a_does, b_does) {
                (true, true) => gentler || alike && b.0 > a.0,
                (true, false) => false,
                (false, true) => true,
                (false, false) => b.0 > a.0,
            };
            if better {
                b
            } else {
                a
            }
        };
        let others = usual.others(start).into_iter();
        let scored = others.map(|w| (w.room(&free), w));
        scored.fold((usual.room(&free), usual), best).1
    }

    /// How fast the way moves over, in parts of half a pitch.
    fn steepness(self) -> f64 {
        self.change
            .map_or(0.0, |c| (c.to - self.front).abs() / c.over)
    }

    /// Ways nearer to one side, and that move over later.
    fn others(self, start: Option<f64>) -> Vec<Midway> {
        let mut out = Vec::new();
        for front in [0.8, 0.9, 1.0, 1.1, 1.2] {
            let Some(s) = start else {
                out.push(Midway { front, ..self });
                continue;
            };
            for to in [0.4, 0.45, 0.5, 0.55, 0.6] {
                for at in [0.5, 0.6, 0.7, 0.8] {
                    let change = Some(Change {
                        at: at * s,
                        // Over before the splitter starts.
                        over: 0.26 * (1.0 - at) * s,
                        to,
                    });
                    out.push(Midway {
                        front,
                        change,
                        ..self
                    });
                }
            }
        }
        out
    }

    /// The angle at `m` along the full blade.
    pub fn at(self, m: f64) -> f64 {
        let part = match self.change {
            Some(c) => {
                let way = ((m - c.at) / c.over).tanh();
                0.5 * (self.front + c.to) + 0.5 * (c.to - self.front) * way
            }
            None => self.front,
        };
        self.half * part
    }

    /// The least distance from a foot as a part of half the gap there: 1 in
    /// the middle everywhere, below 0 where the way runs through a foot.
    fn room(self, free: &[Free]) -> f64 {
        let of = |f: &Free| {
            let at = self.at(f.m);
            let half = match (f.near, f.far) {
                (Some(a), Some(b)) => 0.5 * (b - a),
                _ => self.half,
            };
            let near = f.near.map_or(f64::INFINITY, |a| at - a);
            near.min(f.far.map_or(f64::INFINITY, |b| b - at)) / half
        };
        free.iter().map(of).fold(f64::INFINITY, f64::min)
    }
}

/// The free angles from the camber of the first blade on, on one wall.
fn free_beside(
    laid: &[Patches],
    camber: &Camber,
    count: usize,
    wall: usize,
    beside: Beside,
) -> Vec<Free> {
    let feet: Vec<_> = laid.iter().map(|p| p.outline(wall == 1)).collect();
    let rows = feet.len();
    let ranges = feet.iter().map(|f| f.range());
    let [lo, hi] = ranges.fold([f64::INFINITY, f64::NEG_INFINITY], |a, b| {
        [a[0].min(b[0]), a[1].max(b[1])]
    });
    let sign = match beside {
        Beside::Next => 1.0,
        Beside::Last => -1.0,
    };
    // How far from the camber on this side the edge of a foot lies that is
    // turned towards the first blade, or away from it.
    let edge = |[a, b]: [f64; 2], angle: f64, on: f64, towards: bool| {
        let own = if towards == (sign > 0.0) { a } else { b };
        let off = sign * (own - angle) + on;
        (off + PI).rem_euclid(TAU) - PI
    };
    (1..LEVELS)
        .map(|k| {
            let t = lo + (hi - lo) * k as f64 / LEVELS as f64;
            let [m, angle] = camber.on_wall(wall as f64, t);
            let near = feet[0].span(t).map(|s| edge(s, angle, 0.0, false));
            // The first row comes again after a pitch, the others before it.
            let others = (0..rows).filter_map(|r| {
                let parts = match (r, beside) {
                    (0, _) => rows,
                    (r, Beside::Next) => r,
                    (r, Beside::Last) => rows - r,
                };
                let on = TAU * parts as f64 / (rows * count) as f64;
                feet[r].span(t).map(|s| edge(s, angle, on, true))
            });
            Free {
                m,
                near,
                far: others.reduce(f64::min),
            }
        })
        .collect()
}
