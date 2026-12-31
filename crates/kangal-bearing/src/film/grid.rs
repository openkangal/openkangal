// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oil between a shaft and its bush on a grid round and along the width
//! (docs/design/bearings.md, "The whole film"). What flows into the box round a
//! node flows out of it again, also where the film is torn: there the share of
//! the gap that is filled is the unknown in place of the pressure (Woods and
//! Brewe 1988, one unknown for each node).

use super::ring::{self, Row};
use crate::BearingError;
use std::collections::HashSet;

/// Nodes round the bush and from an end to the middle of its width: both halves
/// are alike. The first along the width lies on the end, the last in the middle.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grid {
    pub round: usize,
    pub half: usize,
    /// Between nodes round and along, mm.
    pub ds: f64,
    pub dz: f64,
}

/// What the oil runs in.
#[derive(Clone, Copy)]
pub(super) struct Gap<'a> {
    /// The film at every node round, mm.
    pub high: &'a [f64],
    /// How fast it opens, mm/s.
    pub opens: &'a [f64],
    /// MPa·s.
    pub oil: f64,
    /// The speed of the skins together, mm/s, not below 0.
    pub slides: f64,
}

/// The film: pressure over that of the room, MPa, and the share that is
/// filled, node by node along the width, then round.
#[derive(Clone, Debug)]
pub(super) struct Film {
    pub pressure: Vec<f64>,
    pub filled: Vec<f64>,
}

/// Rounds in which nodes tear and fill, and from which on only the half of them
/// that wants it most does.
const ROUNDS: usize = 80;
const ALL_AT_ONCE: usize = 15;

/// The coefficients of a row of nodes across the width.
struct Flows {
    /// Conductance of the edge to the next node round and from the one before.
    next: f64,
    before: f64,
    /// Along the width.
    along: f64,
    /// What the skins carry over these two edges in a full gap.
    out: f64,
    into: f64,
    /// What the opening gap takes up.
    takes: f64,
}

impl Grid {
    /// The weight of a node along the width: that in the middle has half a box
    /// on this side.
    fn weight(&self, k: usize) -> f64 {
        match k + 1 == self.half {
            true => 0.5,
            false => 1.0,
        }
    }

    fn flows(&self, gap: &Gap, i: usize) -> Flows {
        let n = self.round;
        let at = |j: usize| gap.high[j % n];
        let round = |j: usize| {
            let cubes = 0.5 * (at(j).powi(3) + at(j + 1).powi(3));
            cubes / (12.0 * gap.oil) * self.dz / self.ds
        };
        let carried = |j: usize| 0.25 * gap.slides * (at(j) + at(j + 1)) * self.dz;
        Flows {
            next: round(i),
            before: round(i + n - 1),
            along: at(i).powi(3) / (12.0 * gap.oil) * self.ds / self.dz,
            out: carried(i),
            into: carried(i + n - 1),
            takes: gap.opens[i] * self.ds * self.dz,
        }
    }

    /// The equations with these nodes full of oil and the others torn.
    /// `held`: nodes with a given pressure. `turns`: the pressure drives oil
    /// round as well, which the short theory leaves out.
    fn rows(&self, gap: &Gap, held: &[Option<f64>], full: &[bool], turns: bool) -> Vec<Row> {
        let (n, m) = (self.round, self.half);
        let of = |i: usize| {
            let mut f = self.flows(gap, i);
            if !turns {
                (f.next, f.before) = (0.0, 0.0);
            }
            let (behind, before) = ((i + 1) % n, (i + n - 1) % n);
            let mut row = Row {
                low: vec![0.0; m],
                mid: vec![0.0; m * m],
                up: vec![0.0; m],
                right: vec![0.0; m],
            };
            for k in 0..m {
                let at = i * m + k;
                if let Some(p) = held[at] {
                    row.mid[k * m + k] = 1.0;
                    row.right[k] = p;
                    continue;
                }
                let w = self.weight(k);
                // By its pressure, and by its share, which is 1 where it is full.
                let mut add = |to: &mut f64, node: usize, by_pressure: f64, by_share: f64| {
                    if full[node] {
                        *to += by_pressure;
                        row.right[k] -= by_share;
                    } else {
                        *to += by_share;
                    }
                };
                let sides = f64::from(u8::from(k > 0)) + f64::from(u8::from(k + 1 < m));
                let own = (f.next + f.before) * w + f.along * sides;
                add(&mut row.mid[k * m + k], at, own, (f.out + f.takes) * w);
                add(&mut row.up[k], behind * m + k, -f.next * w, 0.0);
                add(&mut row.low[k], before * m + k, -f.before * w, -f.into * w);
                if k > 0 {
                    add(&mut row.mid[k * m + k - 1], at - 1, -f.along, 0.0);
                }
                if k + 1 < m {
                    add(&mut row.mid[k * m + k + 1], at + 1, -f.along, 0.0);
                }
            }
            row
        };
        (0..n).map(of).collect()
    }

    /// The film that keeps its oil. `full`: which nodes were full in a film
    /// like it, or all of them; it is left as they are in this one.
    pub fn film(
        &self,
        gap: &Gap,
        held: &[Option<f64>],
        full: &mut Vec<bool>,
    ) -> Result<Film, BearingError> {
        full.resize(self.round * self.half, true);
        for (own, held) in full.iter_mut().zip(held) {
            *own |= held.is_some();
        }
        let mut seen: HashSet<Vec<bool>> = HashSet::new();
        for turn in 0..ROUNDS {
            let x = ring::solve(&self.rows(gap, held, full, true));
            let x = x.ok_or(BearingError::NoBalance)?;
            let most = x.iter().zip(&*full).filter(|(_, f)| **f);
            let most = most.fold(0.0_f64, |m, (p, _)| m.max(p.abs())).max(1e-30);
            // How much a node wants to change sides.
            let wants = |at: usize| match (held[at], full[at]) {
                (Some(_), _) => 0.0,
                (_, true) => (-x[at] / most).max(0.0),
                (_, false) => (x[at] - 1.0).max(0.0),
            };
            let mut change: Vec<(usize, f64)> = (0..x.len())
                .map(|at| (at, wants(at)))
                .filter(|c| c.1 > 0.0)
                .collect();
            if change.iter().all(|c| c.1 < 1e-12) {
                let own = |(at, x): (usize, &f64)| match full[at] {
                    true => (*x, 1.0),
                    false => (0.0, *x),
                };
                let (pressure, filled) = x.iter().enumerate().map(own).unzip();
                return Ok(Film { pressure, filled });
            }
            if turn >= ALL_AT_ONCE || !seen.insert(full.clone()) {
                change.sort_by(|a, b| b.1.total_cmp(&a.1));
                change.truncate(change.len().div_ceil(2));
            }
            for (at, _) in change {
                full[at] = !full[at];
            }
        }
        Err(BearingError::NoBalance)
    }

    /// The pressure in a gap that is full all round, below that of the room
    /// too. `turns` as in [`Grid::rows`].
    pub fn full(&self, gap: &Gap, held: &[Option<f64>], turns: bool) -> Option<Vec<f64>> {
        let full = vec![true; self.round * self.half];
        ring::solve(&self.rows(gap, held, &full, turns))
    }

    /// What leaves at both ends, mm³/s.
    pub fn runs_out(&self, gap: &Gap, film: &Film) -> f64 {
        let of = |i: usize| {
            let at = i * self.half;
            let fall = film.pressure[at + 1] - film.pressure[at];
            2.0 * self.flows(gap, i).along * fall
        };
        (0..self.round).map(of).sum()
    }

    /// What the nodes of given pressure off the ends bring in, mm³/s.
    #[cfg(test)]
    pub fn fed(&self, gap: &Gap, film: &Film, held: &[Option<f64>]) -> f64 {
        let (n, m) = (self.round, self.half);
        let mut sum = 0.0;
        for i in 0..n {
            let f = self.flows(gap, i);
            let node = |i: usize, k: usize| (film.pressure[i * m + k], film.filled[i * m + k]);
            for k in (1..m).filter(|k| held[i * m + k].is_some()) {
                let w = self.weight(k);
                let (p, t) = node(i, k);
                let (behind, before) = (node((i + 1) % n, k).0, node((i + n - 1) % n, k));
                let mut out = f.next * w * (p - behind) + f.before * w * (p - before.0);
                out += f.along * (p - node(i, k - 1).0);
                if k + 1 < m {
                    out += f.along * (p - node(i, k + 1).0);
                }
                sum += out + t * (f.out + f.takes) * w - before.1 * f.into * w;
            }
        }
        2.0 * sum
    }

    /// The share of the width a node stands for, over both halves, mm.
    pub fn width(&self, k: usize) -> f64 {
        match k == 0 || k + 1 == self.half {
            true => self.dz,
            false => 2.0 * self.dz,
        }
    }
}
