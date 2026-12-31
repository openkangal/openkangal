// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds the unknowns that balance every part, by Newton's method. Steps
//! are cut one unknown at a time: a temperature behind a flow that is just
//! turning round would otherwise throw everything else far off.

use super::lu;
use super::system::{Now, Stage, System, Terms};
use crate::model::Store;

/// Keeps what one solution after the other can use again.
pub(super) struct Newton {
    matrix: Vec<f64>,
    /// The terms of every element at the last point.
    here: Vec<Terms>,
    there: Terms,
    made_up: Vec<f64>,
    /// kg/s: the largest flow of the steps in time so far. When all comes to rest the
    /// rounding of large pressures still moves small flows; they are counted over this.
    pub flows: f64,
}

/// A joint or an open end through which less than this part of the largest flow
/// goes is known the less exactly in its warmth and its mixture the less flows:
/// at rest the sign of a rounding would decide which end is warmed.
const MATTERS: f64 = 1e-3;

/// Where it stopped getting on: the place of an unknown.
pub(super) struct Lost(pub usize);

/// How exactly the unknowns are wanted, and in how many steps.
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    pub error: f64,
    pub steps: usize,
}

impl Newton {
    pub fn new(system: &System) -> Newton {
        let n = system.at.size;
        Newton {
            matrix: vec![0.0; n * n],
            here: vec![Terms::new(); system.elements.len()],
            there: Terms::new(),
            made_up: system.made_up(),
            flows: 0.0,
        }
    }

    /// The equations at `x` and how they change with each unknown.
    fn build(&mut self, s: &System, x: &[f64], now: &Now) -> Vec<f64> {
        let n = s.at.size;
        let mut right = vec![0.0; n];
        for (e, terms) in s.elements.iter().zip(&mut self.here) {
            s.terms(*e, x, now, terms);
            for (row, v) in terms.iter() {
                right[*row] += v;
            }
        }
        self.matrix.fill(0.0);
        let mut moved = x.to_vec();
        for (j, touched) in s.touched.iter().enumerate() {
            let small = 1e-7 * x[j].abs().max(0.01);
            moved[j] = x[j] + small;
            let small = moved[j] - x[j];
            for e in touched {
                s.terms(s.elements[*e], &moved, now, &mut self.there);
                for ((row, a), (_, b)) in self.here[*e].iter().zip(&self.there) {
                    self.matrix[row * n + j] += (b - a) / small;
                }
            }
            moved[j] = x[j];
        }
        if let Stage::Creep { from, step } = now.stage {
            for (i, d) in self.made_up.iter().enumerate() {
                right[i] -= d * (x[i] - from[i]) / step;
                self.matrix[i * n + i] -= d / step;
            }
        }
        right
    }

    /// From `start` to the solution, with the number of steps it took.
    pub fn solve(
        &mut self,
        s: &System,
        start: &[f64],
        now: &Now,
        wanted: Wanted,
    ) -> Result<(Vec<f64>, usize), Lost> {
        let at = &s.at;
        let mut x = start.to_vec();
        let mut worst = 0;
        // Across a bend of a map the search can jump to and fro for ever:
        // then it goes only a part of the way. One way on, as a flow comes
        // down to the root of a pressure by halves, it goes whole.
        let (mut part, mut last) = (1.0f64, f64::INFINITY);
        let mut went = vec![0.0; x.len()];
        for step in 1..=wanted.steps {
            let mut change = self.build(s, &x, now);
            change.iter_mut().for_each(|v| *v = -*v);
            lu::solve(&mut self.matrix, &mut change).ok_or(Lost(worst))?;
            let mut cut = false;
            for (j, d) in change.iter_mut().enumerate() {
                let limits = if j < at.nodes {
                    [-0.5 * x[j], x[j]]
                } else if j < 2 * at.nodes {
                    [-0.3 * x[j], 0.4 * x[j]]
                } else if at.seconds.contains(&Some(j)) {
                    [-0.5, 0.5]
                } else {
                    continue;
                };
                let kept = d.clamp(limits[0], limits[1]);
                cut |= kept != *d;
                *d = kept;
            }
            let mut most = 0.0;
            let mut largest = largest_flow(s, &x);
            if now.is_step() {
                largest = largest.max(self.flows);
            }
            let counts = now.is_step().then(|| s.passing(&x, MATTERS * largest));
            for (j, d) in change.iter().enumerate() {
                x[j] += part * d;
                let carried = s.carried_at(j);
                let size = match (&counts, carried) {
                    _ if s.is_flow(j) => d / largest,
                    (Some(counts), Some(n)) => d * counts[n],
                    _ => *d,
                };
                if size.abs() > most {
                    (most, worst) = (size.abs(), j);
                }
            }
            if !cut && most < wanted.error {
                if now.is_step() {
                    self.flows = self.flows.max(largest_flow(s, &x));
                }
                return Ok((x, step));
            }
            let back = change[worst] * went[worst] < 0.0;
            part = if step > 4 && most > 0.7 * last && back {
                (0.5 * part).max(0.1)
            } else {
                (2.0 * part).min(1.0)
            };
            last = most;
            went = change;
        }
        Err(Lost(worst))
    }
}

/// kg/s: what the errors of flows are counted over.
pub(super) fn largest_flow(s: &System, x: &[f64]) -> f64 {
    let flows = &x[s.at.flows..s.at.shafts];
    flows.iter().fold(1e-6f64, |m, v| m.max(v.abs()))
}

impl System<'_> {
    /// For each point what flows through it as a part of `enough`, 1 at most;
    /// always 1 where something is stored.
    fn passing(&self, x: &[f64], enough: f64) -> Vec<f64> {
        let mut all = vec![0.0; self.at.nodes];
        for (l, link) in self.net.links.iter().enumerate() {
            let part = self.at.flow(x, l).abs() / enough;
            all[link.from] += part;
            all[link.to] += part;
        }
        for (n, part) in all.iter_mut().enumerate() {
            let own = &self.net.nodes[n].store;
            let joint = matches!(own, Store::None | Store::Held { .. }) && !self.stores(n);
            *part = if joint { part.min(1.0) } else { 1.0 };
        }
        all
    }

    /// The node whose temperature or share of a guest unknown `j` is: what a
    /// flow carries there.
    fn carried_at(&self, j: usize) -> Option<usize> {
        let nodes = self.at.nodes;
        if (nodes..2 * nodes).contains(&j) {
            return Some(j - nodes);
        }
        let first = self.at.shares.first().copied()?;
        let own = |n: &usize| {
            (self.at.shares[*n]..self.at.shares[*n] + self.guests(*n).len()).contains(&j)
        };
        (j >= first).then(|| (0..nodes).find(own)).flatten()
    }

    /// Is unknown `j` a flow?
    pub(super) fn is_flow(&self, j: usize) -> bool {
        let links = self.at.flows..self.at.shafts;
        links.contains(&j) || self.at.outside.contains(&Some(j))
    }
}
