// SPDX-License-Identifier: AGPL-3.0-or-later
//! The voltage a line of the field starts at.

use super::Filling;

/// Fields between two samples of a line are taken as straight, in so many
/// steps: the growth follows them steeply.
const FINE: usize = 4;

/// When a line starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// So many times the field the line was given with.
    pub times: f64,
    /// mm: how far the electrons grow in number.
    pub reach: f64,
    /// Their growth over it, as a power of e, which is also what is needed.
    pub growth: f64,
}

/// The growth along `line` in `times` its field, and how far it goes.
fn growth(line: &[[f64; 2]], gas: &Filling, times: f64) -> [f64; 2] {
    let Some(first) = line.first() else {
        return [0.0; 2];
    };
    let (mut sum, mut at) = (0.0, first[0]);
    let mut before = gas.grows(times * first[1]);
    if before <= 0.0 {
        return [0.0; 2];
    }
    for pair in line.windows(2) {
        let ([from, e], [to, f]) = (pair[0], pair[1]);
        let step = (to - from) / FINE as f64;
        for i in 1..=FINE {
            let part = i as f64 / FINE as f64;
            let next = gas.grows(times * (e + part * (f - e)));
            if next <= 0.0 {
                let own = step * before / (before - next);
                return [sum + 0.5 * own * before, at + own - first[0]];
            }
            sum += 0.5 * step * (before + next);
            at += step;
            before = next;
        }
    }
    [sum, at - first[0]]
}

/// When the line with the samples `[mm along it, V/mm]` starts, from its first
/// one on. `None` when that takes a field the law does not reach.
pub fn along(line: &[[f64; 2]], gas: &Filling) -> Option<Start> {
    let field = line.first()?[1];
    let [least, most] = gas.holds();
    if !(field > 0.0) || line.len() < 2 {
        return None;
    }
    let starts = |times: f64| {
        let [sum, reach] = growth(line, gas, times);
        reach > 0.0 && sum >= gas.needs(reach)
    };
    let mut low = least / field;
    let mut high = low;
    while !starts(high) {
        low = high;
        high *= 1.2;
        if high * field > 1.2 * most {
            return None;
        }
    }
    for _ in 0..40 {
        let middle = 0.5 * (low + high);
        match starts(middle) {
            true => high = middle,
            false => low = middle,
        }
    }
    let [sum, reach] = growth(line, gas, high);
    (high * field <= most).then_some(Start {
        times: high,
        reach,
        growth: sum,
    })
}

/// V at which an even gap `long` mm starts, and so breaks through.
pub fn even_gap(long: f64, gas: &Filling) -> Option<f64> {
    if !(long > 0.0 && long.is_finite() && gas.is_usable()) {
        return None;
    }
    let found = along(&[[0.0, 1.0], [long, 1.0]], gas)?;
    Some(found.times * long)
}
