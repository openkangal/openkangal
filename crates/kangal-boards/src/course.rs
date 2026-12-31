// SPDX-License-Identifier: AGPL-3.0-or-later
//! A course of temperatures over time as cycles (docs/design/boards.md, "A
//! life of events"): counted as rain flows off roofs, with the time each cycle
//! stays at its ends.

use crate::error::{bad, BoardError};

/// Swings below this do nothing to solder that is worth counting, K: a choice
/// of ours.
pub const LEAST_SWING: f64 = 2.0;
/// Within this part of the range from an end, the course is at that end.
const AT_END: f64 = 0.1;
/// Minutes: a peak is no shorter to solder.
const LEAST_DWELL: f64 = 1.0;
const MINUTES: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counted {
    /// °C.
    pub low: f64,
    pub high: f64,
    /// The mean time at an end, minutes.
    pub dwell: f64,
}

/// The cycles of a course that begins anew when it ends: hours and °C, straight
/// in between, two points at one time are a jump. A swing under `least` is
/// passed over.
pub fn cycles(course: &[[f64; 2]], least: f64) -> Result<Vec<Counted>, BoardError> {
    let sound = course.iter().flatten().all(|v| v.is_finite())
        && course.windows(2).all(|w| w[0][0] <= w[1][0]);
    let long = match course {
        [first, .., last] => last[0] - first[0],
        _ => 0.0,
    };
    if !(sound && long > 0.0 && least > 0.0) {
        return Err(bad("the course of the temperature over time"));
    }
    let round = Round { course, long };
    let mut out = Vec::new();
    let mut left: Vec<usize> = Vec::new();
    for p in round.turns(least) {
        left.push(p);
        // The course starts and ends at its hottest, so every range closes.
        while let [.., a, b, c] = left[..] {
            let [a, b, c] = [a, b, c].map(|i| round.at(i)[1]);
            if (c - b).abs() < (b - a).abs() {
                break;
            }
            let both = [left.len() - 3, left.len() - 2].map(|i| left[i]);
            out.push(Counted {
                low: a.min(b),
                high: a.max(b),
                dwell: round.dwell(both, (b - a).abs()),
            });
            left.drain(left.len() - 3..left.len() - 1);
        }
    }
    Ok(out)
}

struct Round<'a> {
    course: &'a [[f64; 2]],
    long: f64,
}

impl Round<'_> {
    /// Point `i` of the course as often as it is passed.
    fn at(&self, i: usize) -> [f64; 2] {
        let n = self.course.len();
        let [t, warm] = self.course[i % n];
        [t + (i / n) as f64 * self.long, warm]
    }

    /// Its turning points in the second pass, from its hottest to that again.
    fn turns(&self, least: f64) -> Vec<usize> {
        let n = self.course.len();
        let warm = |i: usize| self.at(i)[1];
        let hottest = (n..2 * n).max_by(|a, b| warm(*a).total_cmp(&warm(*b)));
        let start = hottest.unwrap_or(n);
        let mut out = vec![start];
        for i in start + 1..=start + n {
            let last = out[out.len() - 1];
            let step = warm(i) - warm(last);
            let on = match out[..] {
                [.., before, last] => step * (warm(last) - warm(before)) > 0.0,
                _ => false,
            };
            if on {
                let end = out.len() - 1;
                out[end] = i;
            } else if step.abs() >= least {
                out.push(i);
            }
        }
        out
    }

    /// The mean of the times the course stays at both ends of a cycle of
    /// `range`, minutes.
    fn dwell(&self, ends: [usize; 2], range: f64) -> f64 {
        let stays = |i: usize| self.stays(i, AT_END * range).min(self.long);
        let both = ends.map(stays);
        (0.5 * MINUTES * (both[0] + both[1])).max(LEAST_DWELL)
    }

    /// Hours before and after point `i` in which the course is no further than
    /// `band` from it.
    fn stays(&self, i: usize, band: f64) -> f64 {
        let own = self.at(i)[1];
        let count = 3 * self.course.len();
        let along = |mut points: Box<dyn Iterator<Item = usize>>| {
            let mut time = 0.0;
            let mut from = self.at(i);
            for to in points.by_ref().map(|k| self.at(k)) {
                let long = (to[0] - from[0]).abs();
                let off = to[1] - own;
                if off.abs() > band {
                    let edge = own + band * off.signum();
                    return time + long * ((edge - from[1]) / (to[1] - from[1])).clamp(0.0, 1.0);
                }
                time += long;
                from = to;
            }
            time
        };
        along(Box::new(i + 1..count)) + along(Box::new((0..i).rev()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(course: &[[f64; 2]], least: f64) -> Vec<f64> {
        let all = cycles(course, least).unwrap();
        let mut out: Vec<f64> = all.iter().map(|c| c.high - c.low).collect();
        out.sort_by(f64::total_cmp);
        out
    }

    /// The usual example of the counting, as a course that repeats: ranges 3,
    /// 4, 7 and 9 once each.
    #[test]
    fn a_course_that_repeats_closes_every_range() {
        let v = [-2.0, 1.0, -3.0, 5.0, -1.0, 3.0, -4.0, 4.0, -2.0];
        let course: Vec<[f64; 2]> = (0..).zip(v).map(|(t, v)| [f64::from(t), v]).collect();
        assert_eq!(ranges(&course, 0.5), [3.0, 4.0, 7.0, 9.0]);
        // The smallest one is passed over, the others stay.
        assert_eq!(ranges(&course, 3.5), [4.0, 7.0, 9.0]);
    }

    /// A day: eight hours at 20, half an hour up to 80, eight hours there, the
    /// rest of the day down again. At the ends within 6 K.
    #[test]
    fn a_cycle_knows_how_long_it_stays() {
        let day = [
            [0.0, 20.0],
            [8.0, 20.0],
            [8.5, 80.0],
            [16.5, 80.0],
            [24.0, 20.0],
        ];
        let all = cycles(&day, LEAST_SWING).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!([all[0].low, all[0].high], [20.0, 80.0]);
        // A tenth of both flanks belongs to each end.
        let each = 8.0 + 0.1 * (0.5 + 7.5);
        assert!(
            (all[0].dwell - 60.0 * each).abs() < 1e-9,
            "{}",
            all[0].dwell
        );
        // The same with jumps and begun in the middle of the heat.
        let jumps = [
            [0.0, 80.0],
            [4.0, 80.0],
            [4.0, 20.0],
            [12.0, 20.0],
            [12.0, 80.0],
            [16.0, 80.0],
        ];
        let all = cycles(&jumps, LEAST_SWING).unwrap();
        assert_eq!(all.len(), 1);
        assert!((all[0].dwell - 480.0).abs() < 1e-9, "{}", all[0].dwell);
    }

    #[test]
    fn a_course_that_stays_has_no_cycles() {
        assert!(cycles(&[[0.0, 20.0], [5.0, 21.0]], 2.0).unwrap().is_empty());
        assert!(cycles(&[[0.0, 20.0]], 2.0).is_err());
        assert!(cycles(&[[3.0, 20.0], [1.0, 50.0]], 2.0).is_err());
        // A peak without a stay counts one minute.
        let peak = [[0.0, 0.0], [0.01, 50.0], [0.02, 0.0]];
        assert_eq!(cycles(&peak, 2.0).unwrap()[0].dwell, 1.0);
    }
}
