// SPDX-License-Identifier: AGPL-3.0-or-later
//! One step in time: six stages, implicit, of order 4 with an estimate of
//! order 3 (Kennedy and Carpenter 2003, the implicit half of their pair with a
//! quarter on the diagonal). It damps what is much faster than the step, and
//! its last stage is the end of the step, so equations without a slope hold
//! there exactly. It needs nothing of earlier steps and goes on at once after
//! an event.

use crate::dense::{factor, Factored};
use crate::system::{Room, System};
use crate::BlockError;

const DIAGONAL: f64 = 0.25;
const AT: [f64; 6] = [0.0, 0.5, 83.0 / 250.0, 31.0 / 50.0, 17.0 / 20.0, 1.0];
/// Stages 2 to 6 without the diagonal; the last row is the end of the step.
const STAGES: [[f64; 5]; 5] = [
    [0.25, 0.0, 0.0, 0.0, 0.0],
    [8611.0 / 62500.0, -1743.0 / 31250.0, 0.0, 0.0, 0.0],
    [
        5_012_029.0 / 34_652_500.0,
        -654_441.0 / 2_922_500.0,
        174_375.0 / 388_108.0,
        0.0,
        0.0,
    ],
    [
        15_267_082_809.0 / 155_376_265_600.0,
        -71_443_401.0 / 120_774_400.0,
        730_878_875.0 / 902_184_768.0,
        2_285_395.0 / 8_070_912.0,
        0.0,
    ],
    [
        82_889.0 / 524_892.0,
        0.0,
        15_625.0 / 83_664.0,
        69_875.0 / 102_672.0,
        -2_260.0 / 8_211.0,
    ],
];
/// The weights of the end less those of the estimate.
const ERROR: [f64; 6] = [
    82_889.0 / 524_892.0 - 4_586_570_599.0 / 29_645_900_160.0,
    0.0,
    15_625.0 / 83_664.0 - 178_811_875.0 / 945_068_544.0,
    69_875.0 / 102_672.0 - 814_220_225.0 / 1_159_782_912.0,
    -2_260.0 / 8_211.0 + 3_700_637.0 / 11_593_932.0,
    0.25 - 61_727.0 / 225_920.0,
];

/// Rounds for one stage, and how small the last change has to be against the
/// error allowed.
const ROUNDS: usize = 10;
const CLOSE: f64 = 1e-3;
/// Steps before the slopes of the equations are worked out again.
const KEPT: usize = 10;
/// Changes smaller than this part of a value are rounding.
const ROUNDING: f64 = 1e-14;
/// Sizes below this are not told apart from 0.
const SMALL: f64 = 1e-4;

/// The end of a step that was tried.
pub struct Tried {
    pub y: Vec<f64>,
    /// 1: just as much as allowed.
    pub error: f64,
}

/// Why a step was not taken: the unknown that did not settle, or that nothing
/// decides.
pub enum Lost {
    Unsettled(usize),
    Undecided(usize),
}

pub struct Stepper {
    /// How the equations change with each unknown, row by row.
    slopes: Vec<f64>,
    age: usize,
    /// Factored for this step.
    factored: Option<(f64, Factored)>,
    pub room: Room,
    rel: f64,
    /// The largest size each unknown had.
    pub seen: Vec<f64>,
}

/// The larger one; what is no number stays none.
fn larger(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b {
        a
    } else {
        b
    }
}

/// How the equations of `system` change with each unknown at `y`, row by row.
pub fn slopes_at(system: &System, t: f64, y: &[f64], memory: &[f64], room: &mut Room) -> Vec<f64> {
    let n = system.size;
    let mut slopes = vec![0.0; n * n];
    let (mut base, mut other) = (vec![0.0; n], vec![0.0; n]);
    system.rates(t, y, memory, room, &mut base);
    let mut at = y.to_vec();
    for c in 0..n {
        at[c] = y[c] + 1.5e-8 * y[c].abs().max(1.0);
        // What was really added.
        let by = at[c] - y[c];
        system.rates(t, &at, memory, room, &mut other);
        at[c] = y[c];
        for r in 0..n {
            slopes[r * n + c] = (other[r] - base[r]) / by;
        }
    }
    slopes
}

impl Stepper {
    pub fn new(system: &System, rel: f64) -> Stepper {
        Stepper {
            slopes: Vec::new(),
            age: 0,
            factored: None,
            room: Room::default(),
            rel,
            seen: vec![SMALL; system.size],
        }
    }

    /// Something switched: what was worked out holds no more.
    pub fn forget(&mut self) {
        self.slopes.clear();
        self.factored = None;
    }

    pub fn see(&mut self, y: &[f64]) {
        for (s, v) in self.seen.iter_mut().zip(y) {
            *s = s.max(v.abs());
        }
    }

    fn work_out(&mut self, system: &System, t: f64, y: &[f64], memory: &[f64]) {
        self.slopes = slopes_at(system, t, y, memory, &mut self.room);
        self.age = 0;
        self.factored = None;
    }

    fn matrix(&self, system: &System, h: f64) -> Vec<f64> {
        let n = system.size;
        let mut a = self.slopes.clone();
        for (r, has_slope) in system.has_slope.iter().enumerate() {
            if *has_slope {
                let row = &mut a[r * n..(r + 1) * n];
                row.iter_mut().for_each(|v| *v *= -DIAGONAL * h);
                row[r] += 1.0;
            }
        }
        a
    }

    /// The largest change against what is allowed.
    fn weigh(&self, change: &[f64]) -> f64 {
        let own = change.iter().zip(&self.seen);
        own.map(|(c, s)| c.abs() / (self.rel * s)).fold(0.0, larger)
    }

    /// Goes from `y` at `t` by `h`.
    pub fn step(
        &mut self,
        system: &System,
        t: f64,
        h: f64,
        y: &[f64],
        memory: &[f64],
    ) -> Result<Tried, Lost> {
        if self.slopes.is_empty() || self.age >= KEPT {
            self.work_out(system, t, y, memory);
        }
        match self.stages(system, t, h, y, memory) {
            Err(_) if self.age > 0 => {
                // The slopes were of an earlier moment.
                self.work_out(system, t, y, memory);
                self.stages(system, t, h, y, memory)
            }
            other => other,
        }
    }

    fn stages(
        &mut self,
        system: &System,
        t: f64,
        h: f64,
        y: &[f64],
        memory: &[f64],
    ) -> Result<Tried, Lost> {
        let n = system.size;
        if self.factored.as_ref().is_none_or(|(of, _)| *of != h) {
            let own = factor(n, self.matrix(system, h)).map_err(Lost::Undecided)?;
            self.factored = Some((h, own));
        }
        let mut rates = vec![vec![0.0; n]; 6];
        system.rates(t, y, memory, &mut self.room, &mut rates[0]);
        let mut now = y.to_vec();
        for (s, row) in STAGES.iter().enumerate() {
            let stage = s + 1;
            let mut known = y.to_vec();
            for (rate, by) in rates.iter().zip(row).filter(|(_, by)| **by != 0.0) {
                for (k, r) in known.iter_mut().zip(rate) {
                    *k += h * by * r;
                }
            }
            let at = t + AT[stage] * h;
            self.settle_stage(system, [at, h], &known, &mut now, memory, &mut rates[stage])?;
        }
        let mut wrong = vec![0.0; n];
        for (rate, by) in rates.iter().zip(ERROR) {
            for (i, w) in wrong.iter_mut().enumerate() {
                if system.has_slope[i] {
                    *w += h * by * rate[i];
                }
            }
        }
        let error = self.weigh(&wrong);
        Ok(Tried { y: now, error })
    }

    /// Finds the values of one stage from those of the last one, and their
    /// rates.
    fn settle_stage(
        &mut self,
        system: &System,
        [t, h]: [f64; 2],
        known: &[f64],
        now: &mut [f64],
        memory: &[f64],
        rates: &mut [f64],
    ) -> Result<(), Lost> {
        let mut change = vec![0.0; system.size];
        let mut before = f64::INFINITY;
        for _ in 0..ROUNDS {
            system.rates(t, now, memory, &mut self.room, rates);
            for (i, c) in change.iter_mut().enumerate() {
                *c = match system.has_slope[i] {
                    true => known[i] + DIAGONAL * h * rates[i] - now[i],
                    false => -rates[i],
                };
            }
            if let Some((_, own)) = &self.factored {
                own.solve(&mut change);
            }
            now.iter_mut().zip(&change).for_each(|(v, c)| *v += c);
            let size = self.weigh(&change);
            let mut all = change.iter().zip(&self.seen);
            let is_rounding = all.all(|(c, s)| c.abs() <= ROUNDING * s);
            if size <= CLOSE || is_rounding {
                system.rates(t, now, memory, &mut self.room, rates);
                return match rates.iter().position(|r| !r.is_finite()) {
                    None => Ok(()),
                    Some(i) => Err(Lost::Unsettled(i)),
                };
            }
            // Not a number, or it runs away.
            if !size.is_finite() || size > 2.0 * before {
                break;
            }
            before = size;
        }
        Err(Lost::Unsettled(self.largest(&change)))
    }

    fn largest(&self, change: &[f64]) -> usize {
        let of = |i: &usize| (change[*i] / self.seen[*i]).abs();
        let odd = (0..change.len()).find(|i| !change[*i].is_finite());
        let most = (0..change.len()).max_by(|a, b| of(a).total_cmp(&of(b)));
        odd.or(most).unwrap_or(0)
    }

    /// Finds the unknowns without a slope at a moment, the others as they
    /// are.
    pub fn settle(
        &mut self,
        system: &System,
        t: f64,
        y: &mut [f64],
        memory: &[f64],
    ) -> Result<(), BlockError> {
        let n = system.size;
        let mut change = vec![0.0; n];
        let mut rates = vec![0.0; n];
        let mut rests = system.has_slope.iter().all(|s| *s);
        for round in 0..60 {
            if rests {
                break;
            }
            // Later rounds go half the way: a loop with a kink can swing.
            let by = if round < 20 { 1.0 } else { 0.5 };
            let mut a = slopes_at(system, t, y, memory, &mut self.room);
            for (r, _) in system.has_slope.iter().enumerate().filter(|(_, s)| **s) {
                a[r * n..(r + 1) * n].fill(0.0);
                a[r * n + r] = 1.0;
            }
            let own = match factor(n, a) {
                Ok(own) => own,
                Err(i) => {
                    let name = system.name_of(i);
                    let why = "nothing decides the value there";
                    return BlockError::unsolved(format!("{name}: {why}"));
                }
            };
            system.rates(t, y, memory, &mut self.room, &mut rates);
            for (i, c) in change.iter_mut().enumerate() {
                *c = if system.has_slope[i] { 0.0 } else { -rates[i] };
            }
            own.solve(&mut change);
            y.iter_mut().zip(&change).for_each(|(v, c)| *v += by * c);
            if !y.iter().all(|v| v.is_finite()) {
                break;
            }
            let mut all = y.iter().zip(&change);
            rests = all.all(|(v, c)| c.abs() <= 1e-10 * v.abs().max(1e-3));
        }
        if rests {
            system.signals(t, y, memory, &mut self.room);
            return Ok(());
        }
        let name = system.name_of(self.largest(&change));
        BlockError::unsolved(format!("{name}: no value is found that fits"))
    }

    pub fn grow_older(&mut self) {
        self.age += 1;
    }
}
