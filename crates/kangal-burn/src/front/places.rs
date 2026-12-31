// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places along a flat flame: close together where something changes.

use super::equations::Equations;

/// At 1 atm the places reach so far before and behind the flame, m.
const BEFORE: f64 = 0.008;
const BEHIND: f64 = 0.02;
/// Largest step of a quantity from place to place, over its whole change.
const STEP: f64 = 0.04;
/// The same for its slope.
const TURN: f64 = 0.08;
const MOST: usize = 600;

/// Flames get thinner with pressure.
pub(super) fn first(pressure: f64) -> Vec<f64> {
    let size = (101_325.0 / pressure).powf(0.75);
    // From fine in the middle to coarse at both ends.
    let half = |reach: f64| -> Vec<f64> {
        let (mut x, mut step) = (0.0, 5e-5);
        let mut out = Vec::new();
        while x < reach {
            x += step;
            step *= 1.2;
            out.push(f64::min(x, reach));
        }
        out
    };
    let before = half(BEFORE).into_iter().rev().map(|x| -x);
    let all = before.chain([0.0]).chain(half(BEHIND));
    all.map(|x| x * size).collect()
}

/// More places where a quantity still jumps; `None` when none does.
pub(super) fn finer(
    at: &[f64],
    state: &[Vec<f64>],
    of: &Equations,
) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let n = at.len();
    let mut halve = vec![false; n - 1];
    for q in 0..of.stream() {
        let values: Vec<f64> = state.iter().map(|s| s[q]).collect();
        let slopes: Vec<f64> = (0..n - 1)
            .map(|i| (values[i + 1] - values[i]) / (at[i + 1] - at[i]))
            .collect();
        let whole = |v: &[f64]| {
            let ends = v
                .iter()
                .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
            ends.1 - ends.0
        };
        let (range, turn) = (whole(&values), whole(&slopes));
        // A gas of which there is hardly any asks for nothing.
        let small = if q == 0 { 1.0 } else { 1e-4 };
        if range < small {
            continue;
        }
        for i in 0..n - 1 {
            halve[i] |= (values[i + 1] - values[i]).abs() > STEP * range;
            if i > 0 && (slopes[i] - slopes[i - 1]).abs() > TURN * turn {
                halve[i] = true;
                halve[i - 1] = true;
            }
        }
    }
    // Neighbours no more than three times as long.
    for _ in 0..3 {
        for i in 1..n - 1 {
            let (a, b) = (at[i] - at[i - 1], at[i + 1] - at[i]);
            let part = |i: usize, l: f64| if halve[i] { 0.5 * l } else { l };
            let (a, b) = (part(i - 1, a), part(i, b));
            if a > 3.0 * b {
                halve[i - 1] = true;
            } else if b > 3.0 * a {
                halve[i] = true;
            }
        }
    }
    if n > MOST || !halve.contains(&true) {
        return None;
    }
    let (mut places, mut there) = (vec![at[0]], vec![state[0].clone()]);
    for i in 0..n - 1 {
        if halve[i] {
            places.push(0.5 * (at[i] + at[i + 1]));
            let middle = state[i].iter().zip(&state[i + 1]);
            there.push(middle.map(|(a, b)| 0.5 * (a + b)).collect());
        }
        places.push(at[i + 1]);
        there.push(state[i + 1].clone());
    }
    Some((places, there))
}
