// SPDX-License-Identifier: AGPL-3.0-or-later
//! A function of straight pieces: a table, a limit, a dead band, the size of
//! a number. Within a step it stays on one piece, beyond its ends too, and at
//! each corner a step ends.

use crate::part::{Now, Part, Turned};
use crate::BlockError;

pub struct Bent {
    /// Corners with rising x.
    corners: Vec<[f64; 2]>,
    /// The slope before the first and behind the last.
    ends: [f64; 2],
}

impl Bent {
    pub fn new(corners: Vec<[f64; 2]>, ends: [f64; 2]) -> Result<Bent, BlockError> {
        let rises = corners.windows(2).all(|w| w[0][0] < w[1][0]);
        let numbers = corners.iter().flatten().chain(&ends).all(|v| v.is_finite());
        match rises && numbers && !corners.is_empty() {
            true => Ok(Bent { corners, ends }),
            false => BlockError::drawn("a curve needs rows by rising first column"),
        }
    }

    /// A table, level beyond its ends.
    pub fn table(rows: Vec<[f64; 2]>) -> Result<Bent, BlockError> {
        Bent::new(rows, [0.0; 2])
    }

    pub fn limit(low: f64, high: f64) -> Result<Bent, BlockError> {
        match low < high {
            true => Bent::new(vec![[low, low], [high, high]], [0.0; 2]),
            false => BlockError::drawn("a limit needs the lower one below the upper one"),
        }
    }

    /// Nothing within `band` to both sides of 0.
    pub fn dead_band(band: f64) -> Result<Bent, BlockError> {
        match band > 0.0 {
            true => Bent::new(vec![[-band, 0.0], [band, 0.0]], [1.0; 2]),
            false => BlockError::drawn("a dead band is wider than 0"),
        }
    }

    pub fn size() -> Bent {
        Bent {
            corners: vec![[0.0, 0.0]],
            ends: [-1.0, 1.0],
        }
    }

    /// The value at `u` on the piece behind `n` corners.
    fn at(&self, n: usize, u: f64) -> f64 {
        let before = n.checked_sub(1).map(|i| self.corners[i]);
        match (before, self.corners.get(n)) {
            (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (u - a[0]) / (b[0] - a[0]),
            (Some(a), None) => a[1] + self.ends[1] * (u - a[0]),
            (None, Some(b)) => b[1] + self.ends[0] * (u - b[0]),
            (None, None) => 0.0,
        }
    }
}

impl Part for Bent {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    /// The piece it is on: how many corners are behind.
    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.at(now.memory[0] as usize, now.inputs[0]);
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let (n, u) = (now.memory[0] as usize, now.inputs[0]);
        let before = n.checked_sub(1).map(|i| u - self.corners[i][0]);
        let next = self.corners.get(n).map(|c| c[0] - u);
        out.extend([before.unwrap_or(1.0), next.unwrap_or(1.0)]);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let (mut n, u) = (now.memory[0] as usize, now.inputs[0]);
        // On a corner it stays on the piece it is on.
        while n > 0 && u < self.corners[n - 1][0] {
            n -= 1;
        }
        while self.corners.get(n).is_some_and(|c| u > c[0]) {
            n += 1;
        }
        (n as f64 != now.memory[0]).then(|| {
            to.memory[0] = n as f64;
            ""
        })
    }
}
