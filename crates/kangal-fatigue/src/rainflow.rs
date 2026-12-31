// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rainflow counting: the closed cycles of a history
//! (docs/design/fatigue.md, "Counting").
//!
//! [`repeating`] reads a history that is run again and again: every cycle
//! closes. [`once`] reads it a single time: what stays open counts half. Both
//! follow the three-point rule of ASTM E1049.

/// A cycle between two stresses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycle {
    pub min: f64,
    pub max: f64,
    /// How often it comes in one repeat; 0.5 for a half cycle.
    pub count: f64,
}

impl Cycle {
    pub fn between(a: f64, b: f64, count: f64) -> Cycle {
        Cycle {
            min: a.min(b),
            max: a.max(b),
            count,
        }
    }

    pub fn amplitude(&self) -> f64 {
        0.5 * (self.max - self.min)
    }

    pub fn mean(&self) -> f64 {
        0.5 * (self.max + self.min)
    }

    pub fn range(&self) -> f64 {
        self.max - self.min
    }

    /// Lowest over highest stress; `None` when the highest is zero.
    pub fn ratio(&self) -> Option<f64> {
        (self.max != 0.0).then(|| self.min / self.max)
    }
}

/// The places in `values` where the direction changes, with both ends.
/// Equal neighbours count as one.
pub fn turning_points(values: &[f64]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(values.len());
    for (i, &v) in values.iter().enumerate() {
        let n = out.len();
        if n > 0 && values[out[n - 1]] == v {
            continue;
        }
        if n > 1 && (values[out[n - 1]] > values[out[n - 2]]) == (v > values[out[n - 1]]) {
            out[n - 1] = i;
        } else {
            out.push(i);
        }
    }
    out
}

/// A history as a closed loop that starts and ends at its value farthest
/// from zero, only turning points. Empty when nothing changes.
pub fn closed_loop(values: &[f64]) -> Vec<f64> {
    let farther = |best: usize, i: usize| {
        if values[i].abs() > values[best].abs() {
            i
        } else {
            best
        }
    };
    let Some(start) = (0..values.len()).reduce(farther) else {
        return Vec::new();
    };
    let turned: Vec<f64> = (values[start..].iter())
        .chain(&values[..=start])
        .copied()
        .collect();
    let points = turning_points(&turned);
    if points.len() < 2 {
        return Vec::new();
    }
    points.into_iter().map(|i| turned[i]).collect()
}

/// A history that is run again and again without its small swings: a turn is
/// kept only when the way back from it is `band` or more. It starts at its
/// value farthest from zero. Values before and after stay as they are.
pub fn without_small(values: &[f64], band: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for v in closed_loop(values) {
        match out[..] {
            [.., before, last] if (last > before) == (v > last) && v != last => {
                let n = out.len();
                out[n - 1] = v;
            }
            [.., last] if (v - last).abs() < band => {}
            _ => out.push(v),
        }
    }
    out
}

/// The cycles of a history that is repeated without end.
pub fn repeating(values: &[f64]) -> Vec<Cycle> {
    let mut out = Vec::new();
    walk(
        &closed_loop(values),
        |_, _| (),
        |a, b| out.push(Cycle::between(a.0, b.0, 1.0)),
    );
    out
}

/// The cycles of a history that is run a single time.
pub fn once(values: &[f64]) -> Vec<Cycle> {
    let mut out = Vec::new();
    let mut open: Vec<f64> = Vec::new();
    for i in turning_points(values) {
        open.push(values[i]);
        while let [.., a, b, c] = open[..] {
            if (c - b).abs() < (b - a).abs() {
                break;
            }
            if open.len() == 3 {
                // The range holds the start of the history: a half cycle.
                out.push(Cycle::between(a, b, 0.5));
                open.remove(0);
            } else {
                out.push(Cycle::between(a, b, 1.0));
                let n = open.len();
                open.drain(n - 3..n - 1);
            }
        }
    }
    out.extend(open.windows(2).map(|w| Cycle::between(w[0], w[1], 0.5)));
    out
}

/// Walks along a [`closed_loop`]. Every turning point gets a value of the
/// caller by `reach(point, tip)`, where `tip` is the turning point its branch
/// starts from (`None` for the start of the loop); `close` gets the two ends
/// of every cycle. The branch of a point goes on from before the cycles it
/// closes: the memory of the material.
pub(crate) fn walk<T: Copy>(
    points: &[f64],
    mut reach: impl FnMut(f64, Option<(f64, T)>) -> T,
    mut close: impl FnMut((f64, T), (f64, T)),
) {
    let mut open: Vec<(f64, T)> = Vec::with_capacity(8);
    for &x in points {
        while let [.., a, b] = open[..] {
            if (x - b.0).abs() < (b.0 - a.0).abs() {
                break;
            }
            close(a, b);
            open.truncate(open.len() - 2);
        }
        let t = reach(x, open.last().copied());
        open.push((x, t));
    }
}
