// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hidden values corrected by measured ones, beat by beat. Beside each value
//! stands how far it may be off; what is measured moves the values the more
//! the less they are trusted. Bent models are followed by their slopes at the
//! place (the "extended" form of the filter).

use crate::turned::own_values;
use std::collections::VecDeque;

/// A model from beat to beat.
pub trait Motion {
    /// The hidden values one beat after `x`.
    fn go(&mut self, x: &[f64]) -> Result<Vec<f64>, String>;
    /// What the sensors would show at `x`.
    fn seen(&mut self, x: &[f64]) -> Result<Vec<f64>, String>;
}

/// Over so many values the surprise is averaged.
const LOOKED_BACK: usize = 200;
/// A value this far off, in squares of what is expected, is left out.
const TOO_FAR: f64 = 16.0;
/// So many in a row: the sensor or the machine is another one.
const IN_A_ROW: usize = 10;
/// Beats after which it is said what cannot be seen.
const SEEN_AFTER: usize = 200;
/// A hidden value moves the sensors by less than this part of the best one.
const UNSEEN: f64 = 1e-6;
/// For slopes, as a part of the usual size of a value.
const STEP: f64 = 1e-6;

/// What the surprises say of the model and the sensors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Not enough values yet.
    Open,
    AsTold,
    /// The model or a sensor is worse than told.
    Worse,
    /// They are better than told.
    Better,
    /// Many values in a row did not fit: nothing is corrected any more.
    Changed,
}

/// Hidden values with their doubt.
#[derive(Clone, Debug)]
pub struct Twin {
    pub x: Vec<f64>,
    /// The square of the doubt, row by row.
    pub doubt: Vec<f64>,
    /// What the model misses in a beat, and each sensor, in squares.
    missing: Vec<f64>,
    sensors: Vec<f64>,
    /// The usual size of each hidden value.
    sizes: Vec<f64>,
    surprises: VecDeque<f64>,
    /// Values that were left out.
    pub left_out: usize,
    in_a_row: usize,
    has_changed: bool,
    /// How the hidden values at the start move those now, the same of the
    /// first beat, and what the sensors saw of them.
    since: Vec<f64>,
    first: Vec<f64>,
    seen: Vec<f64>,
    beats: usize,
}

fn times(n: usize, a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for i in 0..n {
        for k in 0..n {
            for j in 0..n {
                out[i * n + j] += a[i * n + k] * b[k * n + j];
            }
        }
    }
    out
}

fn diagonal(of: &[f64]) -> Vec<f64> {
    let n = of.len();
    let mut out = vec![0.0; n * n];
    of.iter().enumerate().for_each(|(i, v)| out[i * n + i] = *v);
    out
}

impl Twin {
    /// `doubt`, `missing` and `sensors` as sizes, not squares: how far the
    /// first values may be off, what the model misses in a beat, and how much
    /// each sensor trembles.
    pub fn new(
        x: Vec<f64>,
        doubt: &[f64],
        missing: &[f64],
        sensors: &[f64],
        sizes: Vec<f64>,
    ) -> Result<Twin, String> {
        let n = x.len();
        if n == 0 {
            return Err("the model has nothing that is hidden: it needs a derivative".into());
        }
        let fits = [doubt.len(), missing.len(), sizes.len()] == [n; 3];
        let is_good = |all: &[f64]| all.iter().all(|v| v.is_finite() && *v >= 0.0);
        if !(fits && is_good(doubt) && is_good(missing) && x.iter().all(|v| v.is_finite())) {
            return Err("each hidden value needs its doubt, 0 or more".into());
        }
        if sensors.is_empty() || !sensors.iter().all(|v| *v > 0.0 && v.is_finite()) {
            return Err("each sensor needs a spread above 0".into());
        }
        let squares = |all: &[f64]| all.iter().map(|v| v * v).collect::<Vec<f64>>();
        Ok(Twin {
            doubt: diagonal(&squares(doubt)),
            missing: squares(missing),
            sensors: squares(sensors),
            since: diagonal(&vec![1.0; n]),
            first: Vec::new(),
            seen: vec![0.0; n * n],
            sizes,
            x,
            surprises: VecDeque::new(),
            left_out: 0,
            in_a_row: 0,
            has_changed: false,
            beats: 0,
        })
    }

    /// The slopes of `of` at the values as they are: a row for each thing it
    /// gives.
    fn slopes(
        &self,
        of: &mut dyn FnMut(&[f64]) -> Result<Vec<f64>, String>,
    ) -> Result<Vec<Vec<f64>>, String> {
        let n = self.x.len();
        let mut out: Vec<Vec<f64>> = Vec::new();
        for i in 0..n {
            let by = STEP * self.sizes[i].abs().max(self.x[i].abs()).max(1e-30);
            let mut x = self.x.clone();
            x[i] = self.x[i] + by;
            let more = of(&x)?;
            x[i] = self.x[i] - by;
            let less = of(&x)?;
            out.resize(more.len(), vec![0.0; n]);
            for (row, (a, b)) in out.iter_mut().zip(more.iter().zip(&less)) {
                row[i] = (a - b) / (2.0 * by);
            }
        }
        Ok(out)
    }

    /// Goes on by one beat.
    pub fn go(&mut self, m: &mut dyn Motion) -> Result<(), String> {
        let n = self.x.len();
        let f = self.slopes(&mut |x| m.go(x))?.concat();
        let next = m.go(&self.x)?;
        if next.len() != n || f.len() != n * n || !next.iter().all(|v| v.is_finite()) {
            return Err("the model gives no numbers any more".into());
        }
        self.x = next;
        let turned: Vec<f64> = (0..n * n).map(|k| f[(k % n) * n + k / n]).collect();
        self.doubt = times(n, &times(n, &f, &self.doubt), &turned);
        (0..n).for_each(|i| self.doubt[i * n + i] += self.missing[i]);
        if self.beats < SEEN_AFTER {
            self.since = times(n, &f, &self.since);
            if self.first.is_empty() {
                self.first = f;
            }
        }
        self.beats += 1;
        Ok(())
    }

    /// Corrects by what is measured now; `None` where a value is missing.
    pub fn correct(&mut self, m: &mut dyn Motion, measured: &[Option<f64>]) -> Result<(), String> {
        let n = self.x.len();
        if measured.len() != self.sensors.len() {
            return Err("there is not one value for each sensor".into());
        }
        let h = self.slopes(&mut |x| m.seen(x))?;
        if self.beats < SEEN_AFTER {
            self.look_what_is_seen(&h);
        }
        let shown = m.seen(&self.x)?;
        let before = self.x.clone();
        for (k, (z, row)) in measured.iter().zip(&h).enumerate() {
            let Some(z) = z.filter(|z| z.is_finite()) else {
                continue;
            };
            if self.has_changed {
                break;
            }
            // One after the other: what the last one moved is counted by the
            // slopes.
            let moved = (0..n).map(|i| row[i] * (self.x[i] - before[i]));
            let off = z - shown[k] - moved.sum::<f64>();
            let to: Vec<f64> = (0..n)
                .map(|i| (0..n).map(|j| self.doubt[i * n + j] * row[j]).sum())
                .collect();
            let expected = to.iter().zip(row).map(|(a, b)| a * b).sum::<f64>() + self.sensors[k];
            let surprise = off * off / expected;
            if !(surprise <= TOO_FAR) {
                self.left_out += 1;
                self.in_a_row += 1;
                self.has_changed = self.in_a_row >= IN_A_ROW * self.sensors.len();
                continue;
            }
            self.in_a_row = 0;
            self.surprises.push_back(surprise);
            if self.surprises.len() > LOOKED_BACK {
                self.surprises.pop_front();
            }
            let trust: Vec<f64> = to.iter().map(|v| v / expected).collect();
            self.x
                .iter_mut()
                .zip(&trust)
                .for_each(|(x, t)| *x += t * off);
            // The form that stays above 0 whatever is rounded.
            let mut rest = diagonal(&vec![1.0; n]);
            for i in 0..n {
                (0..n).for_each(|j| rest[i * n + j] -= trust[i] * row[j]);
            }
            let turned: Vec<f64> = (0..n * n).map(|k| rest[(k % n) * n + k / n]).collect();
            self.doubt = times(n, &times(n, &rest, &self.doubt), &turned);
            for i in 0..n {
                for j in 0..n {
                    self.doubt[i * n + j] += self.sensors[k] * trust[i] * trust[j];
                }
            }
        }
        Ok(())
    }

    fn look_what_is_seen(&mut self, h: &[Vec<f64>]) {
        let n = self.x.len();
        for (row, square) in h.iter().zip(&self.sensors) {
            let own: Vec<f64> = (0..n)
                .map(|j| {
                    let sum: f64 = (0..n).map(|i| row[i] * self.since[i * n + j]).sum();
                    sum * self.sizes[j] / square.sqrt()
                })
                .collect();
            for i in 0..n {
                (0..n).for_each(|j| self.seen[i * n + j] += own[i] * own[j]);
            }
        }
    }

    /// How far a hidden value may be off now.
    pub fn off(&self, i: usize) -> f64 {
        let n = self.x.len();
        self.doubt[i * n + i].max(0.0).sqrt()
    }

    /// The mean of the squares of the surprises, each against what was
    /// expected: near 1 when all is as told.
    pub fn surprise(&self) -> Option<f64> {
        let n = self.surprises.len();
        (n > 0).then(|| self.surprises.iter().sum::<f64>() / n as f64)
    }

    pub fn verdict(&self) -> Verdict {
        if self.has_changed {
            return Verdict::Changed;
        }
        match self.surprise() {
            Some(s) if self.surprises.len() >= LOOKED_BACK => match s {
                s if s > 1.5 => Verdict::Worse,
                s if s < 0.5 => Verdict::Better,
                _ => Verdict::AsTold,
            },
            _ => Verdict::Open,
        }
    }

    /// The hidden value these sensors tell nothing of, once enough beats have
    /// gone by to say so.
    pub fn unseen(&self) -> Option<usize> {
        let n = self.x.len();
        if self.beats < SEEN_AFTER || self.sizes.contains(&0.0) {
            return None;
        }
        let own = own_values(n, self.seen.clone());
        let most = own.last().map_or(0.0, |o| o.0);
        let (least, along) = own.first()?;
        if *least > UNSEEN * UNSEEN * most {
            return None;
        }
        // What the equations themselves decide moves nothing either.
        let moved = |i: usize| -> f64 {
            let all = (0..n).map(|j| self.first[i * n + j] * along[j] * self.sizes[j]);
            all.sum::<f64>() / self.sizes[i]
        };
        let size = (0..n).map(|i| moved(i).powi(2)).sum::<f64>().sqrt();
        if size < UNSEEN {
            return None;
        }
        (0..n).max_by(|a, b| along[*a].abs().total_cmp(&along[*b].abs()))
    }
}
