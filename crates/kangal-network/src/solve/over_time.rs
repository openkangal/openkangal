// SPDX-License-Identifier: AGPL-3.0-or-later
//! The network over time: the balance of what is stored, by the implicit
//! two-step formula of second order for steps of any length (E. Hairer, G.
//! Wanner, *Solving Ordinary Differential Equations II*, chapter III.5).
//! Joints, which store nothing, are balanced at every moment.
//!
//! Every jump and bend of what acts begins anew with a short step, from the
//! flows a jump leaves (`jump.rs`). The error of a step is judged by how far
//! it lies from where the last ones led.

use super::jump::jump;
use super::newton::{largest_flow, Newton, Wanted};
use super::system::{Now, Stage, System};
use crate::error::NetworkError;

const WANTED: Wanted = Wanted {
    error: 1e-8,
    steps: 10,
};
const PATIENT: Wanted = Wanted {
    error: 1e-8,
    steps: 25,
};
const MOST_STEPS: usize = 200_000;

struct Past {
    time: f64,
    x: Vec<f64>,
    stored: Vec<f64>,
}

pub(super) struct Course {
    /// Where a step has to end: moments to keep and where something bends.
    pub kept: Vec<f64>,
    pub knots: Vec<f64>,
    pub error: f64,
}

/// Follows the network from `start` and hands over the state at every kept
/// moment after the first. Says how many steps it took.
pub(super) fn follow(
    s: &System,
    newton: &mut Newton,
    mut start: Vec<f64>,
    course: &Course,
    mut keep: impl FnMut(f64, &[f64]),
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<usize, NetworkError> {
    let Some(end) = course.kept.last().copied() else {
        return Ok(0);
    };
    let tiny = 1e-12 * end;
    let slow = s.slow();
    let first = 1e-6 * end;
    // Just after it: at a jump itself a table still has the value before.
    jump(s, &mut start, tiny);
    let mut last = vec![Past {
        time: 0.0,
        stored: s.stored(&start),
        x: start,
    }];
    let (mut step, mut kept) = (first, 0);
    let mut worst = 0;
    for count in 1..=MOST_STEPS {
        let now = last[last.len() - 1].time;
        if !go_on(now / end) {
            return Err(NetworkError::Stopped);
        }
        let knot = course.knots.iter().copied().find(|k| *k > now + tiny);
        let stop = knot.unwrap_or(end).min(course.kept[kept]);
        // To the stop, or in two equal steps rather than a long and a short
        // one.
        let left = stop - now;
        let taken = if step >= left {
            left
        } else {
            step.min(0.5 * left)
        };
        let time = now + taken;
        let guess = lead_on(s, &last, time);
        let (lead, past) = history(&last, taken);
        let at = Now {
            time,
            stage: Stage::Step {
                lead,
                past: &past,
                step: taken,
            },
        };
        let before = &last[last.len() - 1].x;
        let solved = (newton.solve(s, &guess, &at, WANTED))
            .or_else(|_| newton.solve(s, before, &at, PATIENT));
        let x = match solved {
            Ok((x, _)) if x.iter().all(|v| v.is_finite()) => x,
            lost => {
                if let Err(lost) = lost {
                    worst = lost.0;
                }
                step = 0.25 * taken;
                if step < 1e-13 * end {
                    break;
                }
                continue;
            }
        };
        let order = last.len().min(3);
        let error = off(s, &slow, (&x, &guess), order, newton.flows) / course.error;
        // An error that is no number is as large as one can be.
        let error = if error.is_nan() { f64::INFINITY } else { error };
        let better = 0.9 * error.max(1e-9).powf(-1.0 / order as f64);
        if error > 1.0 && taken > 1e-11 * end {
            step = taken * better.clamp(0.2, 0.9);
            continue;
        }
        step = taken * better.min(3.0);
        last.push(Past {
            time,
            stored: s.stored(&x),
            x,
        });
        if last.len() > 3 {
            last.remove(0);
        }
        let x = &last[last.len() - 1].x;
        if time >= course.kept[kept] - tiny {
            keep(time, x);
            kept += 1;
            if kept == course.kept.len() {
                return Ok(count);
            }
        }
        if knot.is_some_and(|k| time >= k - tiny) {
            last.drain(..last.len() - 1);
            if let Some(from) = last.last_mut() {
                jump(s, &mut from.x, time + tiny);
                from.stored = s.stored(&from.x);
            }
            step = step.min(first);
        }
    }
    let time = last[last.len() - 1].time;
    if step < 1e-13 * end {
        let part = s.at.name(s.net, worst);
        return Err(NetworkError::Stuck { time, part });
    }
    Err(NetworkError::TooLong { time })
}

/// Where the last states lead to at `time`.
fn lead_on(s: &System, last: &[Past], time: f64) -> Vec<f64> {
    let weight = |i: usize| -> f64 {
        let others = last.iter().enumerate().filter(|(j, _)| *j != i);
        others
            .map(|(_, p)| (time - p.time) / (last[i].time - p.time))
            .product()
    };
    let weights: Vec<f64> = (0..last.len()).map(weight).collect();
    let before = &last[last.len() - 1].x;
    (0..before.len())
        .map(|j| {
            let v: f64 = last.iter().zip(&weights).map(|(p, w)| p.x[j] * w).sum();
            if j < 2 * s.at.nodes {
                v.clamp(0.6 * before[j], 1.6 * before[j])
            } else {
                v
            }
        })
        .collect()
}

/// The factor of what is stored at the end of the step, and what the states
/// before give.
fn history(last: &[Past], step: f64) -> (f64, Vec<f64>) {
    let newest = &last[last.len() - 1];
    let Some(older) = last.len().checked_sub(2).map(|i| &last[i]) else {
        return (1.0, newest.stored.clone());
    };
    let r = step / (newest.time - older.time);
    let both = newest.stored.iter().zip(&older.stored);
    let past = both.map(|(a, b)| (1.0 + r) * a - r * r / (1.0 + r) * b);
    ((1.0 + 2.0 * r) / (1.0 + r), past.collect())
}

/// The error of the step, from its distance to the guess: that has an error
/// of its own of the same order, of which the step makes this part.
/// `flows`: the largest flow so far, kg/s; one far below it needs no more care.
fn off(s: &System, slow: &[bool], (x, guess): (&[f64], &[f64]), order: usize, flows: f64) -> f64 {
    let part = [0.5, 0.33, 0.2][order - 1];
    let largest = largest_flow(s, x).max(0.01 * flows);
    let size = |j: usize| {
        if s.is_flow(j) {
            largest
        } else if j < 2 * s.at.nodes {
            x[j].abs().max(0.05)
        } else if j >= s.at.controls {
            1.0
        } else {
            x[j].abs().max(0.01)
        }
    };
    (0..x.len())
        .filter(|j| slow[*j])
        .map(|j| (x[j] - guess[j]).abs() / size(j))
        .fold(0.0, kangal_field::larger)
        * part
}
