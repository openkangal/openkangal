// SPDX-License-Identifier: AGPL-3.0-or-later
//! A border of a sheet that unrolls, run from 0 to 1 by its length. At a
//! corner the place stands still while the direction turns: a sheet that lies
//! round a corner is a cone from it, and one search finds that cone and the
//! smooth parts beside it alike (docs/design/ducts-and-edits.md §1).

use crate::bspline::{BsplineCurve, TANGENT_BREAK};
use crate::gsd_surface::{Chain, SurfError};
use glam::DVec3;
use std::f64::consts::TAU;

/// Pieces a curve's length is read in.
const PIECES: usize = 128;
const GAUSS: [(f64, f64); 5] = [
    (-0.906_179_845_938_664, 0.236_926_885_056_189),
    (-0.538_469_310_105_683, 0.478_628_670_499_366),
    (0.0, 0.568_888_888_888_889),
    (0.538_469_310_105_683, 0.478_628_670_499_366),
    (0.906_179_845_938_664, 0.236_926_885_056_189),
];

/// A curve by its length.
struct Measured {
    curve: BsplineCurve,
    /// Parameters and the lengths up to them.
    table: Vec<(f64, f64)>,
}

impl Measured {
    fn new(curve: &BsplineCurve) -> Measured {
        let mut at: Vec<f64> = curve.breaks();
        let more = PIECES.div_ceil(at.len().max(2) - 1);
        at = (at.windows(2))
            .flat_map(|w| {
                let (a, b) = (w[0], w[1]);
                (0..more).map(move |k| a + (b - a) * k as f64 / more as f64)
            })
            .chain(at.last().copied())
            .collect();
        let mut table = vec![(at[0], 0.0)];
        let mut long = 0.0;
        for w in at.windows(2) {
            long += length(curve, w[0], w[1]);
            table.push((w[1], long));
        }
        Measured {
            curve: curve.clone(),
            table,
        }
    }

    fn length(&self) -> f64 {
        self.table[self.table.len() - 1].1
    }

    /// The place at the length `s`, and the unit tangent.
    fn at(&self, s: f64) -> (DVec3, DVec3) {
        let k = self.table.partition_point(|x| x.1 <= s);
        let k = k.clamp(1, self.table.len() - 1);
        let ((a, sa), (b, sb)) = (self.table[k - 1], self.table[k]);
        let mut t = a + (b - a) * ((s - sa) / (sb - sa)).clamp(0.0, 1.0);
        for _ in 0..4 {
            let speed = self.curve.d1(t).length();
            let off = sa + length(&self.curve, a, t) - s;
            if speed <= 0.0 || off.abs() <= 1e-12 * (1.0 + s.abs()) {
                break;
            }
            t = (t - off / speed).clamp(a, b);
        }
        (self.curve.eval(t), self.curve.d1(t).normalize_or_zero())
    }
}

fn length(c: &BsplineCurve, a: f64, b: f64) -> f64 {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    let part = |(x, w): &(f64, f64)| w * c.d1(m + h * x).length();
    h * GAUSS.iter().map(part).sum::<f64>()
}

enum Part {
    Run(Measured),
    Corner {
        at: DVec3,
        /// The direction it is reached in, and the one square to it the turn
        /// goes to.
        from: DVec3,
        to: DVec3,
        turn: f64,
    },
}

/// A border from 0 to 1.
pub(crate) struct Side {
    parts: Vec<Part>,
    /// Where each part begins, and 1.
    ends: Vec<f64>,
    pub(crate) closed: bool,
    /// Where a closed one is begun.
    pub(crate) shift: f64,
}

impl Side {
    pub(crate) fn new(chain: &Chain) -> Result<Side, SurfError> {
        let n = chain.curves.len();
        if n == 0 {
            return Err(SurfError::Empty);
        }
        let mut parts = Vec::new();
        let mut long = Vec::new();
        let length: f64 = chain.curves.iter().map(|c| c.length()).sum();
        if !(length.is_finite() && length > crate::tol::LINEAR) {
            return Err(SurfError::Empty);
        }
        for (k, c) in chain.curves.iter().enumerate() {
            let run = Measured::new(c);
            long.push(run.length());
            parts.push(Part::Run(run));
            if k + 1 == n && !chain.closed {
                continue;
            }
            let from = c.end_tangent().normalize_or_zero();
            let next = chain.curves[(k + 1) % n]
                .start_tangent()
                .normalize_or_zero();
            let turn = from.angle_between(next);
            if turn > TANGENT_BREAK {
                let to = (next - from * next.dot(from))
                    .try_normalize()
                    .ok_or(SurfError::Degenerate)?;
                long.push(length * turn / TAU);
                parts.push(Part::Corner {
                    at: c.end(),
                    from,
                    to,
                    turn,
                });
            }
        }
        let all: f64 = long.iter().sum();
        let mut ends = vec![0.0];
        let mut gone = 0.0;
        for l in long {
            gone += l;
            ends.push(gone / all);
        }
        let last = ends.len() - 1;
        ends[last] = 1.0;
        Ok(Side {
            parts,
            ends,
            closed: chain.closed,
            shift: 0.0,
        })
    }

    /// The share counted from where the chain begins.
    fn own(&self, s: f64) -> f64 {
        if !self.closed {
            return s.clamp(0.0, 1.0);
        }
        let x = (s + self.shift).rem_euclid(1.0);
        // A hair before the beginning is the beginning.
        if 1.0 - x < 1e-12 {
            0.0
        } else {
            x
        }
    }

    /// The part `s` lies in.
    pub(crate) fn part(&self, s: f64) -> usize {
        let x = self.own(s);
        let k = self.ends.partition_point(|e| *e <= x);
        k.clamp(1, self.parts.len()) - 1
    }

    /// Where the corners are.
    pub(crate) fn corners(&self) -> Vec<f64> {
        (self.parts.iter().enumerate())
            .filter(|(_, p)| matches!(p, Part::Corner { .. }))
            .map(|(k, _)| 0.5 * (self.ends[k] + self.ends[k + 1]) - self.shift)
            .map(|s| if self.closed { s.rem_euclid(1.0) } else { s })
            .collect()
    }

    /// `s` itself, or where a part begins when that is nearer than `reach`.
    pub(crate) fn snapped(&self, s: f64, reach: f64) -> f64 {
        let x = self.own(s);
        let near = (self.ends.iter()).min_by(|a, b| (*a - x).abs().total_cmp(&(*b - x).abs()));
        match near {
            Some(e) if (e - x).abs() <= reach => s + (e - x),
            _ => s,
        }
    }

    /// The place at `s` and the unit direction the border runs in there.
    pub(crate) fn at(&self, s: f64) -> (DVec3, DVec3) {
        let x = self.own(s);
        let k = self.part(s);
        let share = (x - self.ends[k]) / (self.ends[k + 1] - self.ends[k]);
        match &self.parts[k] {
            Part::Run(m) => m.at(share * m.length()),
            Part::Corner { at, from, to, turn } => {
                let (s, c) = (share * turn).sin_cos();
                (*at, *from * c + *to * s)
            }
        }
    }
}
