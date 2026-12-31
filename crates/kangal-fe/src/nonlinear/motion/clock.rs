// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factors over the time.

use super::super::forces::Factors;
use super::super::NonlinearError;
use super::{Motion, Table};

/// The factors at every time.
pub(super) struct Clock<'a> {
    motion: &'a Motion,
    start: Factors,
    /// Times at which a factor bends or jumps: every one ends a step.
    corners: Vec<f64>,
}

impl<'a> Clock<'a> {
    pub fn new(motion: &'a Motion, start: Factors) -> Result<Clock<'a>, NonlinearError> {
        let tables = || motion.loads.iter().chain([&motion.moved]);
        let sound = |t: &Table| {
            t.iter().flatten().all(|v| v.is_finite()) && t.windows(2).all(|w| w[0][0] <= w[1][0])
        };
        if !tables().all(sound) || motion.loads.len() > start.loads.len() {
            return Err(NonlinearError::Input(
                "a table of factors over time is not usable",
            ));
        }
        // A place cannot change at once.
        let steps = motion
            .moved
            .windows(2)
            .any(|w| w[0][0] == w[1][0] && w[0][1] != w[1][1]);
        let clock = Clock {
            motion,
            start,
            corners: Vec::new(),
        };
        let begins = clock.factors(0.0, true).moved;
        if steps || (begins - clock.start.moved).abs() > 1e-9 * begins.abs().max(1.0) {
            return Err(NonlinearError::Input(
                "a support cannot jump: its motion must begin where the static start left it",
            ));
        }
        let inside = |t: &f64| *t > 0.0 && *t < motion.end;
        let mut corners: Vec<f64> = tables().flatten().map(|p| p[0]).filter(inside).collect();
        corners.push(motion.end);
        corners.sort_by(f64::total_cmp);
        corners.dedup();
        Ok(Clock { corners, ..clock })
    }

    /// The factors at `time`; at a jump those before it, or `after` it.
    pub fn factors(&self, time: f64, after: bool) -> Factors {
        let read = |table: &Table, kept: f64| {
            let next = table.partition_point(|p| p[0] < time || (after && p[0] == time));
            match (next.checked_sub(1).map(|i| table[i]), table.get(next)) {
                (None, None) => kept,
                (None, Some(b)) => b[1],
                (Some(a), None) => a[1],
                (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (time - a[0]) / (b[0] - a[0]),
            }
        };
        let empty = Table::new();
        let own = |i: usize| self.motion.loads.get(i).unwrap_or(&empty);
        let loads = self.start.loads.iter().enumerate();
        Factors {
            loads: loads.map(|(i, kept)| read(own(i), *kept)).collect(),
            moved: read(&self.motion.moved, self.start.moved),
            ..self.start.clone()
        }
    }

    /// The first corner after `time`.
    pub fn corner(&self, time: f64) -> f64 {
        let next = self.corners.partition_point(|c| *c <= time);
        self.corners.get(next).copied().unwrap_or(self.motion.end)
    }

    /// How fast the factor of the supports changes before or `after` a time;
    /// 0 before the start.
    pub fn speed(&self, time: f64, after: bool) -> f64 {
        if time <= 0.0 && !after {
            return 0.0;
        }
        let own = &self.motion.moved;
        let next = own.partition_point(|p| p[0] < time || (after && p[0] == time));
        match (next.checked_sub(1).map(|i| own[i]), own.get(next)) {
            (Some(a), Some(b)) => (b[1] - a[1]) / (b[0] - a[0]),
            _ => 0.0,
        }
    }

    /// Does a factor, or the speed of the supports, jump at `time`?
    pub fn jumps(&self, time: f64) -> bool {
        self.factors(time, false) != self.factors(time, true)
            || self.speed(time, false) != self.speed(time, true)
    }
}
