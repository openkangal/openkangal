// SPDX-License-Identifier: AGPL-3.0-or-later
//! What adds up over time.

use crate::part::{Now, Part, Turned};
use crate::BlockError;

/// `x' = u`, kept within limits: at one it waits until the input leads back.
pub struct Integral {
    start: f64,
    limits: [f64; 2],
}

impl Integral {
    pub fn new(start: f64, limits: [f64; 2]) -> Result<Integral, BlockError> {
        match limits[0] < limits[1] && (limits[0]..=limits[1]).contains(&start) {
            true => Ok(Integral { start, limits }),
            false => BlockError::drawn("an integral begins between its limits"),
        }
    }

    pub fn endless(start: f64) -> Integral {
        Integral {
            start,
            limits: [f64::NEG_INFINITY, f64::INFINITY],
        }
    }
}

impl Part for Integral {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn states(&self) -> Vec<f64> {
        vec![self.start]
    }

    /// -1 and 1: at that limit.
    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.states[0];
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = match now.memory[0] == 0.0 {
            true => now.inputs[0],
            false => 0.0,
        };
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let (at, x, u) = (now.memory[0], now.states[0], now.inputs[0]);
        out.extend(match at == 0.0 {
            true => [x - self.limits[0], self.limits[1] - x],
            false => [at * u, 1.0],
        });
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let (at, x, u) = (now.memory[0], now.states[0], now.inputs[0]);
        if at != 0.0 {
            return (at * u < 0.0).then(|| {
                to.memory[0] = 0.0;
                ""
            });
        }
        let [low, high] = self.limits;
        if (x <= low && u < 0.0) || (x >= high && u > 0.0) {
            let side = if x <= low { -1.0 } else { 1.0 };
            to.memory[0] = side;
            to.states[0] = x.clamp(low, high);
            return Some("at its limit");
        }
        // A little beyond, but on its way back.
        let inside = x.clamp(low, high);
        (inside != x).then(|| {
            to.states[0] = inside;
            ""
        })
    }
}

/// `b(s) / a(s)`, from rest. The time is counted in units of its own, so that
/// the numbers in it are near 1.
pub struct Transfer {
    /// Of `a`, from the constant one on, without the leading 1.
    a: Vec<f64>,
    /// `b_i - a_i b_n`.
    b: Vec<f64>,
    /// What goes through at once.
    at_once: f64,
    /// 1/s.
    pace: f64,
}

impl Transfer {
    /// Both from the highest power down, as they are written.
    pub fn new(over: &[f64], under: &[f64]) -> Result<Transfer, BlockError> {
        let lead = |all: &[f64]| all.iter().take_while(|v| **v == 0.0).count();
        let (over, under) = (&over[lead(over)..], &under[lead(under)..]);
        let numbers = over.iter().chain(under).all(|v| v.is_finite());
        if under.is_empty() || !numbers {
            return BlockError::drawn("the lower line of a transfer has no number that is not 0");
        }
        if over.len() > under.len() {
            return BlockError::drawn(
                "the upper line of a transfer is of a higher power than the lower one: that would need the future",
            );
        }
        let n = under.len() - 1;
        let first = under[0];
        // From the constant one on.
        let mut a: Vec<f64> = under[1..].iter().rev().map(|v| v / first).collect();
        let mut b: Vec<f64> = over.iter().rev().map(|v| v / first).collect();
        b.resize(n + 1, 0.0);
        // About the fastest there is.
        let of = |(i, v): (usize, &f64)| v.abs().powf(1.0 / (n - i) as f64);
        let pace = a.iter().enumerate().map(of).fold(0.0, f64::max);
        let pace = if pace > 0.0 { pace } else { 1.0 };
        let at_once = b[n];
        b.truncate(n);
        for (i, (a, b)) in a.iter_mut().zip(&mut b).enumerate() {
            let by = pace.powi((n - i) as i32);
            *a /= by;
            *b = *b / by - *a * at_once;
        }
        Ok(Transfer {
            a,
            b,
            at_once,
            pace,
        })
    }

    /// The input smoothed with the time `lag`.
    pub fn lag(lag: f64) -> Result<Transfer, BlockError> {
        match lag > 0.0 {
            true => Transfer::new(&[1.0], &[lag, 1.0]),
            false => BlockError::drawn("a lag takes longer than 0"),
        }
    }

    /// How fast the input changes, smoothed with the time `lag`.
    pub fn slope(lag: f64) -> Result<Transfer, BlockError> {
        match lag > 0.0 {
            true => Transfer::new(&[1.0, 0.0], &[lag, 1.0]),
            false => BlockError::drawn("a slope needs a time to be smoothed over"),
        }
    }
}

impl Part for Transfer {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn states(&self) -> Vec<f64> {
        vec![0.0; self.a.len()]
    }

    fn is_direct(&self) -> bool {
        self.at_once != 0.0
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let own = now.states.iter().zip(&self.b).map(|(x, b)| x * b);
        out[0] = own.sum();
        if self.is_direct() {
            out[0] += self.at_once * now.inputs[0];
        }
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let own = now.states.iter().zip(&self.a).map(|(x, a)| x * a);
        let last = self.pace * (now.inputs[0] - own.sum::<f64>());
        let next = now.states.iter().skip(1).map(|x| self.pace * x);
        for (o, v) in out.iter_mut().zip(next.chain([last])) {
            *o = v;
        }
    }
}
