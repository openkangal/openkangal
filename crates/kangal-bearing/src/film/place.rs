// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the shaft stands in its film under a load, and how the film answers a
//! small motion there.
//!
//! Angles count from the load on in the way the shaft turns, except in a round
//! bush fed at its widest gap: that film turns with the shaft, so it is found
//! with the shaft moved along the first direction and turned afterwards.

use super::grid::{Film, Gap, Grid};
use super::{thick, warmer, Bush, Inlet, Outline};
use crate::error::positive;
use crate::plain::turned;
use crate::{Answer, BearingError, PlainState};
use std::f64::consts::{PI, TAU};

/// The shaft comes no nearer to the bush than this part of the gap.
const NEAREST: f64 = 0.01;
/// What may be left of the load.
const LEFT: f64 = 1e-6;
const STEPS: usize = 100;
/// Where a shaft half off the middle usually stands, from the load on, radians.
const USUAL: f64 = 0.85;
/// The small motions, as parts of the gap.
const SMALL: f64 = 1e-3;

pub(super) struct Loaded {
    bush: Bush,
    grid: Grid,
    held: Vec<Option<f64>>,
    load: f64,
    speed: f64,
    /// Of the shaft, mm.
    place: [f64; 2],
    /// The nodes that were full in the last film.
    full: Vec<bool>,
}

/// Does the film turn with the shaft?
fn turns_along(bush: &Bush) -> bool {
    bush.outline == Outline::Round && bush.inlet == Inlet::Widest
}

impl Loaded {
    pub fn find(
        bush: &Bush,
        nodes: [usize; 2],
        load: f64,
        speed: f64,
        near: Option<[f64; 2]>,
    ) -> Result<Loaded, BearingError> {
        positive(load, "the load of a plain bearing")?;
        positive(speed, "the speed of a plain bearing")?;
        let grid = bush.grid(nodes);
        let mut out = Loaded {
            bush: *bush,
            // The shaft moves along the first direction: opposite is most room.
            held: bush.held(&grid, grid.round / 2),
            grid,
            load,
            speed,
            place: near.unwrap_or_else(|| {
                let at = if turns_along(bush) { 0.0 } else { USUAL };
                [at.cos(), at.sin()].map(|v| 0.5 * bush.size.gap * v)
            }),
            full: Vec::new(),
        };
        match turns_along(bush) {
            true => out.along_one_way()?,
            false => out.in_the_plane()?,
        }
        Ok(out)
    }

    pub fn place(&self) -> [f64; 2] {
        self.place
    }

    fn angle(&self, i: usize) -> f64 {
        TAU * i as f64 / self.grid.round as f64
    }

    fn high(&self, [x, y]: [f64; 2]) -> Vec<f64> {
        let of = |i: usize| {
            let (sin, cos) = self.angle(i).sin_cos();
            self.bush.gap(self.angle(i)) - x * cos - y * sin
        };
        (0..self.grid.round).map(of).collect()
    }

    fn film(
        &mut self,
        place: [f64; 2],
        moves: [f64; 2],
    ) -> Result<(Vec<f64>, Vec<f64>, Film), BearingError> {
        let high = self.high(place);
        if !high.iter().all(|h| *h > 0.0) {
            return Err(BearingError::NoBalance);
        }
        let opens: Vec<f64> = (0..self.grid.round)
            .map(|i| {
                let (sin, cos) = self.angle(i).sin_cos();
                -moves[0] * cos - moves[1] * sin
            })
            .collect();
        let film = self.grid.film(
            &gap(&self.bush, self.speed, &high, &opens),
            &self.held,
            &mut self.full,
        )?;
        Ok((high, opens, film))
    }

    /// What the film pushes the shaft with, N.
    fn push(&mut self, place: [f64; 2], moves: [f64; 2]) -> Result<[f64; 2], BearingError> {
        let film = self.film(place, moves)?.2;
        let m = self.grid.half;
        let mut out = [0.0; 2];
        for i in 0..self.grid.round {
            let (sin, cos) = self.angle(i).sin_cos();
            for k in 0..m {
                let own = film.pressure[i * m + k] * self.grid.width(k) * self.grid.ds;
                out[0] -= own * cos;
                out[1] -= own * sin;
            }
        }
        Ok(out)
    }

    /// The film turns with the shaft: only how far it stands off is sought, and
    /// it carries the more the farther that is.
    fn along_one_way(&mut self) -> Result<(), BearingError> {
        let gap = self.bush.size.gap;
        let most = gap * (1.0 - NEAREST);
        // From -1 without a load to 1 under an endless one.
        let over = |s: &mut Loaded, e: f64| -> Result<f64, BearingError> {
            let [x, y] = s.push([e, 0.0], [0.0; 2])?;
            let carried = x.hypot(y);
            Ok((carried - s.load) / (carried + s.load))
        };
        let (mut low, mut high) = ((0.0, -1.0), (most, over(self, most)?));
        if high.1 < 0.0 {
            return Err(BearingError::NoBalance);
        }
        let mut e = self.place[0].clamp(0.05 * gap, 0.95 * gap);
        let mut last = 0.0;
        for _ in 0..STEPS {
            let v = over(self, e)?;
            if v.abs() < 0.5 * LEFT || high.0 - low.0 < 1e-12 * gap {
                self.place = [e, 0.0];
                return Ok(());
            }
            // Straight between the two ends; one that stays twice counts half.
            if v < 0.0 {
                low = (e, v);
                high.1 *= if last < 0.0 { 0.5 } else { 1.0 };
            } else {
                high = (e, v);
                low.1 *= if last > 0.0 { 0.5 } else { 1.0 };
            }
            last = v;
            e = low.0 + (high.0 - low.0) * (-low.1 / (high.1 - low.1));
        }
        Err(BearingError::NoBalance)
    }

    /// Newton's method in both directions, halved until less of the load is
    /// left.
    fn in_the_plane(&mut self) -> Result<(), BearingError> {
        let gap = self.bush.size.gap;
        let left = |push: [f64; 2], load: f64| [push[0] + load, push[1]];
        let size = |v: [f64; 2]| v[0].hypot(v[1]);
        let least = |s: &Loaded, p: [f64; 2]| s.high(p).into_iter().fold(f64::INFINITY, f64::min);
        let mut now = left(self.push(self.place, [0.0; 2])?, self.load);
        for _ in 0..STEPS {
            if size(now) < LEFT * self.load {
                return Ok(());
            }
            let small = 1e-4 * gap;
            let mut slope = [[0.0; 2]; 2];
            for j in 0..2 {
                let mut p = self.place;
                // Towards the middle there is always room.
                let way = if p[j] > 0.0 { -small } else { small };
                p[j] += way;
                let there = left(self.push(p, [0.0; 2])?, self.load);
                for i in 0..2 {
                    slope[i][j] = (there[i] - now[i]) / way;
                }
            }
            let step = across(slope, now).ok_or(BearingError::NoBalance)?;
            let room = least(self, self.place);
            let mut part = 1.0;
            let next = loop {
                let to = [0, 1].map(|i| self.place[i] - part * step[i]);
                // Never by more than two thirds of the film at once.
                let fits = least(self, to) > (0.33 * room).max(0.1 * NEAREST * gap);
                if fits {
                    // A place whose film does not settle is no better one.
                    let there = self.push(to, [0.0; 2]).map(|p| left(p, self.load));
                    let better = |v: &[f64; 2]| size(*v) < (1.0 - 0.1 * part) * size(now);
                    if let Some(there) = there.ok().filter(better) {
                        break Some((to, there));
                    }
                }
                part *= 0.5;
                if part < 1e-6 {
                    break None;
                }
            };
            let (to, there) = next.ok_or(BearingError::NoBalance)?;
            (self.place, now) = (to, there);
        }
        Err(BearingError::NoBalance)
    }

    /// The answer to small motions in the directions of the place, by moving the
    /// shaft both ways; the edge of the torn film moves along.
    fn answer(&mut self) -> Result<Answer, BearingError> {
        let room = self
            .high(self.place)
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        let way = SMALL * room.min(self.bush.size.gap);
        let quick = SMALL * self.bush.size.gap * self.speed;
        let mut out = Answer::default();
        for j in 0..2 {
            let mut moved = [[0.0; 2]; 2];
            let mut braked = [[0.0; 2]; 2];
            for (side, sign) in [1.0, -1.0].into_iter().enumerate() {
                let (mut p, mut v) = (self.place, [0.0; 2]);
                p[j] += sign * way;
                v[j] = sign * quick;
                moved[side] = self.push(p, [0.0; 2])?;
                braked[side] = self.push(self.place, v)?;
            }
            for i in 0..2 {
                out.stiffness[i][j] = -(moved[0][i] - moved[1][i]) / (2.0 * way);
                out.damping[i][j] = -(braked[0][i] - braked[1][i]) / (2.0 * quick);
            }
        }
        Ok(out)
    }

    /// All that is told of the film. `answers`: with stiffness and damping,
    /// which take most of the time.
    pub fn state(&mut self, answers: bool) -> Result<PlainState, BearingError> {
        let size = self.bush.size;
        let push = self.push(self.place, [0.0; 2])?;
        // From the load to the first direction of the grid.
        let turn = match turns_along(&self.bush) {
            true => push[1].atan2(-push[0]),
            false => 0.0,
        };
        let answer = match answers {
            true => {
                let own = self.answer()?;
                Answer {
                    stiffness: turned(own.stiffness, turn.cos(), turn.sin()),
                    damping: turned(own.damping, turn.cos(), turn.sin()),
                }
            }
            false => Answer::default(),
        };
        let (high, opens, film) = self.film(self.place, [0.0; 2])?;
        let gap = gap(&self.bush, self.speed, &high, &opens);
        let (n, m) = (self.grid.round, self.grid.half);
        let narrowest = (0..n).min_by(|a, b| high[*a].total_cmp(&high[*b]));
        let [x, y] = self.place;
        let (thinnest, at) = match self.bush.outline {
            Outline::Round => (size.gap - x.hypot(y), y.atan2(x)),
            Outline::Lobes { .. } => {
                let i = narrowest.unwrap_or(0);
                (high[i], self.angle(i))
            }
        };
        let radius = 0.5 * size.diameter;
        let mut moment = 0.0;
        for i in 0..n {
            for k in 0..m {
                let p = |i: usize| film.pressure[i % n * m + k];
                let rise = (p(i + 1) - p(i + n - 1)) / (2.0 * self.grid.ds);
                let dragged = gap.oil * gap.slides * film.filled[i * m + k] / high[i];
                let shear = dragged + 0.5 * high[i] * rise;
                // An end stands for half a box, as the middle does.
                moment += shear * self.grid.width(k) * self.grid.ds * radius;
            }
        }
        let flow = self.grid.runs_out(&gap, &film);
        let heat = moment * self.speed;
        let wrapped = |a: f64| (a + PI).rem_euclid(TAU) - PI;
        let mut around: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let a = wrapped(self.angle(i) + turn);
                [a, film.pressure[i * m + m - 1]]
            })
            .collect();
        around.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        Ok(PlainState {
            reach: x.hypot(y) / size.gap,
            behind: wrapped(at + turn),
            thinnest,
            answer,
            moment,
            heat: 1e-3 * heat,
            flow,
            warmer: warmer(heat, flow),
            pressure: film
                .pressure
                .iter()
                .copied()
                .fold(0.0, kangal_field::larger),
            around,
        })
    }

    /// The film where the shaft stands, for the tests: what runs out and what
    /// is fed in.
    #[cfg(test)]
    pub fn balance(&mut self) -> [f64; 2] {
        let (high, opens, film) = self.film(self.place, [0.0; 2]).unwrap();
        let gap = gap(&self.bush, self.speed, &high, &opens);
        [
            self.grid.runs_out(&gap, &film),
            self.grid.fed(&gap, &film, &self.held),
        ]
    }
}

fn gap<'a>(bush: &Bush, speed: f64, high: &'a [f64], opens: &'a [f64]) -> Gap<'a> {
    Gap {
        high,
        opens,
        oil: thick(bush.size.viscosity),
        slides: 0.5 * bush.size.diameter * speed,
    }
}

/// `m x = v`.
fn across(m: [[f64; 2]; 2], v: [f64; 2]) -> Option<[f64; 2]> {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let x = [
        (v[0] * m[1][1] - v[1] * m[0][1]) / det,
        (v[1] * m[0][0] - v[0] * m[1][0]) / det,
    ];
    (x[0].is_finite() && x[1].is_finite()).then_some(x)
}
