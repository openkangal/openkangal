// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gain and phase of a loop, at the state a run ended in. The loop is opened
//! at a mark: a small swing goes in behind it, and what comes back before it,
//! with the sign turned round, is the gain of the loop. So a loop that holds
//! something by a minus has the gain the books count with.

use crate::dense::factor;
use crate::step::slopes_at;
use crate::system::{Room, Standing, System};
use crate::BlockError;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The loop over frequency.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bode {
    /// rad/s.
    pub turns: Vec<f64>,
    /// Size of the gain, and its phase in degrees, without jumps.
    pub gain: Vec<f64>,
    pub phase: Vec<f64>,
    pub margins: Margins,
    /// Blocks that only change from moment to moment: taken as standing still.
    pub still: Vec<String>,
}

/// How far the loop is from the edge, each with its rad/s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    /// By how much the gain may be multiplied where the phase passes -180
    /// degrees; below 1 when it may only fall.
    pub gain: Option<(f64, f64)>,
    /// Degrees that are left where the gain is 1.
    pub phase: Option<(f64, f64)>,
}

const PER_DECADE: f64 = 60.0;
/// Unknowns for which the matrix is still solved quickly at every point.
const MOST: usize = 250;
/// A phase that turns by more between two points is looked at closer.
const TURN: f64 = 5.0;

/// What does not change with the frequency, by rows: the slopes of the
/// equations, and how the inputs of the places opened change. The first place
/// is the mark, the others are delays.
struct Loop {
    has_slope: Vec<bool>,
    slopes: Vec<f64>,
    /// Rates by each opened output, one list each.
    into: Vec<Vec<f64>>,
    /// Opened inputs by each unknown and by each opened output.
    out: Vec<Vec<f64>>,
    through: Vec<Vec<f64>>,
    late: Vec<f64>,
}

impl Standing {
    /// Blocks where a loop can be opened.
    pub fn marks(&self) -> Vec<usize> {
        self.system.marks().collect()
    }

    /// The loop through the mark `part`, for a run that took `span` s.
    pub fn bode(&mut self, part: usize, span: f64) -> Result<Bode, BlockError> {
        if self.system.size > MOST {
            return BlockError::unsolved(format!(
                "a loop with more than {MOST} unknowns takes too long to look at"
            ));
        }
        let own = Loop::of(&mut self.system, self.t, &self.y, &self.memory, part);
        self.system.probes.clear();
        let own = own?;
        let low = 0.1 / span;
        let high = (30.0 * own.pace()).clamp(1e3 * low, 1e9 * low);
        let count = ((high / low).log10() * PER_DECADE).ceil() as usize;
        let at = |k: usize| low * (high / low).powf(k as f64 / count as f64);
        let mut points: Vec<(f64, f64, f64)> = Vec::new();
        for k in 0..=count {
            own.add(at(k), &mut points, 0)?;
        }
        let all = |of: fn(&(f64, f64, f64)) -> f64| -> Vec<f64> { points.iter().map(of).collect() };
        Ok(Bode {
            margins: own.margins(&points)?,
            turns: all(|p| p.0),
            gain: all(|p| p.1),
            phase: all(|p| p.2),
            still: self.system.jumping(),
        })
    }
}

impl Loop {
    fn of(
        system: &mut System,
        t: f64,
        y: &[f64],
        memory: &[f64],
        part: usize,
    ) -> Result<Loop, BlockError> {
        let n = system.size;
        let mut room = Room::default();
        system.probes.clear();
        system.signals(t, y, memory, &mut room);
        let late = system.late();
        let places: Vec<usize> = [part].into_iter().chain(late.iter().map(|l| l.0)).collect();
        for p in &places {
            let Some(o) = system.output(*p, 0) else {
                return BlockError::drawn("the loop is opened at a block that is not there");
            };
            system.probes.push((*p, room.outputs[o]));
        }
        let inputs: Vec<usize> = places.iter().map(|p| system.first_input(*p)).collect();
        let slopes = slopes_at(system, t, y, memory, &mut room);
        let read = |room: &Room| inputs.iter().map(|i| room.inputs[*i]).collect::<Vec<f64>>();
        let mut base = vec![0.0; n];
        system.rates(t, y, memory, &mut room, &mut base);
        let first = read(&room);
        let mut other = vec![0.0; n];
        let mut out = vec![vec![0.0; n]; places.len()];
        let mut at = y.to_vec();
        for c in 0..n {
            let by = small(y[c]);
            at[c] = y[c] + by;
            system.signals(t, &at, memory, &mut room);
            at[c] = y[c];
            for (row, (a, b)) in out.iter_mut().zip(read(&room).iter().zip(&first)) {
                row[c] = (a - b) / by;
            }
        }
        let mut into = Vec::new();
        let mut through = vec![Vec::new(); places.len()];
        for k in 0..places.len() {
            let v = system.probes[k].1;
            let by = small(v);
            system.probes[k].1 = v + by;
            system.rates(t, y, memory, &mut room, &mut other);
            system.probes[k].1 = v;
            into.push((other.iter().zip(&base).map(|(a, b)| (a - b) / by)).collect());
            for (row, (a, b)) in through.iter_mut().zip(read(&room).iter().zip(&first)) {
                row.push((a - b) / by);
            }
        }
        Ok(Loop {
            has_slope: system.has_slope.clone(),
            slopes,
            into,
            out,
            through,
            late: late.iter().map(|l| l.1).collect(),
        })
    }

    /// About the fastest there is, 1/s.
    fn pace(&self) -> f64 {
        let n = self.has_slope.len();
        let own = |r: usize| self.slopes[r * n + r].abs();
        let rows = (0..n).filter(|r| self.has_slope[*r]);
        // A swing hangs on two numbers beside the diagonal.
        let pairs = |r: usize| {
            let all = (0..n).filter(move |c| *c != r);
            let of = move |c: usize| (self.slopes[r * n + c] * self.slopes[c * n + r]).abs();
            all.map(of).fold(0.0, f64::max).sqrt()
        };
        rows.map(|r| own(r).max(pairs(r))).fold(0.0, f64::max)
    }

    /// The gain of the loop at `w` rad/s, real and imaginary part.
    fn at(&self, w: f64) -> Result<[f64; 2], BlockError> {
        let (n, k) = (self.has_slope.len(), self.late.len());
        let m = n + k;
        // Real parts first, then imaginary ones, as one real system.
        let mut a = vec![0.0; 4 * m * m];
        let mut b = vec![0.0; 2 * m];
        let mut put = |r: usize, c: usize, re: f64, im: f64| {
            let size = 2 * m;
            a[r * size + c] += re;
            a[(r + m) * size + c + m] += re;
            a[r * size + c + m] -= im;
            a[(r + m) * size + c] += im;
        };
        for r in 0..n {
            for c in 0..n {
                put(r, c, -self.slopes[r * n + c], 0.0);
            }
            if self.has_slope[r] {
                put(r, r, 0.0, w);
            }
            for d in 0..k {
                put(r, n + d, -self.into[d + 1][r], 0.0);
            }
            b[r] = self.into[0][r];
        }
        for (d, late) in self.late.iter().enumerate() {
            let (sin, cos) = (-w * late).sin_cos();
            put(n + d, n + d, 1.0, 0.0);
            for (c, v) in self.out[d + 1].iter().enumerate() {
                put(n + d, c, -cos * v, -sin * v);
            }
            for e in 0..k {
                let v = self.through[d + 1][e + 1];
                put(n + d, n + e, -cos * v, -sin * v);
            }
            b[n + d] = cos * self.through[d + 1][0];
            b[m + n + d] = sin * self.through[d + 1][0];
        }
        let Ok(own) = factor(2 * m, a) else {
            return BlockError::unsolved(format!("the loop has no gain at {w} rad/s"));
        };
        own.solve(&mut b);
        let back = |x: &[f64]| {
            let own = self.out[0].iter().zip(x).map(|(c, v)| c * v);
            let late = self.through[0][1..].iter().zip(&x[n..]);
            own.chain(late.map(|(c, v)| c * v)).sum::<f64>()
        };
        Ok([-back(&b[..m]) - self.through[0][0], -back(&b[m..])])
    }

    /// Adds a point, and some before it when the phase turned far.
    fn add(
        &self,
        w: f64,
        points: &mut Vec<(f64, f64, f64)>,
        depth: usize,
    ) -> Result<(), BlockError> {
        let last = points.last().copied();
        let own = self.point(w, last.map(|p| p.2))?;
        if let Some(last) = last {
            if (own.2 - last.2).abs() > TURN && depth < 8 {
                self.add((last.0 * w).sqrt(), points, depth + 1)?;
                return self.add(w, points, depth + 1);
            }
        }
        points.push(own);
        Ok(())
    }

    /// Frequency, size and phase; the phase as near as can be to `near`.
    fn point(&self, w: f64, near: Option<f64>) -> Result<(f64, f64, f64), BlockError> {
        let [re, im] = self.at(w)?;
        let phase = im.atan2(re) * 180.0 / PI;
        // A loop begins between a quarter ahead and three quarters behind.
        let near = near.unwrap_or(-90.0);
        let phase = phase - 360.0 * ((phase - near) / 360.0).round();
        Ok((w, re.hypot(im), phase))
    }

    fn margins(&self, points: &[(f64, f64, f64)]) -> Result<Margins, BlockError> {
        let mut out = Margins::default();
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            // How many whole turns behind -180 degrees.
            let turns = |p: f64| (p + 180.0) / 360.0;
            let line = turns(a.2).max(turns(b.2)).floor();
            if (turns(a.2) - line) * (turns(b.2) - line) <= 0.0 && a.2 != b.2 {
                let own = self.meet(a, b, |p| turns(p.2) - line)?;
                let by = 1.0 / own.1;
                let is_nearer = |old: (f64, f64)| by.ln().abs() < old.0.ln().abs();
                if by.is_finite() && by > 0.0 && out.gain.is_none_or(is_nearer) {
                    out.gain = Some((by, own.0));
                }
            }
            if (a.1 - 1.0) * (b.1 - 1.0) <= 0.0 && a.1 != b.1 {
                let own = self.meet(a, b, |p| p.1.ln())?;
                // To the nearest turn of -180 degrees.
                let left = 360.0 * (turns(own.2) - turns(own.2).round());
                if out.phase.is_none_or(|old| left.abs() < old.0.abs()) {
                    out.phase = Some((left, own.0));
                }
            }
        }
        Ok(out)
    }

    /// Where `of` is 0 between two points.
    fn meet(
        &self,
        mut a: (f64, f64, f64),
        mut b: (f64, f64, f64),
        of: impl Fn((f64, f64, f64)) -> f64,
    ) -> Result<(f64, f64, f64), BlockError> {
        for _ in 0..60 {
            let mid = self.point((a.0 * b.0).sqrt(), Some(a.2))?;
            match of(a) * of(mid) <= 0.0 {
                true => b = mid,
                false => a = mid,
            }
            if b.0 - a.0 <= 1e-13 * b.0 {
                break;
            }
        }
        Ok(b)
    }
}

/// A small change of `v`.
fn small(v: f64) -> f64 {
    let by = 1.5e-8 * v.abs().max(1.0);
    (v + by) - v
}
